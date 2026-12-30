//! Build revision endpoint.

use axum::body::Body;
use axum::http::{Response, StatusCode, header};

pub(super) async fn serve() -> Response<Body> {
    let revision = std::env::var("RENDER_GIT_COMMIT").unwrap_or_else(|_| "unknown".to_owned());
    let mut response = Response::new(Body::from(format!("{revision}\n")));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        "text/plain; charset=utf-8".parse().unwrap(),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
}
