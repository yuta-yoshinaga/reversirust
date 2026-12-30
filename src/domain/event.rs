//! Domain events emitted for page drawing and game summaries.

use super::{Color, Mark, Point, setting::Level};

/// One of the eight events understood by the Reversi page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Draws a square, its stone, legal mark, and capture count.
    DrawSingle {
        /// Square being drawn.
        point: Point,
        /// Stone on the square.
        stone: Option<Color>,
        /// Whether a move there is legal.
        mark: Mark,
        /// Opponent stones captured by this move.
        count: usize,
    },
    /// Displays the current color message.
    CurColMsg(String),
    /// Displays the current stone count message.
    CurStsMsg(String),
    /// Displays a dialog title and body.
    ViewMsgDlg {
        /// Dialog heading.
        title: String,
        /// Dialog text.
        text: String,
    },
    /// Waits for a number of milliseconds.
    Wait(i64),
    /// Marks the previous move, or clears the mark.
    LastMove(Option<Point>),
    /// Announces the winner and optional CPU record context.
    GameResult {
        /// Winning color, absent for a draw.
        winner: Option<Color>,
        /// Human color for CPU records.
        player: Option<Color>,
        /// CPU level for CPU records.
        level: Option<Level>,
    },
    /// Sends the formatted move history and undo availability.
    Moves {
        /// Formatted move list.
        moves: String,
        /// Whether undo is available.
        can_undo: bool,
    },
}
