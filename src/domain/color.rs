//! Stone colors used by the board and page protocol.

/// A stone color; an empty square is represented by `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// First player color.
    Black,
    /// Second player color.
    White,
}

impl Color {
    /// Returns the opposing stone color.
    pub const fn opponent(self) -> Self {
        match self {
            Self::Black => Self::White,
            Self::White => Self::Black,
        }
    }

    /// Converts the page protocol number to a stone color.
    pub const fn from_page_number(number: u8) -> Option<Self> {
        match number {
            1 => Some(Self::Black),
            2 => Some(Self::White),
            _ => None,
        }
    }

    /// Returns the page protocol number for this color.
    pub const fn page_number(self) -> u8 {
        match self {
            Self::Black => 1,
            Self::White => 2,
        }
    }
}

impl From<Color> for u8 {
    fn from(color: Color) -> Self {
        color.page_number()
    }
}

impl TryFrom<u8> for Color {
    type Error = String;

    fn try_from(number: u8) -> Result<Self, Self::Error> {
        Self::from_page_number(number).ok_or_else(|| format!("invalid color {number}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_numbers_and_opponents_match_protocol() {
        assert_eq!(Color::from_page_number(1), Some(Color::Black));
        assert_eq!(Color::from_page_number(2), Some(Color::White));
        assert_eq!(Color::from_page_number(0), None);
        assert_eq!(Color::Black.opponent(), Color::White);
        assert_eq!(Color::White.page_number(), 2);
        assert_eq!(Color::try_from(1), Ok(Color::Black));
        assert_eq!(u8::from(Color::White), 2);
    }
}
