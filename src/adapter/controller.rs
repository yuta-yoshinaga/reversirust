//! Maps web form values to game operations and response status.

use std::collections::HashMap;

use super::presenter::WebPresenter;
use crate::domain::{Game, Setting};
use crate::usecase::{Interactor, Presenter};

/// HTTP response category selected by a controller command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The command was handled.
    Ok,
    /// The command or its setting was invalid.
    BadRequest,
    /// The session lost a game that the command needs.
    Conflict,
}

/// The status category and JSON body returned for a form command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    /// Response category.
    pub status: Status,
    /// Compact JSON body.
    pub body: String,
}

/// Executes a form command against a game without depending on an HTTP framework.
pub fn execute(form: &HashMap<String, String>, game: &mut Game, lost: bool) -> Response {
    let presenter = WebPresenter::new();
    let command = form.get("func").map(String::as_str).unwrap_or("");
    if lost && matches!(command, "reset" | "redraw" | "reversiPlay" | "undo") {
        return Response {
            status: Status::Conflict,
            body: presenter.output_unknown(),
        };
    }
    let mut interactor = Interactor::new(game, &presenter);
    let (status, body) = match command {
        "setSetting" | "resume" => {
            let setting = match form.get("para").map(String::as_str) {
                Some("null") => Ok(Setting::default()),
                Some(value) => serde_json::from_str::<Setting>(value)
                    .map_err(|error| error.to_string())
                    .and_then(|setting| setting.validate().map(|()| setting)),
                None => Err("missing setting".to_owned()),
            };
            match setting.and_then(|setting| {
                if command == "resume" {
                    interactor.resume(setting)
                } else {
                    interactor.set_setting(setting)
                }
            }) {
                Ok(body) => (Status::Ok, body),
                Err(_) => (Status::BadRequest, interactor.unknown()),
            }
        }
        "reset" => (Status::Ok, interactor.reset()),
        "redraw" => (Status::Ok, interactor.redraw()),
        "reversiPlay" => (
            Status::Ok,
            interactor.play(atoi(form.get("y")), atoi(form.get("x"))),
        ),
        "undo" => (Status::Ok, interactor.undo()),
        _ => (Status::Ok, interactor.unknown()),
    };
    Response { status, body }
}

fn atoi(value: Option<&String>) -> i64 {
    let Some(value) = value else { return 0 };
    match value.parse::<i64>() {
        Ok(number) => number,
        Err(_) => {
            let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return 0;
            }
            if value.starts_with('-') {
                i64::MIN
            } else {
                i64::MAX
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::domain::Picker;

    struct First;
    impl Picker for First {
        fn pick(&self, _: usize) -> usize {
            0
        }
    }

    fn form(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn commands_bad_settings_lost_games_and_atoi_match_contract() {
        let mut game = Game::new(Arc::new(First));
        let response = execute(&form(&[("func", "nonesuch")]), &mut game, false);
        assert_eq!(
            (response.status, response.body.as_str()),
            (Status::Ok, r#"{"Auth":"","Callbacks":{"Funcs":[]}}"#)
        );
        for command in ["reset", "redraw", "undo", "reversiPlay"] {
            let response = execute(&form(&[("func", command)]), &mut game, true);
            assert_eq!(response.status, Status::Conflict);
            assert_eq!(response.body, r#"{"Auth":"","Callbacks":{"Funcs":[]}}"#);
        }
        for (value, expected) in [
            ("bad", 0),
            ("9223372036854775808", i64::MAX),
            ("-9223372036854775809", i64::MIN),
            ("+12", 12),
        ] {
            assert_eq!(atoi(Some(&value.to_owned())), expected);
        }
        for para in [
            "{",
            "",
            r#"{"MasuCnt":"8"}"#,
            r#"{"MasuCnt":0}"#,
            r#"{"MasuCnt":21}"#,
            r#"{"Player":0}"#,
            r#"{"Player":3}"#,
            r#"{"Mode":2}"#,
        ] {
            let before_size = game.setting().size;
            let bad = execute(
                &form(&[("func", "setSetting"), ("para", para)]),
                &mut game,
                false,
            );
            assert_eq!(bad.status, Status::BadRequest, "setting {para}");
            assert_eq!(
                game.setting().size,
                before_size,
                "setting {para} changed game"
            );
        }
        let null = execute(
            &form(&[("func", "setSetting"), ("para", "null")]),
            &mut game,
            false,
        );
        assert_eq!(null.status, Status::Ok);
        let resumed = execute(
            &form(&[("func", "resume"), ("para", r#"{"Mode":1,"MasuCnt":6}"#)]),
            &mut game,
            false,
        );
        assert_eq!(resumed.status, Status::Ok);
        assert_eq!(game.setting().size, 6);
    }

    #[test]
    fn golden_two_player_transcript_matches_byte_for_byte() {
        let mut game = Game::new(Arc::new(First));
        let steps = [
            ("no command", form(&[])),
            ("unknown command", form(&[("func", "unknown")])),
            (
                "setSetting",
                form(&[
                    ("func", "setSetting"),
                    ("para", r#"{"Mode":1,"MasuCnt":8}"#),
                ]),
            ),
            (
                "black 2,4",
                form(&[("func", "reversiPlay"), ("y", "2"), ("x", "4")]),
            ),
            (
                "white 2,5",
                form(&[("func", "reversiPlay"), ("y", "2"), ("x", "5")]),
            ),
            (
                "illegal 0,0",
                form(&[("func", "reversiPlay"), ("y", "0"), ("x", "0")]),
            ),
            (
                "off board 8,0",
                form(&[("func", "reversiPlay"), ("y", "8"), ("x", "0")]),
            ),
            ("reset", form(&[("func", "reset")])),
        ];
        let mut transcript = String::new();
        for (name, form) in steps {
            let response = execute(&form, &mut game, false);
            assert_eq!(response.status, Status::Ok);
            if name == "black 2,4" {
                assert_eq!(game.moves().len(), 1);
            }
            transcript.push_str(&format!("== {name}\n{}\n", response.body));
        }
        let expected = include_bytes!("../../tests/golden/two_player.golden");
        let mismatch = transcript
            .as_bytes()
            .iter()
            .zip(expected.iter())
            .position(|(got, want)| got != want);
        assert!(
            transcript.as_bytes() == expected,
            "first mismatch at {:?}; got {:?}; want {:?}",
            mismatch,
            mismatch.map(|index| String::from_utf8_lossy(
                &transcript.as_bytes()
                    [index.saturating_sub(80)..(index + 80).min(transcript.len())]
            )
            .into_owned()),
            mismatch.map(|index| {
                String::from_utf8_lossy(
                    &expected[index.saturating_sub(80)..(index + 80).min(expected.len())],
                )
                .into_owned()
            })
        );
    }
}
