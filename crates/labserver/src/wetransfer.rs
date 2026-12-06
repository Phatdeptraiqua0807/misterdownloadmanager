//! A fake WeTransfer for the engine's tests (#2706). Its host names are told apart by the `Host`
//! header (the tests resolve them to the lab server, `HOSTS`), and each answers as WeTransfer
//! does for a public transfer: a short link (`we.tl/t-…`) redirects to the transfer's page, a
//! page that downloads only with its scripts; the address its Download button hands the browser's
//! service worker is nothing to the server (404); the API, posted the transfer's security hash,
//! answers with a signed address on the file host that gives the file, with ranges, until it
//! expires (then 403, as a signed address does). The pages and answers are written here, not
//! copied from WeTransfer.
//!
//! A transfer's id says what it is ([`transfer`]): the file's size and how long the addresses
//! the API gives last. Its security hash is [`HASH`].

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::HttpBody;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};

use crate::server::{LogEntry, Shared, serve, unix_ms};

/// The site, its short links' host and its file host.
pub const SITE: &str = "wetransfer.com";
pub const SHORT: &str = "we.tl";
pub const FILES: &str = "download.wetransfer.com";
/// The host names the fake WeTransfer answers on: resolve them to the lab server.
pub const HOSTS: [&str; 3] = [SITE, SHORT, FILES];
/// Every transfer's security hash.
pub const HASH: &str = "1a2b3c";
/// The name its files are served under.
pub const FILE_NAME: &str = "Lab transfer.bin";

/// A transfer's id: `lab<SIZE>t<TTL ms>` padded with `z` to 46 letters and digits, as long as
/// WeTransfer's: a file of `size` (`64K`, `4M`) whose addresses last `ttl_ms`.
pub fn transfer(size: &str, ttl_ms: u64) -> String {
    let mut id = format!("lab{size}t{ttl_ms}");
    while id.len() < 46 {
        id.push('z');
    }
    id
}

/// A transfer its sender deleted: WeTransfer refuses its file as it refuses a wrong security
/// hash (403, no access), and its `prepare-download` answers 404 (as seen 2026-12-06).
pub fn deleted() -> String {
    let mut id = "deleted".to_owned();
    while id.len() < 46 {
        id.push('z');
    }
    id
}

/// The size and address lifetime an id says.
fn parse(id: &str) -> Option<(String, u64)> {
    let (size, ttl) = id
        .strip_prefix("lab")?
        .trim_end_matches('z')
        .split_once('t')?;
    crate::content::parse_size(size)?;
    Some((size.to_owned(), ttl.parse().ok()?))
}

/// The content seed of the transfer `id`'s file (`content::fill`).
pub fn seed(id: &str) -> u64 {
    // FNV-1a.
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The transfer's page at the lab's `port`: the link a sender shares.
pub fn page(port: u16, id: &str) -> String {
    format!("http://{SITE}:{port}/downloads/{id}/{HASH}")
}

/// The short link to the transfer, whose page sends the visitor on to its preview
/// (`/previews/…`), as WeTransfer's now and then does (a 307).
pub fn short_to_preview(port: u16, id: &str) -> String {
    format!("{}?lab_preview=1", short(port, id))
}

/// The short link to the transfer (`we.tl/t-<id>` here; WeTransfer's own codes are shorter).
pub fn short(port: u16, id: &str) -> String {
    format!("http://{SHORT}:{port}/t-{id}")
}

/// The address the page's Download button hands the browser's service worker: the transfer's
/// details as base64 JSON, as WeTransfer's page writes them.
pub fn button(port: u16, id: &str) -> String {
    use base64::Engine as _;
    let details = format!(
        r#"{{"apiBase":"/api/v4","ddProxyBase":"https://local-bartender-dd-proxy.wetransfer.net/api","transferId":"{id}","secret":"{HASH}","intent":"entire_transfer","downloadId":"0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"}}"#
    );
    let id = base64::engine::general_purpose::STANDARD.encode(details);
    let id: String = url::form_urlencoded::byte_serialize(id.as_bytes()).collect();
    format!("http://{SITE}:{port}/download/local-bartender?id={id}")
}

/// Every request on WeTransfer's host names (`server::by_host`), `body` the request's.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn handle(
    shared: Arc<Shared>,
    peer: SocketAddr,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: &[u8],
    host: &str,
    port: &str,
) -> Response {
    let path = uri.path().to_owned();
    let query = uri.query().map(str::to_owned);
    let entry = shared.begin(peer, &method, path.clone(), query.clone(), &headers, body);
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (host, segs.as_slice()) {
        // A short link: to the transfer's page, or WeTransfer's error page.
        (SHORT, [code]) => {
            let to = match code.strip_prefix("t-").filter(|id| parse(id).is_some()) {
                Some(id)
                    if query
                        .as_deref()
                        .is_some_and(|q| q.contains("lab_preview=1")) =>
                {
                    format!("{}?lab_preview=1", page(port.parse().unwrap_or(80), id))
                }
                Some(id) => page(port.parse().unwrap_or(80), id),
                None => format!("http://{SITE}:{port}/redirect/error"),
            };
            shared.record(entry, 303, "redirect");
            (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response()
        }
        // The transfer's page, sent on to its preview when asked to (`short_to_preview`).
        (SITE, ["downloads", id, rest @ ..])
            if parse(id).is_some()
                && query
                    .as_deref()
                    .is_some_and(|q| q.contains("lab_preview=1")) =>
        {
            let to = format!(
                "http://{SITE}:{port}/previews/{id}/{}?auto_preview=true",
                rest.join("/")
            );
            shared.record(entry, 307, "redirect");
            (StatusCode::TEMPORARY_REDIRECT, [(header::LOCATION, to)]).into_response()
        }
        // The transfer's page or its preview: an app that downloads with its scripts, no link
        // to the file.
        (SITE, ["downloads" | "previews", id, ..]) if parse(id).is_some() => {
            html(StatusCode::OK, APP_PAGE, shared, entry)
        }
        // The API: the file's signed address, for the transfer's security hash.
        (SITE, ["api", "v4", "transfers", id, "download"]) if method == Method::POST => {
            let asked: Option<serde_json::Value> = serde_json::from_slice(body).ok();
            let json_sent = headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|t| t.starts_with("application/json"));
            let hash = asked
                .as_ref()
                .and_then(|a| a.get("security_hash")?.as_str().map(str::to_owned));
            // As WeTransfer answers (recorded 2026-12-06): a body that isn't JSON, a request
            // without the hash, a wrong hash, a transfer it doesn't know.
            match parse(id) {
                _ if !json_sent => json(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    r#"{"error":"Only JSON or Multipart request bodies are supported"}"#,
                    shared,
                    entry,
                ),
                Some(_) if hash.is_none() => json(
                    StatusCode::BAD_REQUEST,
                    r#"{"message":"Missing parameter :security_hash"}"#,
                    shared,
                    entry,
                ),
                Some((_, ttl)) if hash.as_deref() == Some(HASH) => {
                    let link = format!(
                        "http://{FILES}:{port}/t{}/{id}/Lab%20transfer.bin",
                        unix_ms() + ttl
                    );
                    json(
                        StatusCode::OK,
                        &serde_json::json!({ "direct_link": link }).to_string(),
                        shared,
                        entry,
                    )
                }
                _ if parse(id).is_some() || *id == deleted() => json(
                    StatusCode::FORBIDDEN,
                    r#"{"message":"No download access to this Transfer"}"#,
                    shared,
                    entry,
                ),
                _ => json(
                    StatusCode::NOT_FOUND,
                    r#"{"message":"Couldn't find Transfer with [WHERE `transfers`.`public_id` = ?]"}"#,
                    shared,
                    entry,
                ),
            }
        }
        // What became of a transfer: there (for its hash), deleted or never there (404).
        (SITE, ["api", "v4", "transfers", id, "prepare-download"]) if method == Method::POST => {
            let hash = serde_json::from_slice::<serde_json::Value>(body)
                .ok()
                .and_then(|a| a.get("security_hash")?.as_str().map(str::to_owned));
            match parse(id) {
                Some(_) if hash.as_deref() == Some(HASH) => json(
                    StatusCode::OK,
                    &serde_json::json!({
                        "id": id,
                        "state": "downloadable",
                        "deleted_at": null,
                        "password_protected": false,
                        "encrypted": false,
                    })
                    .to_string(),
                    shared,
                    entry,
                ),
                Some(_) => json(
                    StatusCode::FORBIDDEN,
                    r#"{"message":"No download access to this Transfer"}"#,
                    shared,
                    entry,
                ),
                None => json(
                    StatusCode::NOT_FOUND,
                    r#"{"message":"Transfer not found"}"#,
                    shared,
                    entry,
                ),
            }
        }
        // The file while its address lasts; refused after, as a signed address is.
        (FILES, [ticket, id, _name]) => {
            let expires = ticket.strip_prefix('t').and_then(|t| t.parse::<u64>().ok());
            let (Some(expires), Some((size, _))) = (expires, parse(id)) else {
                return xml(StatusCode::NOT_FOUND, NO_SUCH_KEY, shared, entry);
            };
            if unix_ms() >= expires {
                return xml(StatusCode::FORBIDDEN, EXPIRED, shared, entry);
            }
            // Its faults (`rate=`…) as the lab's other files take them, after its own.
            let mut q = format!("seed={}", seed(id));
            if let Some(more) = query.filter(|q| !q.is_empty()) {
                q.push('&');
                q.push_str(&more);
            }
            serve(shared, entry, &method, &size, Some(FILE_NAME), &q).await
        }
        // Everything else, the Download button's address too: the site's 404 page.
        _ => html(StatusCode::NOT_FOUND, NOT_FOUND, shared, entry),
    }
}

const APP_PAGE: &str = "<!DOCTYPE html><html><head><title>WeTransfer</title>\
     <script src=\"/_next/static/chunks/app.js\" defer></script></head>\
     <body><div id=\"__next\"></div></body></html>";
const NOT_FOUND: &str = "<!DOCTYPE html><html><head><title>404 | WeTransfer</title></head><body>Not found</body></html>";
const EXPIRED: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Error><Code>AccessDenied</Code>\
     <Message>Request has expired</Message></Error>";
const NO_SUCH_KEY: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Error><Code>NoSuchKey</Code>\
     <Message>The specified key does not exist.</Message></Error>";

fn html(status: StatusCode, body: &str, shared: Arc<Shared>, mut entry: LogEntry) -> Response {
    let resp = (status, Html(body.to_owned())).into_response();
    let len = resp.body().size_hint().exact().unwrap_or(0);
    entry.body_len = len;
    entry.bytes_sent = len;
    shared.record(entry, status.as_u16(), "page");
    resp
}

fn json(status: StatusCode, body: &str, shared: Arc<Shared>, entry: LogEntry) -> Response {
    typed(status, "application/json", "api", body, shared, entry)
}

fn xml(status: StatusCode, body: &str, shared: Arc<Shared>, entry: LogEntry) -> Response {
    typed(status, "application/xml", "error", body, shared, entry)
}

fn typed(
    status: StatusCode,
    content_type: &'static str,
    kind: &str,
    body: &str,
    shared: Arc<Shared>,
    mut entry: LogEntry,
) -> Response {
    let len = body.len() as u64;
    entry.body_len = len;
    entry.bytes_sent = len;
    shared.record(entry, status.as_u16(), kind);
    (
        status,
        [(header::CONTENT_TYPE, content_type)],
        body.to_owned(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_say_size_and_address_lifetime() {
        let id = transfer("4M", 1500);
        assert_eq!(id.len(), 46);
        assert!(id.bytes().all(|b| b.is_ascii_alphanumeric()));
        assert_eq!(parse(&id), Some(("4M".to_owned(), 1500)));
        assert_eq!(
            parse("4c7e2b0f9d1a3e5b6c8d0f2a4b6c8e0a20261206081500"),
            None
        );
    }

    #[test]
    fn the_buttons_address_carries_the_details() {
        use base64::Engine as _;
        let id = transfer("1M", 60_000);
        let link = url::Url::parse(&button(8080, &id)).unwrap();
        assert_eq!(link.path(), "/download/local-bartender");
        let details = link.query_pairs().find(|(k, _)| k == "id").unwrap().1;
        let json = base64::engine::general_purpose::STANDARD
            .decode(details.as_bytes())
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(v["transferId"], id.as_str());
        assert_eq!(v["secret"], HASH);
    }
}
