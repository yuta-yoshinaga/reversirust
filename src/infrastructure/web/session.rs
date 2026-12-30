//! Sessions in memory.
//!
//! A restart loses them, and then the game comes back from its cookie. So may a
//! session that is idle for long or one too many.

use crate::domain::Game;
use rand::Rng;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(24 * 60 * 60);
const LIMIT: usize = 10_000;

/// A game that its requests play one after another.
pub(super) type SharedGame = Arc<tokio::sync::Mutex<Game>>;

#[derive(Default)]
pub(super) struct Sessions(Mutex<HashMap<String, Entry>>);

struct Entry {
    game: SharedGame,
    last_used: Instant,
}

impl Sessions {
    /// Returns the game of a session that has not expired.
    pub(super) fn find(&self, id: &str, now: Instant) -> Option<SharedGame> {
        let mut entries = self.entries();
        let entry = entries.get_mut(id).filter(|entry| entry.is_live(now))?;
        entry.last_used = now;
        Some(Arc::clone(&entry.game))
    }

    /// Stores a game under a new ID and returns the ID. It never takes an ID from
    /// the browser, so that nobody can choose the session of another player.
    pub(super) fn insert(&self, game: SharedGame, now: Instant) -> String {
        let id = new_id();
        self.store(id.clone(), game, now);
        id
    }

    /// Stores a game under an ID that this server gave out. It pushes out the
    /// oldest session only to make room for another one.
    pub(super) fn store(&self, id: String, game: SharedGame, now: Instant) {
        let mut entries = self.entries();
        entries.retain(|_, entry| entry.is_live(now));
        if entries.len() >= LIMIT && !entries.contains_key(&id) {
            let oldest = entries.iter().min_by_key(|(_, entry)| entry.last_used);
            if let Some(oldest) = oldest.map(|(id, _)| id.clone()) {
                entries.remove(&oldest);
            }
        }
        entries.insert(
            id,
            Entry {
                game,
                last_used: now,
            },
        );
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Entry {
    fn is_live(&self, now: Instant) -> bool {
        now.duration_since(self.last_used) < TTL
    }
}

fn new_id() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Picker;

    struct First;
    impl Picker for First {
        fn pick(&self, _: usize) -> usize {
            0
        }
    }

    fn game() -> SharedGame {
        Arc::new(tokio::sync::Mutex::new(Game::new(Arc::new(First))))
    }

    #[test]
    fn a_session_expires_a_day_after_its_last_use() {
        let sessions = Sessions::default();
        let start = Instant::now();
        let id = sessions.insert(game(), start);
        let used = start + TTL - Duration::from_secs(1);
        assert!(sessions.find(&id, used).is_some());
        assert!(
            sessions
                .find(&id, used + TTL - Duration::from_secs(1))
                .is_some()
        );
        // Nothing has removed it yet, but it must not count as stored.
        assert!(sessions.find(&id, used + 3 * TTL).is_none());
        sessions.insert(game(), used + 3 * TTL);
        assert_eq!(sessions.entries().len(), 1);
    }

    #[test]
    fn only_a_new_session_pushes_out_the_oldest() {
        let sessions = Sessions::default();
        let start = Instant::now();
        let shared = game();
        let first = sessions.insert(Arc::clone(&shared), start);
        let second = sessions.insert(Arc::clone(&shared), start + Duration::from_secs(1));
        for _ in 2..LIMIT {
            sessions.insert(Arc::clone(&shared), start + Duration::from_secs(2));
        }
        let later = start + Duration::from_secs(3);
        assert!(sessions.find(&first, later).is_some());
        sessions.store(first.clone(), Arc::clone(&shared), later);
        assert!(sessions.entries().contains_key(&second));
        assert_eq!(sessions.entries().len(), LIMIT);
        sessions.insert(shared, later);
        assert_eq!(sessions.entries().len(), LIMIT);
        assert!(sessions.find(&first, later).is_some());
        assert!(sessions.find(&second, later).is_none());
    }

    #[test]
    fn an_unknown_id_has_no_game() {
        assert!(Sessions::default().find("", Instant::now()).is_none());
    }
}
