//! Spaces, folders and split views shared with a link. The key is in the part of the link after `#`, which
//! browsers never send.
use crate::{Answer, App, Bytes, Device, Failure, limits::Visitor, random};
use axum::{
    Json,
    extract::{Path, State},
    http::header,
    response::IntoResponse,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};

const MAX_SIZE: usize = 512 << 10;
const MAX_SHARES: i64 = 100;

#[derive(Deserialize)]
pub struct NewShare {
    data: Bytes,
    label: Bytes,
    days: i32,
}
#[derive(Serialize)]
pub struct Created {
    id: String,
}
pub async fn create(State(app): State<App>, device: Device, Json(q): Json<NewShare>) -> Answer<Json<Created>> {
    let id = URL_SAFE_NO_PAD.encode(random::<16>());
    let made = sqlx::query(
        "INSERT INTO shares (id, account, data, label, expires)
         SELECT $1, $2, $3, $4, now() + make_interval(days => $5)
         WHERE (SELECT count(*) FROM shares WHERE account = $2 AND expires > now()) < $6",
    )
    .bind(&id)
    .bind(device.account)
    .bind(q.data.check(1..=MAX_SIZE)?)
    .bind(q.label.check(1..=1024)?)
    .bind(q.days.clamp(1, 365))
    .bind(MAX_SHARES)
    .execute(&app.db)
    .await?;
    if made.rows_affected() == 1 { Ok(Json(Created { id })) } else { Err(Failure::FULL) }
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Line {
    id: String,
    #[sqlx(try_from = "Vec<u8>")]
    label: Bytes,
    expires: i64,
}
pub async fn list(State(app): State<App>, device: Device) -> Answer<Json<Vec<Line>>> {
    let v = sqlx::query_as(
        "SELECT id, label, extract(epoch FROM expires)::bigint AS expires FROM shares
         WHERE account = $1 AND expires > now() ORDER BY expires DESC",
    )
    .bind(device.account)
    .fetch_all(&app.db)
    .await?;
    Ok(Json(v))
}
pub async fn remove(State(app): State<App>, device: Device, Path(id): Path<String>) -> Answer<()> {
    sqlx::query("DELETE FROM shares WHERE id = $1 AND account = $2")
        .bind(id)
        .bind(device.account)
        .execute(&app.db)
        .await?;
    Ok(())
}

#[derive(Serialize)]
pub struct Shared {
    data: Bytes,
}
pub async fn read(State(app): State<App>, from: Visitor, Path(id): Path<String>) -> Answer<Json<Shared>> {
    if !app.limits.allow(format!("share {}", from.0), 300, 900) {
        return Err(Failure::TOO_MANY);
    }
    let data: Option<Vec<u8>> = sqlx::query_scalar("SELECT data FROM shares WHERE id = $1 AND expires > now()")
        .bind(id)
        .fetch_optional(&app.db)
        .await?;
    Ok(Json(Shared { data: Bytes(data.ok_or(Failure::MISSING)?) }))
}

/// The same page for every link. It reads the content itself, with the key that only the visitor has.
pub async fn page() -> impl IntoResponse {
    let rules = "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; \
                 base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
    let headers = [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CONTENT_SECURITY_POLICY, rules)];
    (headers, include_str!("../web/share.html"))
}
pub async fn script() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], include_str!("../web/share.js"))
}
