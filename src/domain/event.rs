//! Domain events emitted for page drawing and game summaries.

use super::{Color, Point, setting::Level};

/// One of the eight events understood by the Reversi page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Draws a square, its stone, legal mark, and capture count.
    DrawSingle {
        /// Square being drawn.
        point: Point,
        /// Stone on the square.
        stone: Option<Color>,
        /// Legal marker, zero through two.
        mark: u8,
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
    Wait(u64),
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn event_payloads_preserve_all_eight_kinds() {
        let events = [
            Event::DrawSingle {
                point: Point { y: 2, x: 3 },
                stone: None,
                mark: 2,
                count: 4,
            },
            Event::CurColMsg("black".into()),
            Event::CurStsMsg("2-2".into()),
            Event::ViewMsgDlg {
                title: "end".into(),
                text: "draw".into(),
            },
            Event::Wait(25),
            Event::LastMove(None),
            Event::GameResult {
                winner: None,
                player: Some(Color::Black),
                level: Some(Level::Normal),
            },
            Event::Moves {
                moves: "1: d3".into(),
                can_undo: true,
            },
        ];
        assert_eq!(events.len(), 8);
        assert!(matches!(
            events[0],
            Event::DrawSingle {
                mark: 2,
                count: 4,
                ..
            }
        ));
    }
}
