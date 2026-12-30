//! In-memory sessions and per-game serialization.

use crate::domain::{Game, Picker};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(24 * 60 * 60);
const LIMIT: usize = 10_000;

pub(super) struct Sessions {
    entries: Mutex<HashMap<String, Entry>>,
    ttl: Duration,
    limit: usize,
}

pub(super) struct Session {
    pub(super) game: Arc<Mutex<Game>>,
    pub(super) lost: bool,
}

struct Entry {
    game: Arc<Mutex<Game>>,
    last_used: Instant,
}

impl Sessions {
    pub(super) fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl: TTL,
            limit: LIMIT,
        }
    }

    pub(super) fn get_or_restore(
        &self,
        id: Option<&str>,
        picker: Arc<dyn Picker>,
        restored: Option<Game>,
    ) -> (String, Session) {
        self.get_at(id, picker, Instant::now(), restored)
    }

    fn get_at(
        &self,
        id: Option<&str>,
        picker: Arc<dyn Picker>,
        now: Instant,
        restored: Option<Game>,
    ) -> (String, Session) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        entries.retain(|_, entry| now.duration_since(entry.last_used) < self.ttl);
        if let Some(id) = id
            && let Some(entry) = entries.get_mut(id)
        {
            entry.last_used = now;
            return (
                id.to_owned(),
                Session {
                    game: Arc::clone(&entry.game),
                    lost: false,
                },
            );
        }
        let fresh_id = new_id();
        let lost = id.is_some() && restored.is_none();
        let game = Arc::new(Mutex::new(restored.unwrap_or_else(|| Game::new(picker))));
        if entries.len() >= self.limit
            && let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(id, _)| id.clone())
        {
            entries.remove(&oldest);
        }
        entries.insert(
            fresh_id.clone(),
            Entry {
                game: Arc::clone(&game),
                last_used: now,
            },
        );
        (fresh_id, Session { game, lost })
    }

    #[cfg(test)]
    fn with_clock(capacity: usize, ttl: Duration, now: Instant) -> Self {
        let _ = now;
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl,
            limit: capacity,
        }
    }
}

fn new_id() -> String {
    use rand::Rng;
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct First;
    impl Picker for First {
        fn pick(&self, _: usize) -> usize {
            0
        }
    }

    #[test]
    fn expires_idle_sessions_and_evicts_oldest_at_capacity() {
        let start = Instant::now();
        let picker: Arc<dyn Picker> = Arc::new(First);
        let store = Sessions::with_clock(2, Duration::from_secs(10), start);
        let (first, _) = store.get_at(None, Arc::clone(&picker), start, None);
        let (second, _) = store.get_at(
            None,
            Arc::clone(&picker),
            start + Duration::from_secs(1),
            None,
        );
        let (_, _) = store.get_at(
            Some(&first),
            Arc::clone(&picker),
            start + Duration::from_secs(2),
            None,
        );
        let (third, _) = store.get_at(
            None,
            Arc::clone(&picker),
            start + Duration::from_secs(3),
            None,
        );
        assert!(store.entries.lock().unwrap().contains_key(&first));
        assert!(!store.entries.lock().unwrap().contains_key(&second));
        assert!(store.entries.lock().unwrap().contains_key(&third));
        let (_, lost) = store.get_at(
            Some(&first),
            Arc::clone(&picker),
            start + Duration::from_secs(13),
            None,
        );
        assert!(lost.lost);
        assert_eq!(store.entries.lock().unwrap().len(), 1);
    }
}
