//! Starts the Reversi HTTP server.

use std::error::Error;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

use reversirust::infrastructure::web::{Limits, random_picker, router, serve};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

/// How long open requests may take after the signal to stop. Docker kills the
/// server after 10 seconds.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("server: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let port = match std::env::var("PORT") {
        Ok(port) if !port.is_empty() => port
            .parse()
            .map_err(|error| format!("invalid PORT {port:?}: {error}"))?,
        _ => 80,
    };
    let app = router(Path::new("public"), random_picker())
        .map_err(|error| format!("read public/: {error}"))?;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    serve(
        listener,
        app,
        Limits {
            request: Duration::from_secs(180),
            write: Duration::from_secs(60),
            shutdown: SHUTDOWN_TIMEOUT,
        },
        async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
        },
    )
    .await;
    Ok(())
}
