//! What a network answered a moment ago, so that opening the same profile
//! again does not ask it again.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Answers by key, each good for a while. An error is never kept.
#[derive(Debug)]
pub struct Recent<T> {
    good_for: Duration,
    answers: Mutex<HashMap<String, (Instant, T)>>,
}

impl<T: Clone> Recent<T> {
    pub fn new(good_for: Duration) -> Self {
        Self {
            good_for,
            answers: Mutex::default(),
        }
    }

    fn answers(&self) -> MutexGuard<'_, HashMap<String, (Instant, T)>> {
        self.answers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self, key: &str) -> Option<T> {
        self.get_at(key, Instant::now())
    }

    fn get_at(&self, key: &str, now: Instant) -> Option<T> {
        self.answers()
            .get(key)
            .filter(|(at, _)| now.duration_since(*at) < self.good_for)
            .map(|(_, answer)| answer.clone())
    }

    /// Keeps an answer, and drops those past their time.
    pub fn keep(&self, key: &str, answer: T) {
        let now = Instant::now();
        let mut answers = self.answers();
        answers.retain(|_, (at, _)| now.duration_since(*at) < self.good_for);
        answers.insert(key.to_owned(), (now, answer));
    }

    /// What `key` stood for changed.
    pub fn forget(&self, key: &str) {
        self.answers().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_good_for_its_time_or_until_forgotten() {
        let recent = Recent::new(Duration::from_secs(60));
        recent.keep("ann", 1);
        assert_eq!(recent.get("ann"), Some(1));
        assert_eq!(recent.get("bob"), None);
        let later = Instant::now() + Duration::from_secs(61);
        assert_eq!(recent.get_at("ann", later), None);
        recent.forget("ann");
        assert_eq!(recent.get("ann"), None);
    }
}
