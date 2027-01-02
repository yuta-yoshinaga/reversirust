//! Validated game settings.

use super::Color;

macro_rules! numeric_enum {
    ($name:ident { $($number:literal => $variant:ident),+ $(,)? }) => {
        #[doc = concat!(stringify!($name), " setting value.")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Validated game settings.
#[derive(Clone, Debug)]
pub struct Setting {
    /// Game mode.
    pub mode: Mode,
    /// CPU level.
    pub level: Level,
    /// Human color in CPU mode.
    pub player: Color,
    /// Move hint visibility.
    pub assist: Assist,
    /// Animation speed.
    pub speed: Speed,
    /// Whether the final animation is enabled.
    pub end_anim: bool,
    /// Board size menu position.
    pub masu_cnt_menu: i32,
    /// Number of squares on each side.
    pub size: usize,
    /// Delay before final animation, in milliseconds.
    pub end_interval: i64,
    /// Black stone page color.
    pub player_color1: String,
    /// White stone page color.
    pub player_color2: String,
    /// Board background page color.
    pub background_color: String,
    /// Board border page color.
    pub border_color: String,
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
                "board size {} is outside the allowed range 6-20",
                self.size
            ));
        }
        for color in [
            &self.player_color1,
            &self.player_color2,
            &self.background_color,
            &self.border_color,
        ] {
            if color.len() > 64 {
                return Err(format!(
                    "page color length {} exceeds maximum 64 bytes",
                    color.len()
                ));
            }
        }
        Ok(())
    }

    /// Returns the CPU delay selected by the animation speed.
    pub const fn play_cpu_interval(&self) -> i64 {
        match self.speed {
            Speed::Fast => 0,
            Speed::Normal => 500,
            Speed::Slow => 1000,
        }
    }
    /// Returns the changed square drawing delay selected by the animation speed.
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
