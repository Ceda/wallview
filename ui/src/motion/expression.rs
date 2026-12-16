#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Emotion {
    Pleased,
    Curious,
    Amazed,
    Sorry,
    Hushed,
    Excited,
    Laughing,
    Sighing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Strength {
    Light,
    Strong,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cue {
    pub emotion: Emotion,
    pub strength: Strength,
}

impl Cue {
    pub fn light(emotion: Emotion) -> Self {
        Self { emotion, strength: Strength::Light }
    }

    pub fn protect(self) -> u64 {
        match self.emotion {
            Emotion::Pleased => 920,
            Emotion::Curious => 1300,
            Emotion::Amazed => 1000,
            Emotion::Sorry => 1410,
            Emotion::Hushed => 1650,
            Emotion::Excited => 860,
            Emotion::Laughing => 1080,
            Emotion::Sighing => 1270,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Evidence<'a> {
    #[default]
    Unverified,
    Failed,
    Action {
        domain: &'a str,
        successes: u32,
        failures: u32,
        complete: bool,
        harmless: bool,
        covers_reply: bool,
    },
    CertifiedCelebration,
    CertifiedDelivery,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Direction<'a> {
    pub evidence: Evidence<'a>,
    pub author: Option<Cue>,
}

impl Direction<'_> {
    pub fn failed(self) -> bool {
        matches!(self.evidence, Evidence::Failed | Evidence::Action { failures: 1.., .. })
    }

    pub fn resolve(self, requested: bool) -> Option<Cue> {
        use Emotion::*;
        use Evidence::*;
        if self.failed() {
            return Some(self.author.filter(|cue| cue.emotion == Sorry).unwrap_or(Cue::light(Sorry)));
        }
        let routine = matches!(
            self.evidence,
            Action {
                domain: "light" | "media_player" | "cover" | "scene",
                successes: 1..,
                failures: 0,
                complete: true,
                harmless: true,
                covers_reply: true,
            }
        );
        let celebration = matches!(self.evidence, CertifiedCelebration);
        let full = matches!(self.evidence, CertifiedCelebration | CertifiedDelivery);
        match self.author.map(|cue| cue.emotion) {
            Some(Pleased) if !routine && !celebration => None,
            Some(Amazed) if !celebration => None,
            Some(Curious) => requested.then_some(Cue::light(Curious)),
            Some(emotion) if !full => Some(Cue::light(emotion)),
            Some(_) => self.author,
            None if requested => Some(Cue::light(Curious)),
            None if routine => Some(Cue::light(Pleased)),
            None => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Timed {
    at: u64,
    cue: Option<Cue>,
}

#[derive(Debug, Default)]
pub(super) struct Delivery {
    pending: Option<Timed>,
    previous: Option<u64>,
    pub started: bool,
    pub failed: bool,
    pub requested: bool,
    pub answer: Option<Emotion>,
}

impl Delivery {
    pub fn schedule(&mut self, now: u64, at: u64, direction: Direction<'_>) {
        if self.failed {
            return;
        }
        if direction.failed() {
            self.stop();
            self.failed = true;
            self.previous = None;
        }
        if self.previous.is_some_and(|last| at <= last) || now.saturating_sub(at) > 100 {
            return;
        }
        let cue = direction.resolve(self.requested);
        self.pending = Some(Timed { at, cue });
        self.previous = Some(at);
    }

    pub fn present(&mut self, now: u64, audible: bool) -> Option<Cue> {
        if self.pending.is_some_and(|next| now.saturating_sub(next.at) > 100) {
            self.pending = None;
        }
        if !audible {
            return None;
        }
        let first = !std::mem::replace(&mut self.started, true);
        if self.pending.is_some_and(|next| next.at <= now) {
            return self.pending.take()?.cue.filter(|cue| cue.emotion != Emotion::Curious || self.requested);
        }
        if first && !self.failed && self.previous.is_none() {
            if self.requested {
                return Some(Cue::light(Emotion::Curious));
            }
            return self.answer.map(Cue::light);
        }
        None
    }

    pub fn stop(&mut self) {
        self.pending = None;
        self.requested = false;
        self.answer = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Emotion::*;
    use Evidence::*;
    use Strength::*;

    fn strong(emotion: Emotion) -> Cue {
        Cue { emotion, strength: Strong }
    }

    #[test]
    fn the_live_direction_waits_for_sound_and_never_replays() {
        for emotion in [Excited, Hushed, Laughing, Sighing, Curious] {
            let mut delivery = Delivery { answer: Some(emotion), ..Delivery::default() };
            assert_eq!(delivery.present(300, false), None);
            assert_eq!(delivery.present(1000, true), Some(Cue::light(emotion)));
            assert_eq!(delivery.present(1100, true), None);
            delivery.stop();
            assert_eq!(delivery.answer, None);
            delivery.answer = Some(emotion);
            assert_eq!(delivery.present(1300, true), None);
        }
    }

    #[test]
    fn only_a_complete_harmless_action_can_smile_automatically_and_only_lightly() {
        for domain in ["light", "media_player", "cover", "scene", "lock", "alarm_control_panel", "unknown", ""] {
            for bits in 0..32 {
                let evidence = Action {
                    domain,
                    successes: bits & 1,
                    failures: (bits >> 1) & 1,
                    complete: bits & 4 != 0,
                    harmless: bits & 8 != 0,
                    covers_reply: bits & 16 != 0,
                };
                let allowed = bits == 29 && matches!(domain, "light" | "media_player" | "cover" | "scene");
                for author in [None, Some(strong(Pleased)), Some(strong(Amazed)), Some(strong(Hushed))] {
                    let result = Direction { author, evidence }.resolve(false);
                    assert!(result.is_none_or(|cue| cue.strength == Light && cue.emotion != Amazed));
                    assert_eq!(result == Some(Cue::light(Pleased)), allowed && (author.is_none() || author == Some(strong(Pleased))));
                }
            }
        }
    }

    #[test]
    fn a_failure_wins_even_over_a_reply_request_and_an_explicit_positive_cue() {
        for emotion in [Pleased, Curious, Amazed, Sorry, Hushed] {
            for evidence in
                [Failed, Action { domain: "light", successes: 2, failures: 1, complete: true, harmless: true, covers_reply: true }]
            {
                let result = Direction { evidence, author: Some(strong(emotion)) }.resolve(true);
                assert_eq!(result, Some(if emotion == Sorry { strong(Sorry) } else { Cue::light(Sorry) }));
            }
        }
    }

    #[test]
    fn neither_an_author_nor_a_delivery_style_can_certify_its_own_good_news() {
        for emotion in [Pleased, Amazed] {
            let author = Some(strong(emotion));
            for evidence in [Unverified, CertifiedDelivery] {
                assert_eq!(Direction { evidence, author }.resolve(false), None);
            }
            assert_eq!(Direction { evidence: CertifiedCelebration, author }.resolve(false), author);
            assert_eq!(Direction { evidence: CertifiedCelebration, author: None }.resolve(false), None);
        }
        let question = Direction { author: Some(strong(Curious)), evidence: CertifiedCelebration };
        assert_eq!(question.resolve(false), None);
        assert_eq!(question.resolve(true), Some(Cue::light(Curious)));
        assert_eq!(Direction::default().resolve(false), None);
    }

    #[test]
    fn even_a_late_failure_vetoes_pending_and_later_excitement_for_the_run() {
        for at in [0, 1000] {
            let mut d = Delivery { requested: true, ..Delivery::default() };
            let cheer = Direction { author: Some(strong(Pleased)), evidence: CertifiedCelebration };
            d.schedule(200, 1000, cheer);
            d.schedule(400, at, Direction { evidence: Failed, author: Some(strong(Curious)) });
            d.requested = true;
            d.schedule(800, 1200, cheer);
            assert_eq!(d.present(1000, true), (at == 1000).then_some(Cue::light(Sorry)));
            assert_eq!(d.present(1200, true), None);
        }
    }

    #[test]
    fn a_cue_needs_sound_at_its_own_time_and_cannot_repeat_or_arrive_late() {
        let mut d = Delivery::default();
        let cue = Direction { author: Some(strong(Amazed)), evidence: CertifiedCelebration };
        d.schedule(0, 500, cue);
        assert_eq!(d.present(499, true), None);
        assert_eq!(d.present(500, false), None);
        assert_eq!(d.present(532, true), cue.author);
        d.schedule(532, 500, cue);
        assert_eq!(d.present(540, true), None);
        d.schedule(600, 800, cue);
        assert_eq!(d.present(901, true), None);
        d.schedule(1100, 950, cue);
        assert_eq!(d.present(1100, true), None);
        d.schedule(1200, 1250, cue);
        d.stop();
        assert_eq!(d.present(1250, true), None);
    }
}
