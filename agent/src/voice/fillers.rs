use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const DUE_AFTER_STT_END: Duration = Duration::from_millis(400);
const APOSTROPHE: char = '\'';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pool {
    Any,
    Question,
}

impl Pool {
    pub fn parse(label: &str) -> Option<Pool> {
        match label {
            "any" => Some(Pool::Any),
            "question" => Some(Pool::Question),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Pool::Any => "any",
            Pool::Question => "question",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    pub first: Vec<String>,
    pub second: Vec<String>,
    pub whole: Vec<String>,
}

impl Rule {
    pub fn from_json(value: &Value) -> Option<Rule> {
        let object = value.as_object()?;
        let list = |name: &str| match object.get(name) {
            None => Some(Vec::new()),
            Some(words) => words.as_array()?.iter().map(|word| word.as_str().map(str::to_string)).collect(),
        };
        Some(Rule { first: list("first")?, second: list("second")?, whole: list("whole")? })
    }

    pub fn json(&self) -> Value {
        json!({"first": self.first, "second": self.second, "whole": self.whole})
    }
}

pub struct Filler {
    pub text: String,
    pub pool: Pool,
    pub samples: Arc<[i16]>,
}

pub struct FillerSet {
    pub key: String,
    pub files: Vec<Filler>,
    pub rule: Rule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    Off,
    NoSet,
    Blocked,
    NotDue,
}

impl Skip {
    pub fn label(self) -> &'static str {
        match self {
            Skip::Off => "off",
            Skip::NoSet => "no_set",
            Skip::Blocked => "blocked",
            Skip::NotDue => "not_due",
        }
    }
}

pub fn filler_due(stt_end: Instant) -> Instant {
    stt_end + DUE_AFTER_STT_END
}

pub fn word(raw: &str) -> String {
    raw.replace('’', "'").trim_matches(|character: char| !character.is_alphabetic() || character == APOSTROPHE).to_lowercase()
}

pub fn is_question(rule: &Rule, text: &str) -> bool {
    let mut words = text.split_whitespace().map(word).filter(|word| !word.is_empty());
    let Some(first) = words.next() else {
        return false;
    };
    let listed = |list: &[String], word: &str| list.iter().any(|known| known == word);
    listed(&rule.whole, &first) || (listed(&rule.first, &first) && words.next().is_some_and(|second| listed(&rule.second, &second)))
}

#[derive(Default)]
pub struct FillerRun {
    stt_end: Option<Instant>,
    question_text: String,
    blocked: bool,
    settled: bool,
    pub played: bool,
    skipped: Option<Skip>,
}

impl FillerRun {
    pub fn stt_ended(&mut self, now: Instant, text: String) {
        if self.stt_end.is_none() {
            self.stt_end = Some(now);
            self.question_text = text;
        }
    }

    pub fn block(&mut self) {
        self.blocked = true;
    }

    pub fn skip(&mut self, reason: Skip) {
        self.skipped = Some(reason);
    }

    pub fn skip_reason(&self) -> Skip {
        self.skipped.unwrap_or(if self.blocked || self.played { Skip::Blocked } else { Skip::NotDue })
    }

    pub fn take_due(&mut self, now: Instant) -> Option<&str> {
        let due = self.stt_end.map(filler_due)?;
        if self.settled || self.blocked || now < due {
            return None;
        }
        self.settled = true;
        Some(&self.question_text)
    }
}

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound.max(1) as u64) as usize
    }

    fn shuffle(&mut self, items: &mut [usize]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.below(last + 1));
        }
    }
}

#[derive(Default)]
pub struct Bags {
    command: Vec<usize>,
    question: Vec<usize>,
    last: Option<usize>,
}

impl Bags {
    pub fn draw(&mut self, set: &FillerSet, question: bool, random: &mut Random) -> Option<usize> {
        let bag = if question { &mut self.question } else { &mut self.command };
        let last = self.last;
        let fresh = |bag: &[usize]| bag.iter().position(|item| Some(*item) != last);
        let position = fresh(bag).or_else(|| {
            *bag = set.files.iter().enumerate().filter(|(_, file)| question || file.pool == Pool::Any).map(|(index, _)| index).collect();
            random.shuffle(bag);
            fresh(bag)
        })?;
        let drawn = bag.remove(position);
        self.last = Some(drawn);
        Some(drawn)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn words(list: &str) -> Vec<String> {
        list.split_whitespace().map(str::to_string).collect()
    }

    pub fn czech() -> Rule {
        Rule {
            first: words("kdo kdy kolik jaký jaká jaké jakého jakou jakém jakým jací jakých jakými"),
            second: words("je jsou bude budou byl byla bylo byli byly"),
            whole: Vec::new(),
        }
    }

    pub fn english() -> Rule {
        Rule { first: words("who what when where which how"), second: words("is are was were will"), whole: words("what's who's when's where's how's") }
    }

    fn set(any: usize, question: usize) -> FillerSet {
        let file = |index: usize| Filler { text: format!("{index}"), pool: if index < any { Pool::Any } else { Pool::Question }, samples: Arc::from([0i16; 4]) };
        FillerSet { key: "0123456789abcdef".into(), files: (0..any + question).map(file).collect(), rule: english() }
    }

    #[test]
    fn czech_questions_start_with_a_question_word_and_a_verb() {
        let rule = czech();
        for text in ["Kolik je hodin", "Jaká je venku teplota?", "Kdo je doma", "Kdy bude večeře", "Jaké bylo včera počasí", "„Kolik“ je hodin"] {
            assert!(is_question(&rule, text), "{text}");
        }
        for text in ["Rozsviť světla", "Co kdybys rozsvítil", "Jak se máš", "Kde je telefon", "Proč nesvítí světlo", "Který den je dnes", "Kdy odejdu, zhasni", "Kolik stupňů nastavíš", ""] {
            assert!(!is_question(&rule, text), "{text}");
        }
    }

    #[test]
    fn english_questions_do_not_include_commands_that_start_with_a_question_word() {
        let rule = english();
        for text in ["What is the temperature outside", "What's the weather tomorrow?", "Who is home", "When is sunset", "Where’s my phone"] {
            assert!(is_question(&rule, text), "{text}");
        }
        for text in [
            "What if you turn on the lights",
            "How about some music",
            "When I leave turn off the lights",
            "Which lights are on, turn them off",
            "Is the door locked?",
            "Turn on the lights",
            "",
        ] {
            assert!(!is_question(&rule, text), "{text}");
        }
    }

    #[test]
    fn a_filler_is_due_once_and_only_while_nothing_blocks_it() {
        let start = Instant::now();
        let at = |milliseconds: u64| start + Duration::from_millis(milliseconds);
        let due = |block_at: Option<u64>| {
            let mut run = FillerRun::default();
            run.stt_ended(at(450), "Turn on the light".into());
            (0..3000).step_by(50).filter(|&now| {
                if block_at.is_some_and(|block_at| now >= block_at) {
                    run.block();
                }
                run.take_due(at(now)).is_some()
            })
            .collect::<Vec<u64>>()
        };
        assert_eq!(due(None), [850]);
        for local_intent_end in [350, 400, 500, 610] {
            assert_eq!(due(Some(local_intent_end)), Vec::<u64>::new(), "{local_intent_end}");
        }
        for gemini_intent_end in [1387, 1500, 1675] {
            assert_eq!(due(Some(gemini_intent_end)), [850], "{gemini_intent_end}");
        }
        assert!(FillerRun::default().take_due(at(5000)).is_none(), "no filler without the end of speech to text");
        let mut run = FillerRun::default();
        assert_eq!(run.skip_reason(), Skip::NotDue);
        run.block();
        assert_eq!(run.skip_reason(), Skip::Blocked);
        run.skip(Skip::NoSet);
        assert_eq!(run.skip_reason(), Skip::NoSet);
    }

    #[test]
    fn the_bags_never_repeat_in_a_row_and_play_every_phrase_once_per_round() {
        let set = set(4, 2);
        let mut bags = Bags::default();
        let mut random = Random::new(7);
        let mut kind = Random::new(11);
        let mut last = None;
        let mut rounds = [Vec::new(), Vec::new()];
        for _ in 0..1000 {
            let question = kind.below(2) == 1;
            let size = if question { 6 } else { 4 };
            let round = &mut rounds[usize::from(question)];
            if (0..size).all(|index| round.contains(&index) || Some(index) == last) {
                round.clear();
            }
            let drawn = bags.draw(&set, question, &mut random).unwrap();
            assert_ne!(Some(drawn), last);
            last = Some(drawn);
            assert!(question || set.files[drawn].pool == Pool::Any);
            assert!(!round.contains(&drawn), "{drawn} twice in {round:?}");
            round.push(drawn);
        }
    }

    #[test]
    fn a_set_with_one_phrase_left_in_a_bag_still_does_not_repeat_it() {
        let set = set(2, 0);
        let mut bags = Bags::default();
        let mut random = Random::new(3);
        let drawn: Vec<usize> = (0..20).map(|_| bags.draw(&set, true, &mut random).unwrap()).collect();
        assert!(drawn.windows(2).all(|pair| pair[0] != pair[1]), "{drawn:?}");
    }
}
