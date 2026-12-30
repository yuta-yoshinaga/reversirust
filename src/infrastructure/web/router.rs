//! HTTP routes and request boundary behavior.

use super::assets::Assets;
use super::game_cookie;
use super::session::Sessions;
use super::version;
use crate::adapter::controller::{self, Status};
use crate::domain::{Game, Picker};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::{HeaderMap, Request, Response, StatusCode, header};
use axum::middleware::{self, Next};
use axum::routing::{any, get, post};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Semaphore};
use tokio::time::timeout;

const SESSION_NAME: &str = "cookie-name";
const GAME_NAME: &str = "reversi-game";
const MAX_AGE: i64 = 2_592_000;
const MAX_BODY: usize = 1_048_576;
const BODY_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone)]
struct App {
    assets: Assets,
    sessions: Arc<Sessions>,
    picker: Arc<dyn Picker>,
    /// Limits the games that are played at the same moment to the processors.
    thinking: Arc<Semaphore>,
}

/// Builds the HTTP application with static files loaded into memory.
pub fn router(public_dir: &Path, picker: Arc<dyn Picker>) -> std::io::Result<Router> {
    let processors = std::thread::available_parallelism().map_or(1, usize::from);
    let state = App {
        assets: Assets::load(public_dir)?,
        sessions: Arc::new(Sessions::default()),
        picker,
        thinking: Arc::new(Semaphore::new(processors)),
    };
    Ok(Router::new()
        .route(
            "/FrontController",
            post(front_controller).fallback(static_file),
        )
        .route("/version", get(version::serve))
        .fallback(any(static_file))
        .with_state(state)
        .layer(middleware::from_fn(secure_headers)))
}

async fn secure_headers(request: Request<Body>, next: Next) -> Response<Body> {
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert("x-content-type-options", "nosniff".parse().unwrap());
    response
        .headers_mut()
        .insert("referrer-policy", "same-origin".parse().unwrap());
    response
}

async fn static_file(State(app): State<App>, request: Request<Body>) -> Response<Body> {
    app.assets.serve(request)
}

async fn front_controller(State(app): State<App>, request: Request<Body>) -> Response<Body> {
    let headers = request.headers().clone();
    if !same_site(&headers) {
        return response(StatusCode::FORBIDDEN, "", None);
    }
    let secure = headers
        .get("x-forwarded-proto")
        .is_some_and(|value| value == "https");
    let mut cookies = cookies(&headers);
    let session_id = cookies.remove(SESSION_NAME);
    let saved_game = cookies.remove(GAME_NAME);
    let body = to_bytes(request.into_body(), MAX_BODY);
    let Ok(body) = timeout(BODY_TIMEOUT, body).await else {
        return response(StatusCode::REQUEST_TIMEOUT, "", None);
    };
    let form = parse_form(&body.unwrap_or_default());
    let Some((reply, cookies)) = execute(&app, session_id, saved_game, form).await else {
        return response(StatusCode::INTERNAL_SERVER_ERROR, "", None);
    };
    let status = match reply.status {
        Status::Ok => StatusCode::OK,
        Status::BadRequest => StatusCode::BAD_REQUEST,
        Status::Conflict => StatusCode::CONFLICT,
    };
    let mut result = response(status, &reply.body, Some("application/json"));
    if let Some(cookies) = cookies {
        cookies.set(result.headers_mut(), secure);
    }
    result
}

/// Runs a command on the game of the session. There are no cookies to set when
/// the player's game is lost: the page then starts a new one. Returns `None` if
/// the command panicked.
async fn execute(
    app: &App,
    session_id: Option<String>,
    saved_game: Option<String>,
    form: HashMap<String, String>,
) -> Option<(controller::Response, Option<Cookies>)> {
    let stored = session_id
        .as_deref()
        .and_then(|id| app.sessions.find(id, Instant::now()));
    // Requests wait here, not on a thread: otherwise many requests for one game
    // could take every thread, and stop the games of all players.
    let (shared, locked) = match stored {
        Some(shared) => (Some(Arc::clone(&shared)), Some(shared.lock_owned().await)),
        None => (None, None),
    };
    let permit = Arc::clone(&app.thinking).acquire_owned().await.ok()?;
    let picker = Arc::clone(&app.picker);
    let has_session = session_id.is_some();
    // The CPU can think for a while, so keep it away from the threads that serve requests.
    let (reply, saved, new_game) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if let Some(mut game) = locked {
            let (reply, saved) = run(&form, &mut game, false);
            return (reply, saved, None);
        }
        // The cookies outlive the stored game when the server restarts or removes it.
        let restored =
            saved_game.and_then(|value| game_cookie::decode(&value, Arc::clone(&picker)).ok());
        let lost = has_session && restored.is_none();
        let mut game = restored.unwrap_or_else(|| Game::new(picker));
        let (reply, saved) = run(&form, &mut game, lost);
        (reply, saved, Some(game))
    })
    .await
    .ok()?;
    if reply.status == Status::Conflict {
        return Some((reply, None));
    }
    let now = Instant::now();
    let session = match (session_id, shared, new_game) {
        (Some(id), Some(shared), _) => {
            // Others may have pushed it out in the meantime.
            app.sessions.store(id.clone(), shared, now);
            id
        }
        (_, _, Some(game)) => app.sessions.insert(Arc::new(Mutex::new(game)), now),
        _ => return None,
    };
    let game = saved;
    Some((reply, Some(Cookies { session, game })))
}

/// Runs a command, and encodes the game for its cookie unless it has ended.
fn run(
    form: &HashMap<String, String>,
    game: &mut Game,
    lost: bool,
) -> (controller::Response, Option<String>) {
    let reply = controller::execute(form, game, lost);
    let saved = (!game.ended()).then(|| game_cookie::encode(game));
    (reply, saved)
}

struct Cookies {
    session: String,
    /// The unfinished game, or `None` when there is nothing to continue.
    game: Option<String>,
}

impl Cookies {
    fn set(&self, headers: &mut HeaderMap, secure: bool) {
        let secure = if secure { "; Secure" } else { "" };
        let (game, game_age) = match &self.game {
            Some(game) => (game.as_str(), MAX_AGE),
            None => ("", 0),
        };
        for (name, value, path, age) in [
            (SESSION_NAME, self.session.as_str(), "/", MAX_AGE),
            (GAME_NAME, game, "/FrontController", game_age),
        ] {
            let line = format!(
                "{name}={value}; Path={path}; Max-Age={age}; HttpOnly{secure}; SameSite=Lax"
            );
            headers.append(
                header::SET_COOKIE,
                line.parse().expect("the values are plain ASCII"),
            );
        }
    }
}

fn response(status: StatusCode, body: &str, content_type: Option<&str>) -> Response<Body> {
    let mut result = Response::new(Body::from(body.to_owned()));
    *result.status_mut() = status;
    if let Some(value) = content_type {
        result
            .headers_mut()
            .insert(header::CONTENT_TYPE, value.parse().unwrap());
    }
    result
}

fn parse_form(body: &[u8]) -> HashMap<String, String> {
    let mut values = HashMap::new();
    for (key, value) in form_urlencoded::parse(body) {
        values
            .entry(key.into_owned())
            .or_insert_with(|| value.into_owned());
    }
    values
}

/// Reads the cookies. The first one of a name counts, because browsers send the
/// one with the most specific path first.
fn cookies(headers: &HeaderMap) -> HashMap<String, String> {
    let mut cookies = HashMap::new();
    for line in headers.get_all(header::COOKIE) {
        for part in line.as_bytes().split(|&byte| byte == b';') {
            // One cookie that is not ASCII must not hide the others.
            let part = String::from_utf8_lossy(part);
            if let Some((name, value)) = part.trim().split_once('=') {
                cookies
                    .entry(name.to_owned())
                    .or_insert_with(|| value.to_owned());
            }
        }
    }
    cookies
}

fn same_site(headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin" || site == "none";
    }
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Some(host) = headers.get(header::HOST) else {
        return false;
    };
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    let Ok(host) = host.to_str() else {
        return false;
    };
    let Some(authority) = origin
        .split_once("://")
        .map(|(_, rest)| rest.split('/').next().unwrap_or(""))
    else {
        return false;
    };
    authority.eq_ignore_ascii_case(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_origin_decision_matches_browser_header_table() {
        for (fetch, origin, host, allowed) in [
            (Some("same-origin"), None, None, true),
            (Some("none"), None, None, true),
            (Some("same-site"), None, None, false),
            (
                Some("cross-site"),
                Some("https://evil.test"),
                Some("local.test"),
                false,
            ),
            (None, None, None, true),
            (
                None,
                Some("https://local.test:8443/path"),
                Some("local.test:8443"),
                true,
            ),
            (
                None,
                Some("https://local.test"),
                Some("local.test:8443"),
                false,
            ),
        ] {
            let mut headers = HeaderMap::new();
            if let Some(value) = fetch {
                headers.insert("sec-fetch-site", value.parse().unwrap());
            }
            if let Some(value) = origin {
                headers.insert(header::ORIGIN, value.parse().unwrap());
            }
            if let Some(value) = host {
                headers.insert(header::HOST, value.parse().unwrap());
            }
            assert_eq!(same_site(&headers), allowed);
        }
    }

    struct First;

    impl Picker for First {
        fn pick(&self, _: usize) -> usize {
            0
        }
    }

    #[tokio::test]
    async fn requests_that_wait_for_one_game_do_not_stop_the_others() {
        let app = App {
            assets: Assets::load(Path::new("public")).unwrap(),
            sessions: Arc::new(Sessions::default()),
            picker: Arc::new(First),
            thinking: Arc::new(Semaphore::new(1)),
        };
        let game = Arc::new(Mutex::new(Game::new(Arc::new(First))));
        let id = app.sessions.insert(Arc::clone(&game), Instant::now());
        let busy = game.lock().await;
        // More than the 512 threads that tokio has for blocking work.
        let waiting: Vec<_> = (0..600)
            .map(|_| {
                let (app, id) = (app.clone(), id.clone());
                tokio::spawn(async move { execute(&app, Some(id), None, HashMap::new()).await })
            })
            .collect();
        tokio::task::yield_now().await;
        let other = execute(&app, None, None, HashMap::new());
        let other = timeout(Duration::from_secs(5), other).await;
        drop(busy);
        assert!(other.expect("another player had to wait").is_some());
        for request in waiting {
            assert!(request.await.unwrap().is_some());
        }
    }
}
