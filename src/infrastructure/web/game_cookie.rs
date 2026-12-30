//! Validated browser cookie representation of an unfinished game.

use crate::domain::{Game, Level, Mode, Point, Setting};
use std::sync::Arc;

pub(super) fn encode(game: &Game) -> String {
    let setting = game.setting();
    let flag = i32::from(game.undone());
    let moves = game
        .moves()
        .iter()
        .map(|movement| format!("{}{}", base36(movement.point.y), base36(movement.point.x)))
        .collect::<String>();
    format!(
        "2.{}.{}.{}.{}.{}.{}.{}.{}.{}",
        i32::from(setting.mode),
        i32::from(setting.level),
        u8::from(setting.player),
        i32::from(setting.assist),
        i32::from(setting.speed),
        i32::from(setting.end_anim),
        setting.size,
        flag,
        moves
    )
}

pub(super) fn decode(value: &str, picker: Arc<dyn crate::domain::Picker>) -> Result<Game, String> {
    if value.len() > 64 + 2 * 20 * 20 || !value.is_ascii() {
        return Err("saved game is too long or not ASCII".into());
    }
    let fields: Vec<&str> = value.split('.').collect();
    if fields.len() != 10 || fields[0] != "2" {
        return Err("unknown saved game format".into());
    }
    let number = |index: usize| {
        fields[index]
            .parse::<i32>()
            .map_err(|_| "invalid saved setting".to_owned())
    };
    let mode = Mode::try_from(number(1)?)?;
    let level = Level::try_from(number(2)?)?;
    let player = crate::domain::Color::try_from(
        u8::try_from(number(3)?).map_err(|_| "invalid player color")?,
    )?;
    let assist = crate::domain::Assist::try_from(number(4)?)?;
    let speed = crate::domain::Speed::try_from(number(5)?)?;
    let end_anim = match number(6)? {
        0 => false,
        1 => true,
        _ => return Err("invalid animation flag".into()),
    };
    let size = usize::try_from(number(7)?).map_err(|_| "invalid board size".to_owned())?;
    let undone = match number(8)? {
        0 => false,
        1 => true,
        _ => return Err("invalid undo flag".into()),
    };
    let setting = Setting {
        mode,
        level,
        player,
        assist,
        speed,
        end_anim,
        size,
        ..Setting::default()
    };
    setting.validate()?;
    let state = fields[9];
    if state.len() % 2 != 0
        || !state
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
    {
        return Err("invalid move list".into());
    }
    let mut points = Vec::with_capacity(state.len() / 2);
    let (pairs, _) = state.as_bytes().as_chunks::<2>();
    for pair in pairs {
        let square = (digit(pair[0])? * 36) + digit(pair[1])?;
        points.push(Point {
            y: square / 36,
            x: square % 36,
        });
    }
    Game::replay(setting, &points, undone, picker)
}

fn digit(byte: u8) -> Result<usize, String> {
    match byte {
        b'0'..=b'9' => Ok((byte - b'0') as usize),
        b'a'..=b'z' => Ok((byte - b'a' + 10) as usize),
        _ => Err("invalid move digit".into()),
    }
}

fn base36(value: usize) -> char {
    char::from_digit(value as u32, 36).expect("board coordinates fit one base-36 digit")
}

#[cfg(test)]
mod tests {
    use super::*;
    struct First;
    impl crate::domain::Picker for First {
        fn pick(&self, _: usize) -> usize {
            0
        }
    }

    #[test]
    fn cookie_round_trips_and_rejects_bad_state() {
        let picker: Arc<dyn crate::domain::Picker> = Arc::new(First);
        let mut game = Game::new(Arc::clone(&picker));
        game.start(Setting {
            mode: Mode::TwoPlayers,
            size: 8,
            ..Setting::default()
        })
        .unwrap();
        game.play(2, 4);
        game.take_events();
        let saved = encode(&game);
        let restored = decode(&saved, Arc::clone(&picker)).unwrap();
        assert_eq!(encode(&restored), saved);
        for invalid in [
            "1.0.1.1.1.1.1.8.0.",
            "2.0.1.1.1.1.1.8.0.2z",
            "2.0.1.1.1.1.1.8.2.",
        ] {
            assert!(decode(invalid, Arc::clone(&picker)).is_err());
        }
    }
}
