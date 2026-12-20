//! Reads what live folders show: RSS and Atom feeds, and public GitHub repositories.
use windows::{
    Foundation::Uri,
    Web::{Http::HttpClient, Syndication::SyndicationClient},
    core::{HSTRING, Result},
};

const USER_AGENT: &str = concat!("Lys/", env!("CARGO_PKG_VERSION"));
/// Older entries are not shown.
const MAX_ENTRIES: usize = 12;

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub url: String,
    pub title: String,
}
pub struct Feed {
    pub title: String,
    pub entries: Vec<Entry>,
}

/// Blocks until the answer comes. Any address of a site works if its page names a feed.
pub fn read(url: &str) -> Option<Feed> {
    if let Some((repository, list)) = github(url) {
        return match list {
            "releases" | "commits" => read_feed(&format!("https://github.com/{repository}/{list}.atom")).ok(),
            _ => {
                let api = format!("https://api.github.com/repos/{repository}/{list}?per_page=30");
                parse_github(&repository, &download(&api).ok()?)
            }
        };
    }
    read_feed(url).ok().or_else(|| read_feed(&find_feed(url, &download(url).ok()?)?).ok())
}

fn read_feed(url: &str) -> Result<Feed> {
    let client = SyndicationClient::new()?;
    client.SetBypassCacheOnRetrieve(true)?;
    client.SetRequestHeader(&HSTRING::from("User-Agent"), &HSTRING::from(USER_AGENT))?;
    let feed = client.RetrieveFeedAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join()?;
    let mut entries = vec![];
    for item in feed.Items()? {
        let link = item.Links()?.into_iter().find_map(|l| l.Uri().and_then(|u| u.AbsoluteUri()).ok());
        let link = link.or_else(|| item.ItemUri().and_then(|u| u.AbsoluteUri()).ok());
        let title = item.Title().and_then(|t| t.Text()).unwrap_or_default().to_string();
        if let Some(url) = link.map(|l| l.to_string()).filter(|u| u.starts_with("http")) {
            entries.push(Entry { title: clean(&title), url });
        }
        if entries.len() == MAX_ENTRIES {
            break;
        }
    }
    let title = feed.Title().and_then(|t| t.Text()).unwrap_or_default().to_string();
    Ok(Feed { title: clean(&title), entries })
}
pub fn download(url: &str) -> Result<String> {
    let client = HttpClient::new()?;
    client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(USER_AGENT))?;
    Ok(client.GetStringAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join()?.to_string())
}

/// Repository and list that an address of GitHub shows.
fn github(url: &str) -> Option<(String, &'static str)> {
    let path = url.split_once("://")?.1.strip_prefix("github.com/")?;
    let mut parts = path.split(['/', '?', '#']).filter(|p| !p.is_empty());
    let repository = format!("{}/{}", parts.next()?, parts.next()?);
    let list = match parts.next() {
        None | Some("pulls") => "pulls",
        Some("issues") => "issues",
        Some("releases") => "releases",
        Some("commits") => "commits",
        _ => return None,
    };
    Some((repository, list))
}
fn parse_github(repository: &str, json: &str) -> Option<Feed> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).ok()?;
    // The list of issues also has the pull requests.
    let entries = list.iter().filter(|x| !x["pull_request"].is_object()).take(MAX_ENTRIES).filter_map(|x| {
        let title = format!("#{} {}", x["number"], x["title"].as_str()?);
        Some(Entry { url: x["html_url"].as_str().filter(|u| u.starts_with("https://"))?.into(), title })
    });
    Some(Feed { title: repository.into(), entries: entries.collect() })
}

/// Address of the first feed that a page announces.
fn find_feed(page: &str, html: &str) -> Option<String> {
    for tag in html.split('<').filter(|x| x.get(..5).is_some_and(|n| n.eq_ignore_ascii_case("link "))) {
        let tag = tag.split('>').next()?;
        if !tag.contains("application/rss+xml") && !tag.contains("application/atom+xml") {
            continue;
        }
        let Some(value) = tag.split_once("href=").map(|x| x.1) else { continue };
        let quote = value.chars().next()?;
        let address = if quote == '"' || quote == '\'' {
            value[1..].split(quote).next()?
        } else {
            value.split_whitespace().next()?
        };
        let address = HSTRING::from(address.replace("&amp;", "&"));
        let url = Uri::CreateWithRelativeUri(&HSTRING::from(page), &address).and_then(|u| u.AbsoluteUri()).ok()?;
        return Some(url.to_string());
    }
    None
}
fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_github_lists() {
        assert_eq!(github("https://github.com/a/b"), Some(("a/b".into(), "pulls")));
        assert_eq!(github("https://github.com/a/b/issues?q=x"), Some(("a/b".into(), "issues")));
        assert_eq!(github("https://github.com/a/b/blob/main/x"), None);
        assert_eq!(github("https://example.com/a/b"), None);
        let json = r#"[{"number":2,"title":"x","html_url":"https://github.com/a/b/issues/2"},
            {"number":1,"title":"y","html_url":"https://github.com/a/b/pull/1","pull_request":{}}]"#;
        let entry = Entry { url: "https://github.com/a/b/issues/2".into(), title: "#2 x".into() };
        assert_eq!(parse_github("a/b", json).unwrap().entries, [entry]);
        assert!(parse_github("a/b", r#"{"message":"Not Found"}"#).is_none());
    }
    #[test]
    fn finds_the_feed_of_a_page() {
        let html = r#"<LINK rel="icon" href="/i.png"><link type="application/rss+xml" href="/feed?a=1&amp;b=2" />"#;
        assert_eq!(find_feed("https://a.fr/news/", html).as_deref(), Some("https://a.fr/feed?a=1&b=2"));
        assert_eq!(find_feed("https://a.fr/", "<p>é</p>"), None);
    }
}
