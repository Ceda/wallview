use std::time::{Duration, Instant};

pub const WINDOW: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Inactive,
    Dark,
    Unseen,
    Awaiting,
    Confirmed(Instant),
}

impl Verdict {
    pub fn streams(self) -> bool {
        matches!(self, Verdict::Awaiting | Verdict::Confirmed(_))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Observation {
    pub active: bool,
    pub lit: bool,
    pub confirmed: Option<Instant>,
    pub connected: Option<Instant>,
    pub left: u64,
}

#[derive(Debug)]
struct Epoch {
    lit_since: Instant,
    connected: Option<Instant>,
    left: u64,
    accepted: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct Badge {
    epoch: Option<Epoch>,
}

impl Badge {
    pub fn step(&mut self, now: Instant, observation: Observation) -> Verdict {
        if !observation.active {
            self.epoch = None;
            return Verdict::Inactive;
        }
        if !observation.lit {
            self.epoch = None;
            return Verdict::Dark;
        }
        let epoch = self.epoch.get_or_insert(Epoch { lit_since: now, connected: observation.connected, left: observation.left, accepted: None });
        if epoch.connected != observation.connected {
            epoch.connected = observation.connected;
            epoch.accepted = None;
            if observation.connected.is_some() {
                epoch.left = observation.left;
            }
        }
        let deadline = epoch.lit_since.max(observation.connected.unwrap_or(epoch.lit_since)) + WINDOW;
        if epoch.accepted.is_none() {
            epoch.accepted = observation.confirmed.filter(|at| *at >= epoch.lit_since && *at <= deadline);
        }
        if let Some(at) = epoch.accepted {
            Verdict::Confirmed(at)
        } else if observation.connected.is_none() && observation.left > epoch.left {
            Verdict::Unseen
        } else if now < deadline {
            Verdict::Awaiting
        } else {
            Verdict::Unseen
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    fn watching(confirmed: Option<Instant>, connected: Option<Instant>, left: u64) -> Observation {
        Observation { active: true, lit: true, confirmed, connected, left }
    }

    #[test]
    fn nothing_streams_until_the_badge_is_confirmed_and_then_it_does() {
        let start = Instant::now();
        let mut badge = Badge::default();
        let connected = Some(at(start, 0));
        assert_eq!(badge.step(start, watching(None, connected, 0)), Verdict::Awaiting);
        assert_eq!(badge.step(at(start, 1999), watching(None, connected, 0)), Verdict::Awaiting);
        assert_eq!(badge.step(at(start, 100), watching(Some(at(start, 90)), connected, 0)), Verdict::Confirmed(at(start, 90)));
        assert_eq!(badge.step(at(start, 5000), watching(Some(at(start, 90)), connected, 0)), Verdict::Confirmed(at(start, 90)));
    }

    #[test]
    fn no_confirmation_within_two_seconds_means_no_stream_until_the_next_connection() {
        let start = Instant::now();
        let mut badge = Badge::default();
        let connected = Some(at(start, 0));
        badge.step(start, watching(None, connected, 0));
        assert_eq!(badge.step(at(start, 2000), watching(None, connected, 0)), Verdict::Unseen);
        assert_eq!(badge.step(at(start, 2500), watching(Some(at(start, 2400)), connected, 0)), Verdict::Unseen);
        assert_eq!(badge.step(at(start, 9000), watching(None, None, 1)), Verdict::Unseen);
        let next = Some(at(start, 9100));
        assert_eq!(badge.step(at(start, 9100), watching(None, next, 1)), Verdict::Awaiting);
        assert_eq!(badge.step(at(start, 9200), watching(Some(at(start, 9150)), next, 1)), Verdict::Confirmed(at(start, 9150)));
        assert_eq!(badge.step(at(start, 11200), watching(None, next, 1)), Verdict::Confirmed(at(start, 9150)));
    }

    #[test]
    fn a_ui_that_connects_late_gets_its_own_two_seconds() {
        let start = Instant::now();
        let mut badge = Badge::default();
        assert_eq!(badge.step(start, watching(None, None, 0)), Verdict::Awaiting);
        assert_eq!(badge.step(at(start, 2000), watching(None, None, 0)), Verdict::Unseen);
        let connected = Some(at(start, 7000));
        assert_eq!(badge.step(at(start, 7000), watching(None, connected, 0)), Verdict::Awaiting);
        assert_eq!(badge.step(at(start, 8900), watching(Some(at(start, 8900)), connected, 0)), Verdict::Confirmed(at(start, 8900)));
    }

    #[test]
    fn the_close_of_the_connection_stops_the_stream_and_ends_the_wait() {
        let start = Instant::now();
        let mut badge = Badge::default();
        let connected = Some(at(start, 0));
        badge.step(start, watching(None, connected, 0));
        assert!(badge.step(at(start, 100), watching(Some(at(start, 50)), connected, 0)).streams());
        assert_eq!(badge.step(at(start, 200), watching(None, None, 1)), Verdict::Unseen);
        assert_eq!(badge.step(at(start, 300), watching(None, None, 1)), Verdict::Unseen);
    }

    #[test]
    fn a_dark_display_stops_the_stream_and_the_display_coming_on_needs_a_new_confirmation() {
        let start = Instant::now();
        let mut badge = Badge::default();
        let connected = Some(at(start, 0));
        badge.step(start, watching(None, connected, 0));
        let before = Some(at(start, 50));
        assert!(badge.step(at(start, 100), watching(before, connected, 0)).streams());
        let dark = Observation { lit: false, ..watching(before, connected, 0) };
        assert_eq!(badge.step(at(start, 5000), dark), Verdict::Dark);
        assert_eq!(badge.step(at(start, 8000), watching(before, connected, 0)), Verdict::Awaiting);
        assert_eq!(badge.step(at(start, 9000), watching(before, connected, 0)), Verdict::Awaiting);
        assert_eq!(badge.step(at(start, 10001), watching(before, connected, 0)), Verdict::Unseen);
        assert_eq!(badge.step(at(start, 10100), dark), Verdict::Dark);
        assert_eq!(badge.step(at(start, 11000), watching(before, connected, 0)), Verdict::Awaiting);
        let fresh = Some(at(start, 11100));
        assert_eq!(badge.step(at(start, 11200), watching(fresh, connected, 0)), Verdict::Confirmed(at(start, 11100)));
    }

    #[test]
    fn a_confirmation_from_before_the_mode_started_does_not_count() {
        let start = Instant::now();
        let mut badge = Badge::default();
        let connected = Some(at(start, 0));
        let old = Some(at(start, 10));
        assert_eq!(badge.step(at(start, 100), Observation { active: false, ..watching(old, connected, 0) }), Verdict::Inactive);
        assert_eq!(badge.step(at(start, 5000), watching(old, connected, 0)), Verdict::Awaiting);
        assert_eq!(badge.step(at(start, 7100), watching(old, connected, 0)), Verdict::Unseen);
    }

    #[test]
    fn another_connection_forgets_the_confirmation() {
        let start = Instant::now();
        let mut badge = Badge::default();
        let first = Some(at(start, 0));
        badge.step(start, watching(None, first, 0));
        assert!(badge.step(at(start, 100), watching(Some(at(start, 50)), first, 0)).streams());
        let second = Some(at(start, 400));
        assert_eq!(badge.step(at(start, 400), watching(None, second, 0)), Verdict::Awaiting);
    }
}
