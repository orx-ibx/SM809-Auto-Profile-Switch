use crate::config::{Profile, Settings};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Context {
    pub window: isize,
    pub process: u32,
    pub executable: String,
    pub title: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pending {
    pub generation: u64,
    pub due: Instant,
    pub target: Profile,
}

#[derive(Default)]
pub struct Policy {
    pub context: Option<Context>,
    pub matched: bool,
    pub manual: bool,
    pub pending: Option<Pending>,
    generation: u64,
}

impl Policy {
    pub fn focus(&mut self, context: Context, settings: &Settings, now: Instant) -> bool {
        let transition = self.context.as_ref().is_none_or(|previous| {
            (previous.window, previous.process) != (context.window, context.process)
        });
        let matched = settings
            .rules
            .iter()
            .any(|rule| rule.matches(&context.executable, &context.title));
        let reevaluate = transition || matched != self.matched;
        self.context = Some(context);
        self.matched = matched;
        if reevaluate {
            self.manual = false;
            self.schedule(settings, now);
        }
        reevaluate
    }

    pub fn settings(&mut self, before: &Settings, after: &Settings, now: Instant) -> bool {
        let previous_target = self.target(before);
        self.matched = self.context.as_ref().is_some_and(|context| {
            after
                .rules
                .iter()
                .any(|rule| rule.matches(&context.executable, &context.title))
        });
        let changed = before.automation != after.automation
            || previous_target != self.target(after)
            || (self.pending.is_some() && before.debounce_ms != after.debounce_ms);
        if changed {
            self.schedule(after, now);
        }
        changed
    }

    pub fn manual(&mut self) {
        self.manual = true;
        self.cancel();
    }

    pub fn schedule(&mut self, settings: &Settings, now: Instant) {
        self.cancel();
        if settings.automation && !self.manual && self.context.is_some() {
            self.pending = Some(Pending {
                generation: self.generation,
                due: now + Duration::from_millis(settings.debounce_ms),
                target: self.target(settings),
            });
        }
    }

    pub fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = None;
    }

    pub fn take_due(&mut self, now: Instant) -> Option<Pending> {
        self.pending.filter(|pending| pending.due <= now)?;
        self.pending.take()
    }

    pub fn is_current(&self, pending: Pending) -> bool {
        pending.generation == self.generation
    }

    pub fn target(&self, settings: &Settings) -> Profile {
        if self.matched {
            settings.default_profile.other()
        } else {
            settings.default_profile
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Rule;

    fn settings() -> Settings {
        Settings {
            rules: vec![
                Rule {
                    executable: "javaw.exe".into(),
                    title: "Minecraft".into(),
                    ..Rule::new()
                },
                Rule {
                    executable: "game.exe".into(),
                    ..Rule::new()
                },
            ],
            ..Settings::default()
        }
    }

    fn window(window: isize, exe: &str, title: &str) -> Context {
        Context {
            window,
            process: 10,
            executable: exe.into(),
            title: title.into(),
        }
    }

    #[test]
    fn manual_cancels_in_flight_work_and_ends_on_same_target_window_transition() {
        let settings = settings();
        let start = Instant::now();
        let mut policy = Policy::default();
        let game = window(1, "javaw.exe", "Minecraft");
        policy.focus(game.clone(), &settings, start);
        let due = start + Duration::from_millis(250);
        let request = policy.take_due(due).unwrap();
        policy.manual();
        assert!(!policy.is_current(request));
        assert!(!policy.focus(game.clone(), &settings, due));
        assert!(policy.manual);
        assert!(policy.pending.is_none());
        assert!(policy.focus(window(2, "game.exe", "Other game"), &settings, due));
        assert!(!policy.manual);
        assert_eq!(policy.pending.unwrap().target, Profile::Two);
        policy.manual();
        policy.focus(game, &settings, due);
        assert_eq!(policy.pending.unwrap().target, Profile::Two);
    }

    #[test]
    fn titles_only_reset_session_when_or_match_changes() {
        let settings = settings();
        let now = Instant::now();
        let mut policy = Policy::default();
        policy.focus(window(1, "javaw.exe", "Minecraft menu"), &settings, now);
        policy.manual();
        assert!(!policy.focus(window(1, "javaw.exe", "Minecraft world"), &settings, now));
        assert!(policy.manual);
        assert!(policy.focus(window(1, "javaw.exe", "Java launcher"), &settings, now));
        assert_eq!(policy.pending.unwrap().target, Profile::One);
    }

    #[test]
    fn debounce_replaces_stale_requests_and_disabling_cancels() {
        let settings = settings();
        let now = Instant::now();
        let mut policy = Policy::default();
        policy.focus(window(1, "game.exe", "Game"), &settings, now);
        let stale = policy.pending.unwrap();
        policy.focus(
            window(2, "notepad.exe", "Notes"),
            &settings,
            now + Duration::from_millis(100),
        );
        assert!(!policy.is_current(stale));
        assert!(policy.take_due(now + Duration::from_millis(349)).is_none());
        let current = policy.take_due(now + Duration::from_millis(350)).unwrap();
        assert_eq!(current.target, Profile::One);
        let mut updated = settings.clone();
        updated.automation = false;
        policy.settings(&settings, &updated, now);
        assert!(!policy.is_current(current));
        assert!(policy.pending.is_none());
    }

    #[test]
    fn swapping_default_reverses_rule_target_and_preserves_current_manual_session() {
        let settings = settings();
        let now = Instant::now();
        let mut policy = Policy::default();
        policy.focus(window(1, "game.exe", "Game"), &settings, now);
        assert_eq!(policy.target(&settings), Profile::Two);
        let updated = Settings {
            default_profile: Profile::Two,
            ..settings.clone()
        };
        policy.settings(&settings, &updated, now);
        assert_eq!(policy.pending.unwrap().target, Profile::One);
        policy.manual();
        policy.settings(&updated, &settings, now);
        assert!(policy.manual);
        assert!(policy.pending.is_none());
    }
}
