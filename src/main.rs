//! Starts the Reversi HTTP server.

use reversirust::infrastructure::web::{random_picker, router};
use std::net::SocketAddr;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("server: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let port = std::env::var("PORT").unwrap_or_else(|_| "80".to_owned());
    let port: u16 = port
        .parse()
        .map_err(|error| format!("invalid PORT {port:?}: {error}"))?;
    let address = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = TcpListener::bind(address).await?;
    let app = router(std::path::Path::new("public"), random_picker())?;
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let ctrl_c = tokio::signal::ctrl_c();
            #[cfg(unix)]
            {
                let mut terminate =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("install SIGTERM handler");
                tokio::select! { _ = ctrl_c => {}, _ = terminate.recv() => {} }
            }
            #[cfg(not(unix))]
            ctrl_c.await.expect("install Ctrl-C handler");
        })
        .await?;
    Ok(())
}
