//! Immutable static files loaded at startup.

use axum::body::{Body, Bytes};
use axum::http::{Method, Request, Response, StatusCode, header};
use mime_guess::MimeGuess;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Assets(Arc<HashMap<String, Asset>>);

struct Asset {
    body: Bytes,
    etag: String,
    content_type: String,
}

impl Assets {
    pub(super) fn load(root: &Path) -> std::io::Result<Self> {
        let mut entries = HashMap::new();
        load_dir(root, root, &mut entries)?;
        Ok(Self(Arc::new(entries)))
    }

    pub(super) fn serve(&self, request: Request<Body>) -> Response<Body> {
        if request.method() != Method::GET && request.method() != Method::HEAD {
            let mut missing = Response::new(Body::empty());
            *missing.status_mut() = StatusCode::NOT_FOUND;
            missing
                .headers_mut()
                .insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
            return missing;
        }
        let path = request.uri().path();
        let name = if path == "/" { "/index.html" } else { path };
        let Some(asset) = self.0.get(name) else {
            let mut missing = Response::new(Body::empty());
            *missing.status_mut() = StatusCode::NOT_FOUND;
            missing
                .headers_mut()
                .insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
            return missing;
        };
        let mut result = Response::new(Body::empty());
        *result.status_mut() =
            if request
                .headers()
                .get_all(header::IF_NONE_MATCH)
                .iter()
                .any(|value| {
                    value.to_str().ok().is_some_and(|tags| {
                        tags.split(',').any(|tag| {
                            let tag = tag.trim();
                            tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == asset.etag
                        })
                    })
                })
            {
                StatusCode::NOT_MODIFIED
            } else {
                StatusCode::OK
            };
        let headers = result.headers_mut();
        headers.insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
        headers.insert(header::ETAG, asset.etag.parse().unwrap());
        headers.insert(header::CONTENT_TYPE, asset.content_type.parse().unwrap());
        if result.status() == StatusCode::OK {
            // HEAD has no body, but tells the length of the file.
            result
                .headers_mut()
                .insert(header::CONTENT_LENGTH, asset.body.len().into());
            if request.method() == Method::GET {
                *result.body_mut() = Body::from(asset.body.clone());
            }
        }
        result
    }
}

fn load_dir(
    root: &Path,
    current: &Path,
    entries: &mut HashMap<String, Asset>,
) -> std::io::Result<()> {
    for item in fs::read_dir(current)? {
        let item = item?;
        let path = item.path();
        let metadata = item.metadata()?;
        if metadata.is_dir() {
            load_dir(root, &path, entries)?;
        } else if metadata.is_file() {
            let relative = path.strip_prefix(root).expect("walked under root");
            let key = format!("/{}", relative.to_string_lossy().replace('\\', "/"));
            let body = Bytes::from(fs::read(&path)?);
            let digest = Sha256::digest(&body);
            let etag = format!(
                "\"{}\"",
                digest
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            );
            let mut content_type = MimeGuess::from_path(&path)
                .first_or_octet_stream()
                .to_string();
            if content_type.starts_with("text/")
                || matches!(
                    content_type.as_str(),
                    "application/javascript" | "application/json" | "image/svg+xml"
                )
            {
                content_type.push_str("; charset=utf-8");
            }
            entries.insert(
                key,
                Asset {
                    body,
                    etag,
                    content_type,
                },
            );
        }
    }
    Ok(())
}
