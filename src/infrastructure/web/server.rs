//! HTTP/1 server with per-connection time limits and graceful shutdown.

use std::future::Future;
use std::time::Duration;

use axum::Router;
use axum::serve::Listener;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use hyper_util::service::TowerToHyperService;
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_io_timeout::TimeoutStream;

/// Time limits applied to requests, writes, and graceful shutdown.
pub struct Limits {
    /// Maximum time to read a request's headers, including waiting for the
    /// first request and waiting for each subsequent request on a connection.
    pub request: Duration,
    /// Maximum time a socket write may make no progress.
    pub write: Duration,
    /// Maximum time to wait for open requests after shutdown begins.
    pub shutdown: Duration,
}

/// Serves an application until `stop` completes, then gracefully drains open
/// requests for at most the configured shutdown duration.
///
/// Requests that are still open after that keep running until the runtime stops.
pub async fn serve(
    mut listener: TcpListener,
    app: Router,
    limits: Limits,
    stop: impl Future<Output = ()>,
) {
    let graceful = GracefulShutdown::new();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => break,
            accepted = Listener::accept(&mut listener) => {
                let (stream, _) = accepted;
                let app = app.clone();
                let watcher = graceful.watcher();
                let request_timeout = limits.request;
                let write_timeout = limits.write;
                tokio::spawn(async move {
                    let mut stream = TimeoutStream::new(stream);
                    stream.set_write_timeout(Some(write_timeout));
                    let io = TokioIo::new(Box::pin(stream));
                    let service = TowerToHyperService::new(app);
                    let connection = http1::Builder::new()
                        .timer(TokioTimer::new())
                        .header_read_timeout(request_timeout)
                        .serve_connection(io, service);
                    let _ = watcher.watch(connection).await;
                });
            }
        }
    }
    drop(listener);
    let _ = timeout(limits.shutdown, graceful.shutdown()).await;
}
