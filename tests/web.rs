//! HTTP boundary tests for the in-process web router.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use reversirust::domain::Picker;
use reversirust::infrastructure::web::router;
use tower::ServiceExt;

struct Sequence(Mutex<u64>);

impl Picker for Sequence {
    fn pick(&self, n: usize) -> usize {
        let mut state = self.0.lock().unwrap();
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((*state >> 33) % n as u64) as usize
    }
}

struct Client {
    app: Router,
    cookies: HashMap<String, String>,
}

struct Reply {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: String,
}

impl Client {
    fn new() -> Self {
        let public = Path::new(env!("CARGO_MANIFEST_DIR")).join("public");
        Self {
            app: router(&public, Arc::new(Sequence(Mutex::new(1)))).unwrap(),
            cookies: HashMap::new(),
        }
    }

    async fn request(
        &mut self,
        method: Method,
        path: &str,
        form: Option<&str>,
        extra: &[(&str, &str)],
    ) -> Reply {
        let mut request = Request::builder().method(method).uri(path);
        if form.is_some() {
            request = request.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        }
        for (name, value) in extra {
            request = request.header(*name, *value);
        }
        let body = form.unwrap_or("").to_owned();
        let mut request = request.body(Body::from(body)).unwrap();
        if form.is_some() && !self.cookies.is_empty() {
            request.headers_mut().insert(
                header::COOKIE,
                axum::http::HeaderValue::from_bytes(self.cookie_header().as_bytes()).unwrap(),
            );
        }
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        for line in headers.get_all(header::SET_COOKIE) {
            let line = line.to_str().unwrap();
            let (name, rest) = line.split_once('=').unwrap();
            let value = rest.split(';').next().unwrap();
            if line.contains("; Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
            }
        }
        let body = String::from_utf8(
            response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        )
        .unwrap();
        Reply {
            status,
            headers,
            body,
        }
    }

    fn cookie_header(&self) -> String {
        self.cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    async fn post(&mut self, form: &str) -> Reply {
        self.request(Method::POST, "/FrontController", Some(form), &[])
            .await
    }

    fn replace_session(&mut self) {
        self.cookies
            .insert("cookie-name".into(), "unknown-session".into());
    }
}

fn moves(body: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    value["Callbacks"]["Funcs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["Function"] == "Moves")
        .unwrap()["Param1"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

async fn start_game(client: &mut Client, size: usize) {
    let form = format!("func=setSetting&para=%7B%22Mode%22%3A1%2C%22MasuCnt%22%3A{size}%7D");
    let reply = client.post(&form).await;
    assert_eq!(reply.status, StatusCode::OK);
}

async fn play_until_end(client: &mut Client, size: usize) -> String {
    let mut ended = false;
    let mut last_moves = String::new();
    for _ in 0..100 {
        let mut progressed = false;
        for square in 0..size * size {
            let reply = client
                .post(&format!(
                    "func=reversiPlay&y={}&x={}",
                    square / size,
                    square % size
                ))
                .await;
            if reply.body.contains("そのマスには置けません。") {
                continue;
            }
            progressed = true;
            if reply.body.contains("ゲーム終了") {
                ended = true;
                assert!(
                    reply
                        .headers
                        .get_all(header::SET_COOKIE)
                        .iter()
                        .any(|cookie| {
                            cookie.to_str().unwrap().starts_with("reversi-game=")
                                && cookie.to_str().unwrap().contains("; Max-Age=0")
                        })
                );
                last_moves = moves(&reply.body);
                break;
            }
        }
        if ended || !progressed {
            break;
        }
    }
    assert!(ended, "the {size}-square game did not end");
    last_moves
}

#[tokio::test]
async fn cross_site_requests_are_refused() {
    let mut client = Client::new();

    for (name, headers, status, cookies) in [
        (
            "same-origin",
            vec![("sec-fetch-site", "same-origin")],
            StatusCode::OK,
            true,
        ),
        (
            "same-origin origin",
            vec![("origin", "http://local.test"), ("host", "local.test")],
            StatusCode::OK,
            true,
        ),
        ("no browser headers", vec![], StatusCode::OK, true),
        (
            "cross-site",
            vec![("sec-fetch-site", "cross-site")],
            StatusCode::FORBIDDEN,
            false,
        ),
        (
            "foreign origin",
            vec![("origin", "https://other.example"), ("host", "local.test")],
            StatusCode::FORBIDDEN,
            false,
        ),
    ] {
        let reply = client
            .request(
                Method::POST,
                "/FrontController",
                Some("func=reset"),
                &headers,
            )
            .await;
        assert_eq!(reply.status, status, "{name}");
        assert_eq!(
            reply.headers.contains_key(header::SET_COOKIE),
            cookies,
            "{name}"
        );
    }
    let link = client
        .request(
            Method::GET,
            "/FrontController?func=reset",
            None,
            &[("sec-fetch-site", "cross-site")],
        )
        .await;
    assert_eq!(link.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn every_reply_has_the_security_headers() {
    let mut client = Client::new();
    for path in ["/", "/js/func.js", "/version", "/missing"] {
        let reply = client.request(Method::GET, path, None, &[]).await;
        assert_eq!(reply.headers["x-content-type-options"], "nosniff", "{path}");
        assert_eq!(reply.headers["referrer-policy"], "same-origin", "{path}");
    }
    let denied = client
        .request(
            Method::POST,
            "/FrontController",
            Some("func=reset"),
            &[("sec-fetch-site", "cross-site")],
        )
        .await;
    assert_eq!(denied.headers["x-content-type-options"], "nosniff");
    assert_eq!(denied.headers["referrer-policy"], "same-origin");
}

#[tokio::test]
async fn the_page_and_the_version_are_served() {
    let mut client = Client::new();
    let home = client.request(Method::GET, "/", None, &[]).await;
    assert_eq!(home.status, StatusCode::OK);
    assert!(!home.headers.contains_key(header::SET_COOKIE));
    assert!(home.body.contains("func.js"));
    let version = client.request(Method::GET, "/version", None, &[]).await;
    assert_eq!(version.status, StatusCode::OK);
    assert_eq!(version.headers[header::CACHE_CONTROL], "no-store");
    assert!(version.body.ends_with('\n'));
    for (path, expected) in [
        ("/js/func.js", "javascript"),
        ("/css/style.css", "text/css"),
        ("/", "text/html"),
    ] {
        let reply = client.request(Method::GET, path, None, &[]).await;
        assert!(
            reply.headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .contains(expected),
            "{path}: {:?}",
            reply.headers[header::CONTENT_TYPE]
        );
    }
    for path in ["/../Cargo.toml", "/%2e%2e/Cargo.toml"] {
        assert_eq!(
            client.request(Method::GET, path, None, &[]).await.status,
            StatusCode::NOT_FOUND
        );
    }
}

#[tokio::test]
async fn static_files_are_revalidated() {
    let mut client = Client::new();

    for path in ["/", "/js/func.js", "/css/style.css"] {
        let first = client.request(Method::GET, path, None, &[]).await;
        assert_eq!(first.status, StatusCode::OK, "{path}");
        assert_eq!(first.headers[header::CACHE_CONTROL], "no-cache");
        let etag = first.headers[header::ETAG].to_str().unwrap().to_owned();
        assert!(!etag.is_empty());
        for tag in [&etag, &format!("W/{etag}"), &format!("\"other\", {etag}")] {
            let cached = client
                .request(Method::GET, path, None, &[("if-none-match", tag)])
                .await;
            assert_eq!(cached.status, StatusCode::NOT_MODIFIED, "{path} {tag}");
            assert!(cached.body.is_empty());
        }
        let changed = client
            .request(
                Method::GET,
                path,
                None,
                &[("if-none-match", "\"different\"")],
            )
            .await;
        assert_eq!(changed.status, StatusCode::OK);
        let head = client.request(Method::HEAD, path, None, &[]).await;
        assert_eq!(head.status, StatusCode::OK);
        assert!(head.body.is_empty());
        assert_eq!(
            head.headers[header::CONTENT_LENGTH].to_str().unwrap(),
            first.body.len().to_string(),
            "{path}"
        );
    }
}

#[tokio::test]
async fn a_game_continues_without_its_session() {
    let mut client = Client::new();
    start_game(&mut client, 8).await;
    let played = client.post("func=reversiPlay&y=2&x=4").await;
    assert_eq!(played.status, StatusCode::OK);
    let before = moves(&client.post("func=redraw").await.body);
    client.replace_session();
    let resumed = client.post("func=redraw").await;
    assert_eq!(resumed.status, StatusCode::OK);
    assert_eq!(moves(&resumed.body), before);
    assert_ne!(client.cookies["cookie-name"], "unknown-session");
}

#[tokio::test]
async fn a_lost_game_is_reported() {
    let mut lost = Client::new();
    lost.replace_session();
    for command in ["reset", "redraw", "undo", "reversiPlay"] {
        let reply = lost.post(&format!("func={command}")).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{command}");
        assert_eq!(reply.body, r#"{"Auth":"","Callbacks":{"Funcs":[]}}"#);
        assert!(!reply.headers.contains_key(header::SET_COOKIE));
    }
    for command in ["setSetting", "resume"] {
        assert_eq!(
            lost.post(&format!("func={command}&para=null")).await.status,
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn a_damaged_game_cookie_is_a_lost_game() {
    for malformed in [
        "",
        "1.1.2.1.1.1.1.8.1.",
        &"x".repeat(2000),
        "2.1.2.1.1.1.1.5.1.",
        "2.1.2.1.1.1.1.21.1.",
        "2.1.9.1.1.1.1.8.1.",
        "2.-1.2.1.1.1.1.8.1.",
        "2.1.2.1.1.1.1.8.0.1",
        "2.1.2.1.1.1.1.8.0.99",
        "2.1.2.1.1.1.1.8.0.9999",
        "2.1.2.1.1.1.1.8.0.0000000000000000",
        "2.1.2.1.1.1.1.8.0.0é!",
        "2.0.2.2.1.1.1.8.0.",
        "2.1.2.1.1.1.1.8.0.0A",
        "2.0.1.2.1.1.1.8.0.",
        "2.1.1.1.1.1.1.16.0.7A",
    ] {
        let mut broken = Client::new();
        broken
            .cookies
            .insert("cookie-name".into(), "unknown-session".into());
        broken
            .cookies
            .insert("reversi-game".into(), malformed.to_owned());
        let reply = broken.post("func=redraw").await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "cookie {malformed:?}");
    }

    let mut game = Client::new();
    start_game(&mut game, 16).await;
    let mut alphabetic_cookie = None;
    for _ in 0..256 {
        for square in 0..16 * 16 {
            let reply = game
                .post(&format!(
                    "func=reversiPlay&y={}&x={}",
                    square / 16,
                    square % 16
                ))
                .await;
            assert_eq!(reply.status, StatusCode::OK);
            if !reply.body.contains("そのマスには置けません。") {
                let cookie = game.cookies["reversi-game"].clone();
                let state = cookie.rsplit('.').next().unwrap();
                if state.bytes().any(|byte| byte.is_ascii_alphabetic()) {
                    alphabetic_cookie = Some(cookie);
                    break;
                }
                if reply.body.contains("ゲーム終了") {
                    break;
                }
            }
        }
        if alphabetic_cookie.is_some() || game.cookies["reversi-game"].is_empty() {
            break;
        }
    }
    let cookie = alphabetic_cookie.expect("legal play should reach a base-36 coordinate");
    let expected_moves = moves(&game.post("func=redraw").await.body);
    assert!(
        expected_moves
            .bytes()
            .any(|byte| byte.is_ascii_alphabetic())
    );

    game.replace_session();
    game.cookies.insert("reversi-game".into(), cookie.clone());
    let resumed = game.post("func=redraw").await;
    assert_eq!(resumed.status, StatusCode::OK);
    assert_eq!(moves(&resumed.body), expected_moves);

    let (prefix, state) = cookie.rsplit_once('.').unwrap();
    game.cookies.insert(
        "reversi-game".into(),
        format!("{prefix}.{}", state.to_ascii_uppercase()),
    );
    game.replace_session();
    let rejected = game.post("func=redraw").await;
    assert_eq!(rejected.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn invalid_settings_change_nothing() {
    let mut setting = Client::new();
    setting
        .post("func=setSetting&para=%7B%22Mode%22%3A1%2C%22MasuCnt%22%3A8%7D")
        .await;
    let played = setting.post("func=reversiPlay&y=2&x=4").await;
    assert_eq!(played.status, StatusCode::OK);
    let before = setting.post("func=redraw").await;
    let baseline_moves = moves(&before.body);
    assert!(!baseline_moves.is_empty());
    let bad = setting
        .post("func=setSetting&para=%7B%22Mode%22%3A1%2C%22MasuCnt%22%3A21%7D")
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    let after = setting.post("func=redraw").await;
    assert_eq!(after.body, before.body);
    assert_eq!(moves(&after.body), baseline_moves);
}

#[tokio::test]
async fn the_game_cookie_ends_with_the_game() {
    let mut finished = Client::new();
    start_game(&mut finished, 6).await;
    let last_moves = play_until_end(&mut finished, 6).await;
    let undo = finished.post("func=undo").await;
    assert_eq!(undo.status, StatusCode::OK);
    assert_eq!(moves(&undo.body), last_moves);
}

#[tokio::test]
async fn cookies_are_secure_over_https() {
    for (proto, secure) in [("https", true), ("http", false), ("", false)] {
        let mut secure_client = Client::new();
        let reply = secure_client
            .request(
                Method::POST,
                "/FrontController",
                Some("func=reset"),
                &[("x-forwarded-proto", proto)],
            )
            .await;
        let cookies: Vec<_> = reply
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap())
            .collect();
        assert_eq!(cookies.len(), 2);
        for cookie in cookies {
            assert_eq!(cookie.contains("; Secure"), secure);
            assert!(cookie.contains("; HttpOnly"));
            assert!(cookie.contains("; SameSite=Lax"));
        }
    }
}

#[tokio::test]
async fn requests_of_one_session_run_one_after_another() {
    let mut concurrent = Client::new();
    concurrent
        .post("func=setSetting&para=%7B%22Mode%22%3A1%2C%22MasuCnt%22%3A8%7D")
        .await;
    let cookies = concurrent.cookie_header();
    let app = concurrent.app.clone();
    let mut jobs = Vec::new();
    for _ in 0..8 {
        let app = app.clone();
        let cookies = cookies.clone();
        jobs.push(tokio::spawn(async move {
            let request = Request::post("/FrontController")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::COOKIE, cookies)
                .body(Body::from("func=reversiPlay&y=2&x=4"))
                .unwrap();
            let response = app.oneshot(request).await.unwrap();
            let status = response.status();
            let body = response.into_body().collect().await.unwrap().to_bytes();
            (status, String::from_utf8(body.to_vec()).unwrap())
        }));
    }
    let mut accepted = 0;
    for job in jobs {
        let (status, body) = job.await.unwrap();
        assert_eq!(status, StatusCode::OK);
        if !body.contains("そのマスには置けません。") {
            accepted += 1;
        }
    }
    assert_eq!(accepted, 1);
    let final_state = concurrent.post("func=redraw").await;
    assert_eq!(
        moves(&final_state.body).split_whitespace().count(),
        accepted
    );
}

#[tokio::test]
async fn japanese_cookie_values_preserve_the_session() {
    let mut client = Client::new();
    start_game(&mut client, 8).await;
    let played = client.post("func=reversiPlay&y=2&x=4").await;
    assert_eq!(played.status, StatusCode::OK);
    let before = moves(&client.post("func=redraw").await.body);
    let session = client.cookies["cookie-name"].clone();
    client.cookies.remove("reversi-game");
    client
        .cookies
        .insert("other-cookie".into(), "日本語".into());
    let resumed = client.post("func=redraw").await;
    assert_eq!(resumed.status, StatusCode::OK);
    assert_eq!(moves(&resumed.body), before);
    assert_eq!(client.cookies["cookie-name"], session);
}

#[tokio::test]
async fn first_duplicate_cookie_name_is_used() {
    let mut client = Client::new();
    start_game(&mut client, 8).await;
    let session = client.cookies["cookie-name"].clone();
    let request = Request::post("/FrontController")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(
            header::COOKIE,
            format!("cookie-name={session}; cookie-name=unknown"),
        )
        .body(Body::from("func=redraw"))
        .unwrap();
    let response = client.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}
