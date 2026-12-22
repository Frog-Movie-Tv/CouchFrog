//! One question to a provider at a time, for each thing asked. A page asks
//! for a search in several requests at the same moment, and again while the
//! answer is on its way: whoever comes second waits here and reads what the
//! first kept, where it used to ask the provider all over again. Another
//! question never waits on this one.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use tokio::sync::OwnedMutexGuard;

type Waiting = LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>;

pub struct Turns(Waiting);

/// A turn being taken: the next in line goes when it is dropped.
pub struct Turn<'a> {
    turns: &'a Turns,
    key: String,
    held: Option<OwnedMutexGuard<()>>,
}

impl Turns {
    pub const fn new() -> Self {
        Turns(LazyLock::new(Default::default))
    }

    /// Wait for `key`'s turn. Look at what is kept again once it comes.
    pub async fn take(&self, key: &str) -> Turn<'_> {
        let line = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(key.to_string())
            .or_default()
            .clone();
        Turn {
            turns: self,
            key: key.to_string(),
            held: Some(line.lock_owned().await),
        }
    }
}

impl Default for Turns {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut lines = self.turns.0.lock().unwrap_or_else(|e| e.into_inner());
        self.held = None;
        // Only the map holds it: nobody is waiting.
        if lines
            .get(&self.key)
            .is_some_and(|line| Arc::strong_count(line) == 1)
        {
            lines.remove(&self.key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[tokio::test]
    async fn the_same_question_waits_and_another_does_not() {
        static TURNS: Turns = Turns::new();
        let asked = Arc::new(AtomicUsize::new(0));
        let first = TURNS.take("dune").await;
        let second = tokio::spawn({
            let asked = asked.clone();
            async move {
                let _turn = TURNS.take("dune").await;
                asked.fetch_add(1, Ordering::SeqCst);
            }
        });
        drop(TURNS.take("emma").await);
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        drop(first);
        second.await.unwrap();
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        // Nothing is left behind once nobody waits.
        assert!(TURNS.0.lock().unwrap().is_empty());
    }
}
