//! HTTP server adapter.

mod assets;
mod game_cookie;
mod router;
mod server;
mod session;
mod version;

pub use router::router;
pub use server::{Limits, serve};

use crate::domain::Picker;
use rand::RngExt;
use std::sync::Arc;

/// Picks CPU moves with the default random number generator.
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
