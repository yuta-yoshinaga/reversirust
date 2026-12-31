//! Tests of the connection limits, over real sockets.

use std::future::pending;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use axum::Router;
use axum::routing::get;
use reversirust::infrastructure::web::{Limits, serve};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

/// Longer than every short limit below, and far shorter than `LONG`.
const PATIENCE: Duration = Duration::from_secs(5);
const LONG: Duration = Duration::from_secs(60);
const SHORT: Duration = Duration::from_millis(400);
/// More than the socket buffers of both sides hold.
const LARGE: usize = 32 * 1024 * 1024;

fn limits() -> Limits {
    Limits {
        request: LONG,
        write: LONG,
        shutdown: LONG,
    }
}

fn app() -> Router {
    Router::new()
        .route("/", get(|| async { "ok" }))
        .route(
            "/slow",
            get(|| async {
                sleep(SHORT * 3).await;
                "slow"
            }),
        )
        .route("/large", get(|| async { vec![b'x'; LARGE] }))
        .route("/never", get(pending::<()>))
}

async fn start(limits: Limits) -> (SocketAddr, oneshot::Sender<()>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let server = tokio::spawn(serve(listener, app(), limits, async {
        let _ = stopped.await;
    }));
    (address, stop, server)
}

async fn send(address: SocketAddr, text: &str) -> TcpStream {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(text.as_bytes()).await.unwrap();
    stream
}

fn request(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: test\r\n\r\n")
}

/// Reads one reply whose body is `body`.
async fn reply(stream: &mut TcpStream, body: &str) {
    let mut text = String::new();
    let mut buffer = [0; 1024];
    while !text.ends_with(&format!("\r\n\r\n{body}")) {
        let count = timeout(PATIENCE, stream.read(&mut buffer))
            .await
            .expect("no reply")
            .unwrap();
        assert!(count > 0, "closed after {text:?}");
        text.push_str(std::str::from_utf8(&buffer[..count]).unwrap());
    }
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"), "{text}");
}

/// Waits until the server closes the connection.
async fn closed(stream: &mut TcpStream) -> Duration {
    let start = Instant::now();
    let mut rest = Vec::new();
    let result = timeout(PATIENCE, stream.read_to_end(&mut rest))
        .await
        .expect("the connection is still open");
    assert!(result.is_err() || rest.is_empty(), "unexpected bytes");
    start.elapsed()
}

#[tokio::test]
async fn closes_a_connection_that_does_not_finish_a_request() {
    let (address, _stop, _server) = start(Limits {
        request: SHORT,
        ..limits()
    })
    .await;
    for text in ["", "GET / HTTP/1.1\r\nHost: test\r\n"] {
        let mut stream = send(address, text).await;
        let waited = closed(&mut stream).await;
        assert!(waited >= SHORT / 2, "{text:?} closed after {waited:?}");
    }
}

#[tokio::test]
async fn sending_slowly_does_not_extend_the_request_limit() {
    let (address, _stop, _server) = start(Limits {
        request: SHORT,
        ..limits()
    })
    .await;
    let mut stream = send(address, "GET / HTTP/1.1\r\nX: ").await;
    let start = Instant::now();
    while stream.write_all(b"x").await.is_ok() {
        assert!(start.elapsed() < PATIENCE, "the connection is still open");
        sleep(SHORT / 8).await;
    }
}

#[tokio::test]
async fn keeps_a_connection_for_the_next_request() {
    let (address, _stop, _server) = start(Limits {
        request: SHORT * 2,
        ..limits()
    })
    .await;
    let mut stream = send(address, &request("/")).await;
    reply(&mut stream, "ok").await;
    // Together the pauses are longer than the limit, which starts again after each reply.
    for _ in 0..3 {
        sleep(SHORT).await;
        stream.write_all(request("/").as_bytes()).await.unwrap();
        reply(&mut stream, "ok").await;
    }
    closed(&mut stream).await;
}

#[tokio::test]
async fn the_limits_do_not_stop_a_slow_reply() {
    let (address, _stop, _server) = start(Limits {
        request: SHORT,
        write: SHORT,
        ..limits()
    })
    .await;
    let mut stream = send(address, &request("/slow")).await;
    reply(&mut stream, "slow").await;
}

/// Connects with a small receive buffer, so that the server cannot send everything.
async fn ask_for_large(address: SocketAddr) -> TcpStream {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    let mut stream = socket.connect(address).await.unwrap();
    stream
        .write_all(request("/large").as_bytes())
        .await
        .unwrap();
    stream
}

async fn read_everything(stream: &mut TcpStream) -> usize {
    let mut buffer = vec![0; 1024 * 1024];
    let mut total = 0;
    loop {
        match timeout(PATIENCE, stream.read(&mut buffer)).await {
            Ok(Ok(0) | Err(_)) => return total,
            Ok(Ok(count)) => total += count,
            // The whole reply arrived and the connection waits for the next request.
            Err(_) => return total,
        }
    }
}

#[tokio::test]
async fn closes_a_connection_that_does_not_read_the_reply() {
    let (address, _stop, _server) = start(Limits {
        write: SHORT,
        ..limits()
    })
    .await;
    let mut stream = ask_for_large(address).await;
    sleep(SHORT * 4).await;
    let total = read_everything(&mut stream).await;
    assert!(total < LARGE, "the whole reply arrived");
}

#[tokio::test]
async fn a_client_that_keeps_reading_gets_the_whole_reply() {
    let (address, _stop, _server) = start(Limits {
        write: SHORT,
        ..limits()
    })
    .await;
    let mut stream = send(address, &request("/large")).await;
    // Reading takes longer than the limit, but never stops for that long.
    let mut buffer = vec![0; LARGE / 64];
    let mut total = 0;
    let start = Instant::now();
    while total < LARGE {
        let count = timeout(PATIENCE, stream.read(&mut buffer))
            .await
            .unwrap()
            .unwrap();
        assert!(count > 0, "closed after {total} bytes");
        total += count;
        sleep(SHORT / 40).await;
    }
    assert!(start.elapsed() > SHORT, "read everything before the limit");
}

#[tokio::test]
async fn stopping_finishes_open_requests_and_refuses_new_ones() {
    let (address, stop, server) = start(limits()).await;
    let mut idle = send(address, &request("/")).await;
    reply(&mut idle, "ok").await;
    let mut open = send(address, &request("/slow")).await;
    sleep(SHORT / 2).await;
    stop.send(()).unwrap();
    closed(&mut idle).await;
    assert!(TcpStream::connect(address).await.is_err());
    reply(&mut open, "slow").await;
    timeout(PATIENCE, server)
        .await
        .expect("still runs")
        .unwrap();
}

#[tokio::test]
async fn stopping_does_not_wait_for_ever() {
    let (address, stop, server) = start(Limits {
        shutdown: SHORT,
        ..limits()
    })
    .await;
    let _open = send(address, &request("/never")).await;
    sleep(SHORT / 2).await;
    let start = Instant::now();
    stop.send(()).unwrap();
    timeout(PATIENCE, server)
        .await
        .expect("still runs")
        .unwrap();
    assert!(start.elapsed() >= SHORT / 2, "did not wait");
}
