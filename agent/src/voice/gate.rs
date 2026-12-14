use std::time::{Duration, Instant};

pub const FALLBACK: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Waiting,
    Confirmed,
    Sign,
    Dropped,
}

pub fn decide(follow_up: bool, confirmed: bool, waited: Duration, ui_left: bool) -> Decision {
    if confirmed {
        Decision::Confirmed
    } else if !ui_left && waited < FALLBACK {
        Decision::Waiting
    } else if follow_up {
        Decision::Dropped
    } else {
        Decision::Sign
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Treatment {
    pub send: bool,
    pub zeroed: bool,
    pub analysed: bool,
    pub reported: bool,
}

pub fn treat(pass: bool, button_only: bool, silenced: bool, held: bool) -> Treatment {
    Treatment { send: pass || !button_only, zeroed: !pass || silenced, analysed: pass && !silenced && !held, reported: pass }
}

#[derive(Clone, Copy, Debug)]
pub struct Observation {
    pub run: u64,
    pub follow_up: bool,
    pub confirmed: bool,
    pub left: u64,
    pub display_awake: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub pass: bool,
    pub sign: bool,
    pub sign_started: bool,
    pub sign_stopped: bool,
    pub drop_follow_up: bool,
}

#[derive(Debug)]
struct Current {
    run: u64,
    since: Instant,
    left: u64,
    dropped: bool,
    confirmed: bool,
}

#[derive(Debug, Default)]
pub struct Gate {
    current: Option<Current>,
    signing: bool,
}

impl Gate {
    pub fn confirmed(&self) -> bool {
        self.current.as_ref().is_some_and(|current| current.confirmed)
    }

    pub fn signing(&self) -> bool {
        self.signing
    }

    pub fn step(&mut self, now: Instant, observation: Option<Observation>) -> Step {
        let applied = self.signing;
        let Some(observation) = observation else {
            self.current = None;
            self.signing = false;
            return Step { sign_stopped: applied, ..Step::default() };
        };
        if self.current.as_ref().is_none_or(|current| current.run != observation.run) {
            self.current = Some(Current { run: observation.run, since: now, left: observation.left, dropped: false, confirmed: false });
            self.signing = false;
        }
        let signed_this_run = self.signing;
        let Some(current) = self.current.as_mut() else {
            return Step::default();
        };
        let decision = decide(observation.follow_up, observation.confirmed, now.saturating_duration_since(current.since), observation.left > current.left);
        current.confirmed = decision == Decision::Confirmed;
        let sign = decision == Decision::Sign && (signed_this_run || observation.display_awake);
        let drop_follow_up = decision == Decision::Dropped && !std::mem::replace(&mut current.dropped, true);
        self.signing = sign;
        Step {
            pass: decision == Decision::Confirmed || (decision == Decision::Sign && signed_this_run),
            sign,
            sign_started: sign && !applied,
            sign_stopped: !sign && applied,
            drop_follow_up,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watching(run: u64, follow_up: bool, confirmed: bool) -> Option<Observation> {
        Some(Observation { run, follow_up, confirmed, left: 0, display_awake: true })
    }

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn nothing_passes_until_the_run_is_confirmed() {
        let start = Instant::now();
        let mut gate = Gate::default();
        for millis in [0, 32, 200, 499] {
            assert_eq!(gate.step(after(start, millis), watching(5, false, false)), Step::default(), "{millis} ms");
        }
        assert!(!gate.confirmed());
        let step = gate.step(after(start, 120), watching(5, false, true));
        assert_eq!(step, Step { pass: true, ..Step::default() });
        assert!(gate.confirmed());
    }

    #[test]
    fn a_confirmation_for_an_earlier_run_never_counts() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.step(start, watching(5, false, true));
        let step = gate.step(after(start, 40), watching(6, false, false));
        assert!(!step.pass);
        assert!(!gate.confirmed());
        assert!(gate.step(after(start, 80), watching(6, false, true)).pass);
    }

    #[test]
    fn a_run_a_person_started_gets_the_sign_after_500_ms_and_audio_only_after_the_sign() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.step(start, watching(5, false, false));
        let first = gate.step(after(start, 500), watching(5, false, false));
        assert_eq!(first, Step { sign: true, sign_started: true, ..Step::default() });
        let second = gate.step(after(start, 532), watching(5, false, false));
        assert_eq!(second, Step { pass: true, sign: true, ..Step::default() });
        assert!(gate.signing());
    }

    #[test]
    fn the_sign_waits_for_a_display_that_is_lit() {
        let start = Instant::now();
        let mut gate = Gate::default();
        let dark = Some(Observation { display_awake: false, ..watching(5, false, false).unwrap() });
        gate.step(start, dark);
        assert_eq!(gate.step(after(start, 600), dark), Step::default());
        assert!(gate.step(after(start, 650), watching(5, false, false)).sign_started);
        let dark_again = gate.step(after(start, 700), dark);
        assert_eq!(dark_again, Step { pass: true, sign: true, ..Step::default() });
    }

    #[test]
    fn a_follow_up_without_its_confirmation_is_dropped_once_and_never_signs() {
        let start = Instant::now();
        let mut gate = Gate::default();
        assert_eq!(gate.step(start, watching(9, true, false)), Step::default());
        let dropped = gate.step(after(start, 500), watching(9, true, false));
        assert_eq!(dropped, Step { drop_follow_up: true, ..Step::default() });
        assert_eq!(gate.step(after(start, 532), watching(9, true, false)), Step::default());
        assert!(!gate.signing());
    }

    #[test]
    fn a_follow_up_with_its_confirmation_passes() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.step(start, watching(9, true, false));
        assert_eq!(gate.step(after(start, 300), watching(9, true, true)), Step { pass: true, ..Step::default() });
    }

    #[test]
    fn the_close_of_the_ui_connection_starts_the_sign_at_once_even_after_a_confirmation() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.step(start, watching(5, false, true));
        let closed = Some(Observation { left: 1, ..watching(5, false, false).unwrap() });
        let first = gate.step(after(start, 100), closed);
        assert_eq!(first, Step { sign: true, sign_started: true, ..Step::default() });
        assert!(gate.step(after(start, 132), closed).pass);
    }

    #[test]
    fn a_connection_that_closed_before_the_run_does_not_count_for_it() {
        let start = Instant::now();
        let mut gate = Gate::default();
        let earlier = Some(Observation { left: 3, ..watching(5, false, false).unwrap() });
        assert_eq!(gate.step(start, earlier), Step::default());
        assert_eq!(gate.step(after(start, 100), earlier), Step::default());
    }

    #[test]
    fn the_close_of_the_connection_ends_a_confirmed_follow_up() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.step(start, watching(9, true, true));
        let closed = Some(Observation { left: 1, ..watching(9, true, false).unwrap() });
        assert_eq!(gate.step(after(start, 100), closed), Step { drop_follow_up: true, ..Step::default() });
    }

    #[test]
    fn a_late_confirmation_ends_the_sign_and_the_end_of_the_speech_stage_ends_it_too() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.step(start, watching(5, false, false));
        gate.step(after(start, 500), watching(5, false, false));
        let late = gate.step(after(start, 800), watching(5, false, true));
        assert_eq!(late, Step { pass: true, sign_stopped: true, ..Step::default() });
        gate.step(after(start, 900), watching(6, false, false));
        gate.step(after(start, 1400), watching(6, false, false));
        assert!(gate.signing());
        let over = gate.step(after(start, 1500), None);
        assert_eq!(over, Step { sign_stopped: true, ..Step::default() });
        assert!(!gate.signing() && !gate.confirmed());
    }

    #[test]
    fn a_new_run_starts_its_own_wait() {
        let start = Instant::now();
        let mut gate = Gate::default();
        gate.step(start, watching(5, false, false));
        gate.step(after(start, 500), watching(5, false, false));
        let next = gate.step(after(start, 520), watching(6, false, false));
        assert_eq!(next, Step { sign_stopped: true, ..Step::default() });
        assert_eq!(gate.step(after(start, 1000), watching(6, false, false)), Step::default());
        assert!(gate.step(after(start, 1020), watching(6, false, false)).sign_started);
    }

    #[test]
    fn a_block_before_the_confirmation_is_dropped_in_button_only_and_zeroed_in_the_wake_word_modes() {
        let dropped = treat(false, true, false, false);
        assert_eq!(dropped, Treatment { send: false, zeroed: true, analysed: false, reported: false });
        let zeroed = treat(false, false, false, false);
        assert_eq!(zeroed, Treatment { send: true, zeroed: true, analysed: false, reported: false });
        for button_only in [true, false] {
            for silenced in [true, false] {
                for held in [true, false] {
                    let treatment = treat(false, button_only, silenced, held);
                    assert!(!treatment.analysed && !treatment.reported && treatment.zeroed);
                }
            }
        }
    }

    #[test]
    fn a_block_after_the_confirmation_is_kept_unless_a_cue_or_the_hold_off_silences_it() {
        assert_eq!(treat(true, true, false, false), Treatment { send: true, zeroed: false, analysed: true, reported: true });
        assert_eq!(treat(true, false, false, false), Treatment { send: true, zeroed: false, analysed: true, reported: true });
        assert_eq!(treat(true, false, true, false), Treatment { send: true, zeroed: true, analysed: false, reported: true });
        assert_eq!(treat(true, false, false, true), Treatment { send: true, zeroed: false, analysed: false, reported: true });
    }

    #[test]
    fn decide_waits_500_ms_unless_the_connection_closed() {
        assert_eq!(decide(false, false, Duration::from_millis(499), false), Decision::Waiting);
        assert_eq!(decide(false, false, FALLBACK, false), Decision::Sign);
        assert_eq!(decide(true, false, FALLBACK, false), Decision::Dropped);
        assert_eq!(decide(false, false, Duration::ZERO, true), Decision::Sign);
        assert_eq!(decide(true, true, FALLBACK * 4, true), Decision::Confirmed);
    }
}
