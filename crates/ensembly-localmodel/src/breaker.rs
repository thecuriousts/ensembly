use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(60);
const OPEN_FOR: Duration = Duration::from_secs(30);
const LIMIT: usize = 3;

/// Three failures within 60 s open the breaker for 30 s; then one probe is let through.
/// A successful probe closes it and a failed probe reopens it for another 30 s.
/// Time is passed in, so the breaker never sleeps.
#[derive(Debug, Default)]
pub(crate) struct Breaker {
    failures: Vec<Instant>,
    open_until: Option<Instant>,
    probing: bool,
}

impl Breaker {
    /// May a call go through at `now`?
    pub(crate) fn allow(&mut self, now: Instant) -> bool {
        match self.open_until {
            None => true,
            Some(until) if now < until => false,
            Some(_) if self.probing => false,
            Some(_) => {
                self.probing = true;
                true
            }
        }
    }

    pub(crate) fn succeeded(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn failed(&mut self, now: Instant) {
        if self.probing {
            self.probing = false;
            self.open_until = Some(now + OPEN_FOR);
            return;
        }
        self.failures
            .retain(|t| now.saturating_duration_since(*t) < WINDOW);
        self.failures.push(now);
        if self.failures.len() >= LIMIT {
            self.failures.clear();
            self.open_until = Some(now + OPEN_FOR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }

    #[test]
    fn only_one_probe_is_let_through_while_it_is_pending() {
        let t0 = Instant::now();
        let mut b = Breaker::default();
        for _ in 0..3 {
            b.failed(t0);
        }
        assert!(!b.allow(at(t0, 29)), "open for 30 s");
        assert!(b.allow(at(t0, 31)), "first caller after 30 s is the probe");
        assert!(!b.allow(at(t0, 31)), "a second caller waits for the probe");
        b.succeeded();
        assert!(b.allow(at(t0, 31)), "a good probe closes it");
    }

    #[test]
    fn failures_outside_the_sixty_second_window_are_forgotten() {
        let t0 = Instant::now();
        let mut b = Breaker::default();
        b.failed(t0);
        b.failed(at(t0, 30));
        b.failed(at(t0, 61));
        assert!(b.allow(at(t0, 61)), "only two failures fall inside 60 s");
        b.failed(at(t0, 62));
        assert!(!b.allow(at(t0, 62)), "three inside 60 s open it");
    }

    #[test]
    fn a_failed_probe_reopens_for_thirty_seconds() {
        let t0 = Instant::now();
        let mut b = Breaker::default();
        for _ in 0..3 {
            b.failed(t0);
        }
        assert!(b.allow(at(t0, 31)));
        b.failed(at(t0, 31));
        assert!(!b.allow(at(t0, 60)));
        assert!(b.allow(at(t0, 62)));
    }
}
