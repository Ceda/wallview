use crate::screen::{Screen, Situation};
use crate::screens::{Kind, LocalTime};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Nothing,
    Black,
    Frame(Kind),
}

pub fn surface(screen: Screen, situation: &Situation, time: Option<LocalTime>, dark_room: bool) -> Surface {
    match screen {
        Screen::Screensaver if time.is_some() => Surface::Frame(Kind::Clock { night: dark_room }),
        Screen::Screensaver | Screen::DisplayOff => Surface::Black,
        other => kind(other, situation).map_or(Surface::Nothing, Surface::Frame),
    }
}

fn kind(screen: Screen, situation: &Situation) -> Option<Kind> {
    match screen {
        Screen::Boot => Some(Kind::Boot),
        Screen::Setup => Some(Kind::Setup),
        Screen::Offline => Some(Kind::Offline),
        Screen::Info => Some(Kind::Info),
        Screen::SignedOut => Some(Kind::SignedOut { help: situation.signed_out_help }),
        Screen::DashboardProblem => Some(Kind::DashboardProblem),
        Screen::Voice => Some(Kind::Voice),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY_SCREEN: [Screen; 15] = [
        Screen::Prompt,
        Screen::Update,
        Screen::Restart,
        Screen::Voice,
        Screen::Identify,
        Screen::Info,
        Screen::Setup,
        Screen::Screensaver,
        Screen::DisplayOff,
        Screen::WifiChanged,
        Screen::Offline,
        Screen::SignedOut,
        Screen::DashboardProblem,
        Screen::Boot,
        Screen::Dashboard,
    ];

    fn time() -> Option<LocalTime> {
        Some(LocalTime { hour: 21, minute: 43, weekday: 4, day: 11, month: 11 })
    }

    #[test]
    fn every_screen_is_in_the_table() {
        for screen in EVERY_SCREEN {
            match screen {
                Screen::Prompt
                | Screen::Update
                | Screen::Restart
                | Screen::Voice
                | Screen::Identify
                | Screen::Info
                | Screen::Setup
                | Screen::Screensaver
                | Screen::DisplayOff
                | Screen::WifiChanged
                | Screen::Offline
                | Screen::SignedOut
                | Screen::DashboardProblem
                | Screen::Boot
                | Screen::Dashboard => {}
            }
        }
        for (index, screen) in EVERY_SCREEN.iter().enumerate() {
            assert!(!EVERY_SCREEN[..index].contains(screen), "{screen:?} twice");
        }
    }

    #[test]
    fn signed_out_turns_to_its_help_with_the_situation() {
        let waiting = Situation { signed_out: true, ..Situation::default() };
        assert_eq!(kind(Screen::SignedOut, &waiting), Some(Kind::SignedOut { help: false }));
        let help = Situation { signed_out_help: true, ..waiting };
        assert_eq!(kind(Screen::SignedOut, &help), Some(Kind::SignedOut { help: true }));
        assert_eq!(kind(Screen::DashboardProblem, &waiting), Some(Kind::DashboardProblem));
        assert_eq!(kind(Screen::Dashboard, &waiting), None);
    }

    #[test]
    fn sleep_screens_draw_the_clock_only_with_the_time() {
        let situation = Situation::default();
        assert_eq!(surface(Screen::Screensaver, &situation, time(), false), Surface::Frame(Kind::Clock { night: false }));
        assert_eq!(surface(Screen::Screensaver, &situation, time(), true), Surface::Frame(Kind::Clock { night: true }));
        assert_eq!(surface(Screen::Screensaver, &situation, None, true), Surface::Black);
        assert_eq!(surface(Screen::DisplayOff, &situation, time(), false), Surface::Black);
        assert_eq!(surface(Screen::Dashboard, &situation, time(), false), Surface::Nothing);
        assert_eq!(surface(Screen::Offline, &situation, time(), false), Surface::Frame(Kind::Offline));
    }

    #[test]
    fn every_screen_maps_what_it_mapped_before() {
        use Surface::{Black, Frame, Nothing};
        let table = [
            (Screen::Prompt, Nothing),
            (Screen::Update, Nothing),
            (Screen::Restart, Nothing),
            (Screen::Voice, Frame(Kind::Voice)),
            (Screen::Identify, Nothing),
            (Screen::Info, Frame(Kind::Info)),
            (Screen::Setup, Frame(Kind::Setup)),
            (Screen::Screensaver, Frame(Kind::Clock { night: false })),
            (Screen::DisplayOff, Black),
            (Screen::WifiChanged, Nothing),
            (Screen::Offline, Frame(Kind::Offline)),
            (Screen::SignedOut, Frame(Kind::SignedOut { help: false })),
            (Screen::DashboardProblem, Frame(Kind::DashboardProblem)),
            (Screen::Boot, Frame(Kind::Boot)),
            (Screen::Dashboard, Nothing),
        ];
        assert_eq!(table.map(|(screen, _)| screen), EVERY_SCREEN);
        let situation = Situation::default();
        for (screen, expected) in table {
            assert_eq!(surface(screen, &situation, time(), false), expected, "{screen:?}");
        }
    }

    #[test]
    fn the_untimed_and_night_variants_differ_only_for_the_screensaver() {
        let situation = Situation::default();
        for screen in EVERY_SCREEN {
            let day = surface(screen, &situation, time(), false);
            assert_eq!(surface(screen, &situation, time(), true) == day, screen != Screen::Screensaver, "{screen:?} night");
            assert_eq!(surface(screen, &situation, None, false) == day, screen != Screen::Screensaver, "{screen:?} untimed");
        }
        let help = Situation { signed_out_help: true, ..situation };
        assert_eq!(surface(Screen::SignedOut, &help, None, false), Surface::Frame(Kind::SignedOut { help: true }));
    }
}
