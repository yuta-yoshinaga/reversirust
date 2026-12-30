//! Coordinates domain operations and presentation.

use crate::domain::{Game, Setting};

/// Formats domain events for an output boundary.
pub trait Presenter {
    /// Formats a successful operation and its events.
    fn output(&self, events: &[crate::domain::Event]) -> String;
    /// Formats an unknown command.
    fn output_unknown(&self) -> String;
}

/// Applies game commands and sends their events to a presenter.
pub struct Interactor<'a, P> {
    game: &'a mut Game,
    presenter: &'a P,
}

impl<'a, P: Presenter> Interactor<'a, P> {
    /// Creates an interactor for one game and presenter.
    pub fn new(game: &'a mut Game, presenter: &'a P) -> Self {
        Self { game, presenter }
    }

    /// Starts a game with validated settings.
    pub fn set_setting(&mut self, setting: Setting) -> Result<String, String> {
        self.game.start(setting)?;
        Ok(self.output_events())
    }

    /// Continues a compatible game or starts a new one.
    pub fn resume(&mut self, setting: Setting) -> Result<String, String> {
        setting.validate()?;
        if !self.game.continue_with(&setting) {
            self.game.start(setting)?;
        }
        Ok(self.output_events())
    }

    /// Resets the current game.
    pub fn reset(&mut self) -> String {
        self.game.reset();
        self.output_events()
    }

    /// Redraws the current game.
    pub fn redraw(&mut self) -> String {
        self.game.redraw();
        self.output_events()
    }

    /// Plays a move at the supplied row and column.
    pub fn play(&mut self, y: i64, x: i64) -> String {
        self.game.play(y, x);
        self.output_events()
    }

    /// Takes back the last move.
    pub fn undo(&mut self) -> String {
        self.game.undo();
        self.output_events()
    }

    /// Formats an unknown command.
    pub fn unknown(&self) -> String {
        self.presenter.output_unknown()
    }

    fn output_events(&mut self) -> String {
        self.presenter.output(&self.game.take_events())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::domain::{Event, Picker};

    struct First;
    impl Picker for First {
        fn pick(&self, _: usize) -> usize {
            0
        }
    }

    #[derive(Default)]
    struct Capture(std::cell::RefCell<Vec<Vec<Event>>>);
    impl Presenter for Capture {
        fn output(&self, events: &[Event]) -> String {
            self.0.borrow_mut().push(events.to_vec());
            "ok".into()
        }
        fn output_unknown(&self) -> String {
            "unknown".into()
        }
    }

    #[test]
    fn commands_forward_events_and_invalid_settings_leave_game_alone() {
        let mut game = Game::new(Arc::new(First));
        let presenter = Capture::default();
        let mut interactor = Interactor::new(&mut game, &presenter);
        assert_eq!(interactor.set_setting(Setting::default()).unwrap(), "ok");
        let before = interactor.game.setting().size;
        let invalid = Setting {
            size: 21,
            ..Setting::default()
        };
        assert!(interactor.set_setting(invalid).is_err());
        assert_eq!(interactor.game.setting().size, before);
        assert_eq!(interactor.unknown(), "unknown");
        assert_eq!(presenter.0.borrow().len(), 1);
    }

    #[test]
    fn resume_reset_redraw_play_and_undo_forward_their_events() {
        let mut game = Game::new(Arc::new(First));
        let presenter = Capture::default();
        let mut interactor = Interactor::new(&mut game, &presenter);
        assert_eq!(interactor.resume(Setting::default()).unwrap(), "ok");
        assert_eq!(interactor.resume(Setting::default()).unwrap(), "ok");
        assert_eq!(interactor.reset(), "ok");
        assert_eq!(interactor.redraw(), "ok");
        assert_eq!(interactor.play(2, 4), "ok");
        assert_eq!(interactor.undo(), "ok");
        assert_eq!(presenter.0.borrow().len(), 6);
    }
}
