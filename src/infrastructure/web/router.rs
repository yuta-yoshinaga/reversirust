//! HTTP routes and request boundary behavior.

use super::assets::Assets;
use super::game_cookie;
use super::session::Sessions;
use super::version;
use crate::adapter::controller::{self, Status};
use crate::domain::Picker;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::{HeaderMap, Request, Response, StatusCode, header};
use axum::middleware::{self, Next};
use axum::routing::{any, get, post};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

const SESSION_NAME: &str = "cookie-name";
const GAME_NAME: &str = "reversi-game";
const MAX_AGE: i64 = 2_592_000;

#[derive(Clone)]
struct App {
    assets: Assets,
    sessions: Arc<Sessions>,
    picker: Arc<dyn Picker>,
}

/// Builds the HTTP application with static files loaded into memory.
pub fn router(public_dir: &Path, picker: Arc<dyn Picker>) -> std::io::Result<Router> {
    let state = App {
        assets: Assets::load(public_dir)?,
        sessions: Arc::new(Sessions::new()),
        picker,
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
    let cookie_values = cookies(&headers);
    let id = cookie_values.get(SESSION_NAME).map(String::as_str);
    let restored = cookie_values
        .get(GAME_NAME)
        .and_then(|value| game_cookie::decode(value, Arc::clone(&app.picker)).ok());
    let (id, session) = app
        .sessions
        .get_or_restore(id, Arc::clone(&app.picker), restored);
    let body = to_bytes(request.into_body(), 1_048_576)
        .await
        .unwrap_or_default();
    let form = parse_form(&body);
    let game = Arc::clone(&session.game);
    let lost = session.lost;
    let result = tokio::task::spawn_blocking(move || {
        let mut game = game.lock().unwrap_or_else(|poison| poison.into_inner());
        let reply = controller::execute(&form, &mut game, lost);
        (reply, game_cookie::encode(&game), game.ended())
    })
    .await;
    let Ok((reply, saved_game, ended)) = result else {
        return response(StatusCode::INTERNAL_SERVER_ERROR, "", None);
    };
    if reply.status == Status::Conflict {
        return response(StatusCode::CONFLICT, &reply.body, Some("application/json"));
    }
    let status = match reply.status {
        Status::Ok => StatusCode::OK,
        Status::BadRequest => StatusCode::BAD_REQUEST,
        Status::Conflict => StatusCode::CONFLICT,
    };
    let mut result = response(status, &reply.body, Some("application/json"));
    let secure_attr = if secure { "; Secure" } else { "" };
    let session_cookie = format!(
        "{SESSION_NAME}={id}; Path=/; Max-Age={MAX_AGE}; HttpOnly; SameSite=Lax{secure_attr}"
    );
    result
        .headers_mut()
        .append(header::SET_COOKIE, session_cookie.parse().unwrap());
    let game_value = if ended { String::new() } else { saved_game };
    let max_age = if ended { 0 } else { MAX_AGE };
    let game_line = format!(
        "{GAME_NAME}={game_value}; Path=/FrontController; Max-Age={max_age}; HttpOnly{secure_attr}; SameSite=Lax"
    );
    result
        .headers_mut()
        .append(header::SET_COOKIE, game_line.parse().unwrap());
    result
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

fn cookies(headers: &HeaderMap) -> HashMap<String, String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            Some((name.to_owned(), value.to_owned()))
        })
        .collect()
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
}
