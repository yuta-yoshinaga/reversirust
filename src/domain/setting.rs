//! Validated game settings using the page's established JSON field names.

use serde::Deserialize;

use super::Color;

macro_rules! numeric_enum {
    ($name:ident { $($number:literal => $variant:ident),+ $(,)? }) => {
        #[doc = concat!(stringify!($name), " setting value.")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
        #[serde(try_from = "i32")]
        pub enum $name { $(#[doc = stringify!($variant)] $variant),+ }
        impl From<$name> for i32 {
            fn from(value: $name) -> Self { match value { $($name::$variant => $number),+ } }
        }
        impl TryFrom<i32> for $name {
            type Error = String;
            fn try_from(value: i32) -> Result<Self, Self::Error> {
                match value { $($number => Ok(Self::$variant),)+ _ => Err(format!("invalid {} value {value}", stringify!($name))) }
            }
        }
    };
}

numeric_enum!(Mode { 0 => Cpu, 1 => TwoPlayers });
numeric_enum!(Level { 0 => Weak, 1 => Normal, 2 => Strong, 3 => FairlyStrong });
numeric_enum!(Assist { 0 => Off, 1 => On });
numeric_enum!(Speed { 0 => Fast, 1 => Normal, 2 => Slow });

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
/// Page settings with Go-compatible field names.
pub struct Setting {
    /// Game mode.
    #[serde(rename = "Mode")]
    pub mode: Mode,
    /// CPU level.
    #[serde(rename = "Type")]
    pub level: Level,
    /// Human color in CPU mode.
    #[serde(rename = "Player")]
    pub player: Color,
    /// Move hint visibility.
    #[serde(rename = "Assist")]
    pub assist: Assist,
    /// Animation speed.
    #[serde(rename = "GameSpd")]
    pub speed: Speed,
    /// Whether the final animation is enabled.
    #[serde(rename = "EndAnim", with = "numeric_bool")]
    pub end_anim: bool,
    /// Board size menu position.
    #[serde(rename = "MasuCntMenu")]
    pub masu_cnt_menu: i32,
    /// Number of squares on each side.
    #[serde(rename = "MasuCnt")]
    pub size: usize,
    /// Delay before final animation, in milliseconds.
    #[serde(rename = "EndInterVal")]
    pub end_interval: i64,
    /// Black stone page color.
    #[serde(rename = "PlayerColor1")]
    pub player_color1: String,
    /// White stone page color.
    #[serde(rename = "PlayerColor2")]
    pub player_color2: String,
    /// Board background page color.
    #[serde(rename = "BackGroundColor")]
    pub background_color: String,
    /// Board border page color.
    #[serde(rename = "BorderColor")]
    pub border_color: String,
}

mod numeric_bool {
    use serde::{Deserialize, Deserializer};
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
        match i32::deserialize(deserializer)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(serde::de::Error::custom("EndAnim must be 0 or 1")),
        }
    }
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            mode: Mode::Cpu,
            level: Level::Normal,
            player: Color::Black,
            assist: Assist::On,
            speed: Speed::Normal,
            end_anim: true,
            masu_cnt_menu: 1,
            size: 8,
            end_interval: 500,
            player_color1: "#000000".into(),
            player_color2: "#FFFFFF".into(),
            background_color: "#00FF00".into(),
            border_color: "#000000".into(),
        }
    }
}

impl Setting {
    /// Checks supported board size and page color byte lengths.
    pub fn validate(&self) -> Result<(), String> {
        if !(6..=20).contains(&self.size) {
            return Err(format!(
                "MasuCnt {} is outside the allowed range 6-20",
                self.size
            ));
        }
        for (name, color) in [
            ("PlayerColor1", &self.player_color1),
            ("PlayerColor2", &self.player_color2),
            ("BackGroundColor", &self.background_color),
            ("BorderColor", &self.border_color),
        ] {
            if color.len() > 64 {
                return Err(format!(
                    "{name} length {} exceeds maximum 64 bytes",
                    color.len()
                ));
            }
        }
        Ok(())
    }

    /// Returns the CPU delay selected by `GameSpd`, in milliseconds.
    pub const fn play_cpu_interval(&self) -> i64 {
        match self.speed {
            Speed::Fast => 0,
            Speed::Normal => 500,
            Speed::Slow => 1000,
        }
    }
    /// Returns the changed square drawing delay selected by `GameSpd`.
    pub const fn play_draw_interval(&self) -> i64 {
        match self.speed {
            Speed::Fast => 0,
            Speed::Normal => 50,
            Speed::Slow => 100,
        }
    }
    /// Returns the final animation step delay for this board size.
    pub const fn end_draw_interval(&self) -> i64 {
        let total = match self.speed {
            Speed::Fast => 1000,
            Speed::Normal => 3000,
            Speed::Slow => 6000,
        };
        total / (self.size as i64 * self.size as i64)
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
        let parsed: Setting = serde_json::from_str(
            r#"{"GameSpd":2,"MasuCnt":6,"PlayCpuInterVal":4,"EndInterVal":-8}"#,
        )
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
    fn rejects_wrong_types_ranges_and_long_colors() {
        assert_eq!(
            serde_json::from_str::<Setting>(r#"{"MasuCnt":5}"#)
                .unwrap()
                .size,
            5
        );
        assert!(serde_json::from_str::<Setting>(r#"{"Mode":"0"}"#).is_err());
        let long_color: Setting =
            serde_json::from_str(&format!(r#"{{"PlayerColor1":"{}"}}"#, "x".repeat(65))).unwrap();
        assert!(long_color.validate().is_err());
        assert!(serde_json::from_str::<Setting>(r#"{"Assist":2}"#).is_err());
    }
}
