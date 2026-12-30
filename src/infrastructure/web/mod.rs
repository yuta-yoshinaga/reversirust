//! HTTP server adapter.

mod assets;
mod game_cookie;
mod router;
mod session;
mod version;

pub use router::router;

use crate::domain::Picker;
use rand::RngExt;
use std::sync::Arc;

/// Picks CPU moves with the operating system random number generator.
pub struct RandomPicker;

impl Picker for RandomPicker {
    fn pick(&self, n: usize) -> usize {
        rand::rng().random_range(0..n)
    }
}

/// Builds the production game picker.
pub fn random_picker() -> Arc<dyn Picker> {
    Arc::new(RandomPicker)
}
