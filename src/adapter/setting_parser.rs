//! Parses and validates settings from the page protocol.

use serde::Deserialize;

use crate::domain::{Assist, Color, Level, Mode, Setting, Speed};

/// The fields in the order and with the names of the page.
#[derive(Deserialize)]
#[serde(default)]
struct InputSetting {
    #[serde(rename = "Mode")]
    mode: i32,
    #[serde(rename = "Type")]
    level: i32,
    #[serde(rename = "Player")]
    player: u8,
    #[serde(rename = "Assist")]
    assist: i32,
    #[serde(rename = "GameSpd")]
    speed: i32,
    #[serde(rename = "EndAnim")]
    end_anim: i32,
    #[serde(rename = "MasuCntMenu")]
    masu_cnt_menu: i32,
    #[serde(rename = "MasuCnt")]
    size: usize,
    #[serde(rename = "EndInterVal")]
    end_interval: i64,
    #[serde(rename = "PlayerColor1")]
    player_color1: String,
    #[serde(rename = "PlayerColor2")]
    player_color2: String,
    #[serde(rename = "BackGroundColor")]
    background_color: String,
    #[serde(rename = "BorderColor")]
    border_color: String,
}

impl Default for InputSetting {
    fn default() -> Self {
        let setting = Setting::default();
        Self {
            mode: setting.mode.into(),
            level: setting.level.into(),
            player: setting.player.page_number(),
            assist: setting.assist.into(),
            speed: setting.speed.into(),
            end_anim: setting.end_anim.into(),
            masu_cnt_menu: setting.masu_cnt_menu,
            size: setting.size,
            end_interval: setting.end_interval,
            player_color1: setting.player_color1,
            player_color2: setting.player_color2,
            background_color: setting.background_color,
            border_color: setting.border_color,
        }
    }
}

impl TryFrom<InputSetting> for Setting {
    type Error = String;

    fn try_from(input: InputSetting) -> Result<Self, Self::Error> {
        let setting = Self {
            mode: Mode::try_from(input.mode)?,
            level: Level::try_from(input.level)?,
            player: Color::try_from(input.player)?,
            assist: Assist::try_from(input.assist)?,
            speed: Speed::try_from(input.speed)?,
            end_anim: match input.end_anim {
                0 => false,
                1 => true,
                value => return Err(format!("invalid EndAnim value {value}")),
            },
            masu_cnt_menu: input.masu_cnt_menu,
            size: input.size,
            end_interval: input.end_interval,
            player_color1: input.player_color1,
            player_color2: input.player_color2,
            background_color: input.background_color,
            border_color: input.border_color,
        };
        setting.validate()?;
        Ok(setting)
    }
}

/// Reads the settings of the page; `null` stands for the defaults.
pub(super) fn parse(value: Option<&str>) -> Result<Setting, String> {
    match value {
        Some("null") => Ok(Setting::default()),
        Some(value) => serde_json::from_str::<InputSetting>(value)
            .map_err(|error| error.to_string())
            .and_then(Setting::try_from),
        None => Err("missing setting".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_interval_calculation_match_go() {
        let s = Setting::default();
        assert_eq!(
            (
                s.play_cpu_interval(),
                s.play_draw_interval(),
                s.end_draw_interval()
            ),
            (500, 50, 46)
        );
        let parsed = parse(Some(
            r#"{"GameSpd":2,"MasuCnt":6,"PlayCpuInterVal":4,"EndInterVal":-8}"#,
        ))
        .unwrap();
        assert_eq!(
            (
                parsed.play_cpu_interval(),
                parsed.play_draw_interval(),
                parsed.end_draw_interval(),
                parsed.end_interval
            ),
            (1000, 100, 166, -8)
        );
    }

    #[test]
    fn preserves_json_setting_shapes_and_validation() {
        assert_eq!(
            serde_json::from_str::<InputSetting>(r#"{"MasuCnt":5}"#)
                .unwrap()
                .size,
            5
        );
        assert!(parse(Some(r#"{"MasuCnt":5}"#)).is_err());
        assert!(parse(Some(r#"{"Mode":"0"}"#)).is_err());
        let long_color = parse(Some(&format!(r#"{{"PlayerColor1":"{}"}}"#, "x".repeat(65))));
        assert!(long_color.is_err());
        assert!(parse(Some(r#"{"Assist":2}"#)).is_err());
        assert_eq!(parse(Some("null")).unwrap().size, Setting::default().size);
        assert!(parse(None).is_err());
        assert!(parse(Some(r#"{"Mode":0,"Mode":1}"#)).is_err());
        assert_eq!(
            parse(Some(
                r##"[0,1,1,1,1,0,1,8,500,"#000000","#FFFFFF","#00FF00","#000000"]"##
            ))
            .unwrap()
            .mode,
            Mode::Cpu
        );
        let short_array = parse(Some(r#"[0,1,1,1,1,0,1,8,500]"#)).unwrap();
        assert_eq!(short_array.end_interval, 500);
        assert_eq!(short_array.border_color, "#000000");
        assert!(parse(Some(r#"{"MasuCnt":18446744073709551616}"#)).is_err());
        assert!(parse(Some(r#"{"EndInterVal":9223372036854775808}"#)).is_err());
        assert!(parse(Some(r#"{"MasuCnt":"8"}"#)).is_err());
    }
}
