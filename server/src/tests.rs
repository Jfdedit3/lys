//! Runs the real routes on a real database, the one of `LYS_TEST_DATABASE`.
use crate::{App, Bytes, limits::Limits, router};
use serde_json::{Value, json};
use std::{net::SocketAddr, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

struct Server(SocketAddr, sqlx::PgPool);
impl Server {
    async fn start() -> Option<Self> {
        Self::with(Limits::new(false)).await
    }
    /// Believes the addresses given to `ask_from`.
    async fn proxied() -> Option<Self> {
        Self::with(Limits::new(true)).await
    }
    async fn with(limits: Limits) -> Option<Self> {
        let Ok(url) = std::env::var("LYS_TEST_DATABASE") else {
            eprintln!("LYS_TEST_DATABASE is not set, so this test did nothing");
            return None;
        };
        let db = sqlx::PgPool::connect(&url).await.expect("no database");
        sqlx::migrate!().run(&db).await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = router(App { db: db.clone(), limits: Arc::new(limits) });
        tokio::spawn(async move { axum::serve(listener, app).await });
        Some(Server(address, db))
    }
    async fn ask(&self, method: &str, path: &str, token: &str, body: Value) -> (u16, Value) {
        self.ask_from("9.9.9.9", method, path, token, body).await
    }
    async fn ask_from(&self, from: &str, method: &str, path: &str, token: &str, body: Value) -> (u16, Value) {
        let body = if body.is_null() { String::new() } else { body.to_string() };
        let mut s = TcpStream::connect(self.0).await.unwrap();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\nx-forwarded-for: {from}\r\nauthorization: Bearer {token}\r\n\
             content-type: application/json\r\ncontent-length: {}\r\n\r\n",
            body.len()
        );
        s.write_all((head + &body).as_bytes()).await.unwrap();
        let mut text = String::new();
        s.read_to_string(&mut text).await.unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        (head[9..12].parse().unwrap(), serde_json::from_str(body).unwrap_or(Value::Null))
    }
    async fn fine(&self, method: &str, path: &str, token: &str, body: Value) -> Value {
        let (status, v) = self.ask(method, path, token, body).await;
        assert_eq!(status, 200, "{path}: {v}");
        v
    }
}
fn bytes(n: u8, size: usize) -> Value {
    json!(Bytes(vec![n; size]))
}
fn new_name() -> String {
    format!("t{:x}", u64::from_le_bytes(crate::random()))
}
fn account(name: &str) -> Value {
    json!({ "name": name, "salt": bytes(1, 16), "auth": bytes(2, 32), "key": bytes(3, 60),
            "recovery": bytes(4, 32), "recovery_key": bytes(5, 60) })
}
fn token(v: &Value) -> String {
    v["token"].as_str().unwrap().into()
}

#[tokio::test]
async fn opens_and_closes_accounts() {
    let Some(s) = Server::start().await else { return };
    let name = new_name();
    let first = token(&s.fine("POST", "/v1/accounts", "", account(&name)).await);
    assert_eq!(s.ask("POST", "/v1/accounts", "", account(&name.to_uppercase())).await.0, 409);
    assert_eq!(s.fine("POST", "/v1/salt", "", json!({ "name": name })).await["salt"], bytes(1, 16));
    let wrong = json!({ "name": name, "auth": bytes(9, 32) });
    assert_eq!(s.ask("POST", "/v1/sessions", "", wrong).await.0, 403);
    let second = s.fine("POST", "/v1/sessions", "", json!({ "name": name, "auth": bytes(2, 32) })).await;
    assert_eq!(second["key"], bytes(3, 60));
    let second = token(&second);

    let devices = s.fine("GET", "/v1/devices", &first, Value::Null).await;
    assert_eq!((&devices[0]["current"], &devices[1]["current"]), (&json!(true), &json!(false)));

    // A new password ends the other session and replaces the key.
    let mut change = json!({ "old": bytes(9, 32), "salt": bytes(6, 16), "auth": bytes(7, 32), "key": bytes(8, 60) });
    assert_eq!(s.ask("POST", "/v1/password", &first, change.clone()).await.0, 403);
    change["old"] = bytes(2, 32);
    s.fine("POST", "/v1/password", &first, change).await;
    assert_eq!(s.ask("GET", "/v1/devices", &second, Value::Null).await.0, 401);

    // So does the recovery key, for everyone.
    assert_eq!(s.ask("POST", "/v1/recovery", "", json!({ "name": name, "recovery": bytes(1, 32) })).await.0, 403);
    let found = s.fine("POST", "/v1/recovery", "", json!({ "name": name, "recovery": bytes(4, 32) })).await;
    assert_eq!(found["recovery_key"], bytes(5, 60));
    let reset = json!({ "name": name, "recovery": bytes(4, 32), "salt": bytes(1, 16), "auth": bytes(2, 32),
                        "key": bytes(3, 60) });
    s.fine("POST", "/v1/reset", "", reset).await;
    assert_eq!(s.ask("GET", "/v1/devices", &first, Value::Null).await.0, 401);

    let last = s.fine("POST", "/v1/sessions", "", json!({ "name": name, "auth": bytes(2, 32) })).await;
    assert_eq!(s.ask("POST", "/v1/accounts/delete", &token(&last), json!({ "auth": bytes(9, 32) })).await.0, 403);
    s.fine("POST", "/v1/accounts/delete", &token(&last), json!({ "auth": bytes(2, 32) })).await;
    // A name that nobody has any more looks like any other, and always gets the same salt.
    let salt = s.fine("POST", "/v1/salt", "", json!({ "name": name })).await["salt"].clone();
    assert_ne!(salt, bytes(1, 16));
    assert_eq!(salt.as_str().unwrap().len(), bytes(1, 16).as_str().unwrap().len());
    assert_eq!(s.fine("POST", "/v1/salt", "", json!({ "name": name })).await["salt"], salt);
    assert_ne!(s.fine("POST", "/v1/salt", "", json!({ "name": new_name() })).await["salt"], salt);
}

#[tokio::test]
async fn nobody_can_lock_someone_out() {
    let Some(s) = Server::proxied().await else { return };
    let name = new_name();
    s.fine("POST", "/v1/accounts", "", account(&name)).await;
    let sign_in = |auth: u8| json!({ "name": name, "auth": bytes(auth, 32) });
    for _ in 0..20 {
        assert_eq!(s.ask_from("6.6.6.6", "POST", "/v1/sessions", "", sign_in(9)).await.0, 403);
    }
    assert_eq!(s.ask_from("6.6.6.6", "POST", "/v1/sessions", "", sign_in(2)).await.0, 429);
    assert_eq!(s.ask_from("1.1.1.1", "POST", "/v1/sessions", "", sign_in(2)).await.0, 200);
}

#[tokio::test]
async fn counts_what_is_deleted() {
    let Some(s) = Server::start().await else { return };
    let name = new_name();
    let a = token(&s.fine("POST", "/v1/accounts", "", account(&name)).await);
    let room = async || -> (i64, i64) {
        let sql =
            "SELECT bytes, (SELECT count(*) FROM items WHERE account = accounts.id) FROM accounts WHERE name = $1";
        sqlx::query_as(sql).bind(&name).fetch_one(&s.1).await.unwrap()
    };
    let item = |id: u8, base: i64, data: Value| json!({ "id": bytes(id, 16), "base": base, "data": data });
    let send = async |items: Value| s.fine("POST", "/v1/sync", &a, json!({ "since": 0, "items": items })).await;

    // Nothing is kept of an item that was never there.
    let r = send(json!([item(1, 0, Value::Null), item(2, 0, bytes(1, 500))])).await;
    assert_eq!(r["saved"], json!([0, 1]));
    assert_eq!(room().await, (500, 1));
    send(json!([item(2, 1, Value::Null)])).await;
    assert_eq!(room().await, (crate::sync::DELETED_BYTES, 1));
    send(json!([item(2, 0, bytes(1, 300))])).await;
    assert_eq!(room().await, (300, 1));
    send(json!([item(2, 3, Value::Null)])).await;

    // Forgotten after a while, and its room is free again.
    let old = "UPDATE items SET changed = now() - interval '2 years'
               WHERE account = (SELECT id FROM accounts WHERE name = $1)";
    sqlx::query(old).bind(&name).execute(&s.1).await.unwrap();
    crate::clean(&s.1).await.unwrap();
    assert_eq!(room().await, (0, 0));
}

#[tokio::test]
async fn sends_big_items_in_parts() {
    let Some(s) = Server::start().await else { return };
    let a = token(&s.fine("POST", "/v1/accounts", "", account(&new_name())).await);
    for part in 0..2u8 {
        let items: Vec<_> = (0..5u8)
            .map(|i| json!({ "id": bytes(part * 5 + i, 16), "base": 0, "data": bytes(1, 1_000_000) }))
            .collect();
        s.fine("POST", "/v1/sync", &a, json!({ "since": 99, "items": items })).await;
    }
    let (mut since, mut sizes, mut more) = (json!(0), vec![], true);
    while more {
        let r = s.fine("POST", "/v1/sync", &a, json!({ "since": since })).await;
        sizes.push(r["items"].as_array().unwrap().len());
        (since, more) = (r["since"].clone(), r["more"].as_bool().unwrap());
    }
    assert_eq!((sizes, since), (vec![4, 4, 2], json!(10)));
}

#[tokio::test]
async fn keeps_changes_in_order() {
    let Some(s) = Server::start().await else { return };
    let name = new_name();
    let a = token(&s.fine("POST", "/v1/accounts", "", account(&name)).await);
    let b = s.fine("POST", "/v1/sessions", "", json!({ "name": name, "auth": bytes(2, 32) })).await;
    let (b_id, b) = (b["device"].clone(), token(&b));
    let item = |id: u8, base: i64, data: Value| json!({ "id": bytes(id, 16), "base": base, "data": data });

    let sent =
        json!({ "since": 0, "items": [item(1, 0, bytes(1, 9)), item(2, 0, bytes(2, 9)), item(1, 0, bytes(3, 9))] });
    let r = s.fine("POST", "/v1/sync", &a, sent).await;
    assert_eq!((r["saved"].clone(), r["since"].clone()), (json!([1, 2, null]), json!(2)));
    assert_eq!(r["items"], json!([]));

    let r = s.fine("POST", "/v1/sync", &b, json!({ "since": 0 })).await;
    assert_eq!(
        r["items"],
        json!([{ "id": bytes(1, 16), "seq": 1, "data": bytes(1, 9) },
                                  { "id": bytes(2, 16), "seq": 2, "data": bytes(2, 9) }])
    );
    // Both change the same item, and only the first one is kept.
    s.fine("POST", "/v1/sync", &b, json!({ "since": 2, "items": [item(1, 1, bytes(4, 9))] })).await;
    let late = json!({ "since": 2, "items": [item(1, 1, bytes(5, 9)), item(2, 2, Value::Null)] });
    let r = s.fine("POST", "/v1/sync", &a, late).await;
    assert_eq!(r["saved"], json!([null, 4]));
    assert_eq!(r["items"], json!([{ "id": bytes(1, 16), "seq": 3, "data": bytes(4, 9) }]));
    let r = s.fine("POST", "/v1/sync", &b, json!({ "since": 3 })).await;
    assert_eq!(r["items"], json!([{ "id": bytes(2, 16), "seq": 4, "data": null }]));

    // What was deleted can come back.
    let again = json!({ "since": 4, "items": [item(2, 0, bytes(8, 9))] });
    assert_eq!(s.fine("POST", "/v1/sync", &a, again).await["saved"], json!([5]));

    // A message waits until it is read.
    s.fine("POST", &format!("/v1/devices/{b_id}/messages"), &a, json!({ "data": bytes(6, 20) })).await;
    let r = s.fine("POST", "/v1/sync", &b, json!({ "since": 5 })).await;
    assert_eq!(r["messages"][0]["data"], bytes(6, 20));
    let r = s.fine("POST", "/v1/sync", &b, json!({ "since": 5, "read": [r["messages"][0]["id"]] })).await;
    assert_eq!(r["messages"], json!([]));

    // Nobody else can read or write any of it.
    let other = token(&s.fine("POST", "/v1/accounts", "", account(&new_name())).await);
    assert_eq!(s.fine("POST", "/v1/sync", &other, json!({ "since": 0 })).await["items"], json!([]));
    let message = json!({ "data": bytes(6, 20) });
    assert_eq!(s.ask("POST", &format!("/v1/devices/{b_id}/messages"), &other, message).await.0, 404);
    s.fine("DELETE", &format!("/v1/devices/{b_id}"), &other, Value::Null).await;
    s.fine("POST", "/v1/sync", &b, json!({ "since": 4 })).await;
    assert_eq!(s.ask("POST", "/v1/sync", "AAAA", json!({ "since": 0 })).await.0, 401);
}

#[tokio::test]
async fn sends_long_lists_in_parts() {
    let Some(s) = Server::start().await else { return };
    let a = token(&s.fine("POST", "/v1/accounts", "", account(&new_name())).await);
    for part in 0..3u16 {
        let items: Vec<_> = (0..700u16)
            .map(|i| {
                let mut id = vec![0; 16];
                id[..4].copy_from_slice(&[part.to_le_bytes(), i.to_le_bytes()].concat());
                json!({ "id": Bytes(id), "base": 0, "data": bytes(1, 50) })
            })
            .collect();
        s.fine("POST", "/v1/sync", &a, json!({ "since": part * 700, "items": items })).await;
    }
    let (mut since, mut n, mut more) = (json!(0), 0, true);
    while more {
        let r = s.fine("POST", "/v1/sync", &a, json!({ "since": since })).await;
        n += r["items"].as_array().unwrap().len();
        (since, more) = (r["since"].clone(), r["more"].as_bool().unwrap());
    }
    assert_eq!((n, since), (2100, json!(2100)));
}

#[tokio::test]
async fn shares_links() {
    let Some(s) = Server::start().await else { return };
    let a = token(&s.fine("POST", "/v1/accounts", "", account(&new_name())).await);
    let new = json!({ "data": bytes(1, 99), "label": bytes(2, 40), "days": 7 });
    assert_eq!(s.ask("POST", "/v1/shares", "", new.clone()).await.0, 401);
    let id = s.fine("POST", "/v1/shares", &a, new).await["id"].as_str().unwrap().to_string();
    assert_eq!(s.fine("GET", &format!("/v1/shares/{id}"), "", Value::Null).await["data"], bytes(1, 99));
    assert_eq!(s.fine("GET", "/v1/shares", &a, Value::Null).await[0]["label"], bytes(2, 40));
    assert_eq!(s.ask("GET", &format!("/s/{id}"), "", Value::Null).await.0, 200);
    s.fine("DELETE", &format!("/v1/shares/{id}"), &a, Value::Null).await;
    assert_eq!(s.ask("GET", &format!("/v1/shares/{id}"), "", Value::Null).await.0, 404);
}
