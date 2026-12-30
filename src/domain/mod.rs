//! Reversi colors, settings, board rules, and domain events.

mod board;
mod color;
mod event;
mod game;
mod setting;

pub use board::{Board, Mark, Point};
pub use color::Color;
pub use event::Event;
pub use game::{Game, Move};
pub use setting::{Assist, Level, Mode, Setting, Speed};

/// Selects an index from a nonempty choice list for deterministic game tests.
pub trait Picker: Send + Sync {
    /// Returns a value in the range `0..n`.
    fn pick(&self, n: usize) -> usize;
}

mod cpu;
mod search;
