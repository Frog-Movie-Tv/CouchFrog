//! How many calls Hardcover still takes. A free key may send ten at once and
//! one a second after that, 5,000 a day, and every answer says what is left.
//! Past that it answers "slow down" and a search stood still for a second or
//! more. So what nobody waits on (a manga's volumes, older books) leaves
//! room for a search, and stops for the day before the searches do.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::header::HeaderMap;

/// Calls that stay free for a search: one, its series, and the next two.
const FOR_SEARCHES: f64 = 6.0;

/// Calls of the day that stay free for searches and for opening a book.
const DAY_FOR_SEARCHES: i64 = 1000;

/// What Hardcover said last. Nothing until it has said anything, and then
/// nothing waits.
#[derive(Clone, Copy)]
struct Room {
    left: f64,
    most: f64,
    today: Option<i64>,
    at: Instant,
}

static ROOM: Mutex<Option<Room>> = Mutex::new(None);

fn header(headers: &HeaderMap, name: &str) -> Option<i64> {
    headers.get(name)?.to_str().ok()?.trim().parse().ok()
}

impl Room {
    /// Calls left at `now`: one comes back every second.
    fn now(&self, now: Instant) -> f64 {
        (self.left + now.duration_since(self.at).as_secs_f64()).min(self.most)
    }

    /// How long work nobody waits on holds back. `None` when the rest of the
    /// day is for searches.
    fn wait(&self, now: Instant) -> Option<Duration> {
        if self.today.is_some_and(|left| left < DAY_FOR_SEARCHES) {
            return None;
        }
        let needs = FOR_SEARCHES.min(self.most) - self.now(now);
        Some(Duration::from_secs_f64(needs.max(0.0)))
    }

    fn spend(&mut self, now: Instant) {
        self.left = self.now(now) - 1.0;
        self.at = now;
    }
}

/// Every answer's headers, refusals included.
pub fn heard(headers: &HeaderMap) {
    let Some(left) = header(headers, "x-ratelimit-remaining") else {
        return;
    };
    *ROOM.lock().unwrap_or_else(|e| e.into_inner()) = Some(Room {
        left: left as f64,
        most: header(headers, "x-ratelimit-limit").unwrap_or(10).max(1) as f64,
        today: header(headers, "x-ratelimit-daily-remaining"),
        at: Instant::now(),
    });
}

/// Before every call. `hurried` is one somebody waits on: it goes at once.
/// `false` when today's last calls are kept for searches.
pub async fn turn(hurried: bool) -> bool {
    loop {
        let wait = {
            let mut room = ROOM.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = room.as_mut() else {
                return true;
            };
            let now = Instant::now();
            let wait = if hurried {
                Some(Duration::ZERO)
            } else {
                room.wait(now)
            };
            match wait {
                None => return false,
                Some(wait) if wait.is_zero() => {
                    room.spend(now);
                    return true;
                }
                Some(wait) => wait,
            }
        };
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_nobody_waits_on_leaves_room_for_a_search() {
        let at = Instant::now();
        let mut room = Room {
            left: 7.0,
            most: 10.0,
            today: Some(4000),
            at,
        };
        assert_eq!(room.wait(at), Some(Duration::ZERO));
        room.spend(at);
        room.spend(at);
        assert_eq!(room.wait(at), Some(Duration::from_secs(1)));
        // A call comes back every second, never past what a burst may be.
        assert_eq!(room.wait(at + Duration::from_secs(1)), Some(Duration::ZERO));
        assert_eq!(room.now(at + Duration::from_secs(60)), 10.0);
        // The day's last thousand are for searches.
        room.today = Some(999);
        assert_eq!(room.wait(at + Duration::from_secs(60)), None);
    }
}
