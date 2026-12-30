//! Compares the replies with those of reversigo, byte for byte.
//!
//! `tests/golden/generate.sh` recorded `cpu_games.jsonl` from reversigo, with [`Sequence`] in
//! place of its random numbers. The two `.golden` files are copies from reversigo.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, header};
use http_body_util::BodyExt;
use reversirust::domain::Picker;
use reversirust::infrastructure::web::router;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tower::ServiceExt;

/// The fixed sequence that `tests/golden/pick.go.txt` also implements.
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

struct Reply {
    status: u16,
    content_type: String,
    body: String,
    game_cookie: String,
}

/// A client that keeps cookies the way a browser does.
struct Player {
    app: Router,
    cookies: HashMap<String, String>,
}

impl Player {
    fn new(seed: u64) -> Self {
        let public = Path::new(env!("CARGO_MANIFEST_DIR")).join("public");
        let app = router(&public, Arc::new(Sequence(Mutex::new(seed)))).unwrap();
        Self {
            app,
            cookies: HashMap::new(),
        }
    }

    async fn send(&mut self, form: &str) -> Reply {
        let cookies: Vec<String> = self
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let mut request = Request::post("/FrontController")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if !cookies.is_empty() {
            request = request.header(header::COOKIE, cookies.join("; "));
        }
        let request = request.body(Body::from(form.to_owned())).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let mut game_cookie = String::new();
        for line in response.headers().get_all(header::SET_COOKIE) {
            let line = line.to_str().unwrap();
            let (name, rest) = line.split_once('=').unwrap();
            let value = rest.split(';').next().unwrap();
            if name == "reversi-game" {
                game_cookie = line.to_owned();
            }
            if line.contains("; Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
            }
        }
        Reply {
            status: response.status().as_u16(),
            content_type: response
                .headers()
                .get(header::CONTENT_TYPE)
                .map(|value| value.to_str().unwrap().to_owned())
                .unwrap_or_default(),
            body: String::from_utf8(
                response
                    .into_body()
                    .collect()
                    .await
                    .unwrap()
                    .to_bytes()
                    .to_vec(),
            )
            .unwrap(),
            game_cookie,
        }
    }

    async fn text(&mut self, form: &str) -> String {
        let reply = self.send(form).await;
        assert_eq!(
            (reply.status, reply.content_type.as_str()),
            (200, "application/json"),
            "{form}"
        );
        reply.body
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

/// The start of the SHA-256 of `text`, as `generate_test.go.txt` writes it.
fn digest(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes())[..8])
}

fn two_players(size: usize) -> String {
    // `{"Mode":1,"MasuCnt":<size>}`; the other fields take their defaults.
    format!("func=setSetting&para=%7B%22Mode%22%3A1%2C%22MasuCnt%22%3A{size}%7D")
}

fn play(y: usize, x: usize) -> String {
    format!("func=reversiPlay&y={y}&x={x}")
}

#[tokio::test]
async fn two_player_replies_match_reversigo() {
    let mut player = Player::new(1);
    let steps = [
        ("no command", String::new()),
        ("unknown command", "func=unknown".to_owned()),
        ("setSetting", two_players(8)),
        ("black 2,4", play(2, 4)),
        ("white 2,5", play(2, 5)),
        ("illegal 0,0", play(0, 0)),
        ("off board 8,0", play(8, 0)),
        ("reset", "func=reset".to_owned()),
    ];
    let mut transcript = String::new();
    for (name, form) in steps {
        let body = player.text(&form).await;
        writeln!(transcript, "== {name}\n{body}").unwrap();
    }
    let want = include_str!("golden/two_player.golden");
    for (got, want) in transcript.lines().zip(want.lines()) {
        assert_eq!(got, want);
    }
    assert_eq!(transcript.len(), want.len());
}

#[tokio::test]
async fn full_game_matches_reversigo() {
    const SIZE: usize = 6;
    let mut player = Player::new(1);
    let mut hash = Sha256::new();
    hash.update(player.text(&two_players(SIZE)).await);
    let (mut moves, mut ended, mut progressed) = (0, false, true);
    while progressed && !ended {
        progressed = false;
        for square in 0..SIZE * SIZE {
            let body = player.text(&play(square / SIZE, square % SIZE)).await;
            hash.update(&body);
            if !body.contains("そのマスには置けません。") {
                moves += 1;
                progressed = true;
            }
            if body.contains("ゲーム終了") {
                ended = true;
                break;
            }
        }
    }
    assert!(ended, "the game did not end after {moves} moves");
    assert_eq!(
        format!("moves={moves} sha256={}\n", hex(&hash.finalize())),
        include_str!("golden/full_game.golden")
    );
}

#[derive(Deserialize)]
struct Game {
    name: String,
    seed: u64,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    form: String,
    #[serde(default)]
    drop_session: bool,
    status: u16,
    body: String,
    cookie: String,
}

/// Replays the recorded games of one CPU level, and of two players for `mode1`.
async fn replay(kind: &str, want_games: usize) {
    let mut games = 0;
    for line in include_str!("golden/cpu_games.jsonl").lines() {
        let game: Game = serde_json::from_str(line).unwrap();
        if !game.name.starts_with(kind) {
            continue;
        }
        games += 1;
        let mut player = Player::new(game.seed);
        for (index, step) in game.steps.iter().enumerate() {
            if step.drop_session {
                player.cookies.remove("cookie-name");
            }
            let reply = player.send(&step.form).await;
            let cookie = if reply.game_cookie.is_empty() {
                String::new()
            } else {
                digest(&reply.game_cookie)
            };
            assert_eq!(
                (reply.status, digest(&reply.body), cookie),
                (step.status, step.body.clone(), step.cookie.clone()),
                "{} step {index} ({}) differs from reversigo\ncookie: {}\nbody: {:.2000}",
                game.name,
                step.form,
                reply.game_cookie,
                reply.body,
            );
        }
    }
    assert_eq!(games, want_games, "recorded games of {kind}");
}

#[tokio::test]
async fn weak_cpu_matches_reversigo() {
    replay("mode0-type0-", 24).await;
}

#[tokio::test]
async fn normal_cpu_matches_reversigo() {
    replay("mode0-type1-", 24).await;
}

#[tokio::test]
async fn strong_cpu_matches_reversigo() {
    replay("mode0-type2-", 24).await;
}

#[tokio::test]
async fn fairly_strong_cpu_matches_reversigo() {
    replay("mode0-type3-", 24).await;
}

#[tokio::test]
async fn two_players_match_reversigo() {
    replay("mode1-", 6).await;
}
