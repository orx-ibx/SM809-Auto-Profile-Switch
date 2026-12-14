use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const MIN_NOTIFICATION_MS: u32 = 150;
pub const MAX_NOTIFICATION_MS: u32 = 10_000;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum Profile {
    #[default]
    One = 1,
    Two = 2,
}

impl Profile {
    pub fn other(self) -> Self {
        match self {
            Self::One => Self::Two,
            Self::Two => Self::One,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::One => "Profile 1",
            Self::Two => "Profile 2",
        }
    }

    pub fn default_notification(self) -> &'static str {
        match self {
            Self::One => "sm809 p1",
            Self::Two => "sm809 p2",
        }
    }
}

impl From<Profile> for u8 {
    fn from(profile: Profile) -> Self {
        profile as Self
    }
}

impl TryFrom<u8> for Profile {
    type Error = &'static str;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::One),
            2 => Ok(Self::Two),
            _ => Err("profile must be 1 or 2"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub name: String,
    pub executable: String,
    pub title: String,
    pub enabled: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            name: String::new(),
            executable: String::new(),
            title: String::new(),
            enabled: true,
        }
    }
}

impl Rule {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn matches(&self, executable: &str, title: &str) -> bool {
        let exe = self.executable.trim().to_lowercase();
        let text = self.title.trim().to_lowercase();
        self.enabled
            && (!exe.is_empty() || !text.is_empty())
            && (exe.is_empty() || executable.to_lowercase() == exe)
            && (text.is_empty() || title.to_lowercase().contains(&text))
    }

    pub fn label(&self) -> &str {
        [&self.name, &self.executable, &self.title]
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .map_or("Unnamed rule", String::as_str)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let executable = self.executable.trim();
        if executable.is_empty() && self.title.trim().is_empty() {
            return Err("Enter an executable filename or a title substring.");
        }
        if !executable.is_empty()
            && (executable.contains(['/', '\\', ':'])
                || executable.len() <= 4
                || !executable.to_ascii_lowercase().ends_with(".exe"))
        {
            return Err("Use a filename ending in .exe, such as javaw.exe.");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

impl Hotkey {
    pub fn parse(text: &str) -> Result<Option<Self>, &'static str> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_ESCAPE, VK_F1,
        };
        if text.trim().is_empty() {
            return Ok(None);
        }
        let (prefix, key) = text
            .rsplit_once('+')
            .ok_or("Include Ctrl, Alt, Shift, or Win in the shortcut.")?;
        let key = key.trim().to_ascii_uppercase();
        let key = match key.as_bytes() {
            [c] if c.is_ascii_uppercase() || c.is_ascii_digit() => u32::from(*c),
            b"ESC" | b"ESCAPE" => u32::from(VK_ESCAPE),
            _ => key
                .strip_prefix('F')
                .and_then(|digits| digits.parse::<u32>().ok())
                .filter(|number| (1..=24).contains(number))
                .map(|number| u32::from(VK_F1) + number - 1)
                .ok_or("Use Escape, a letter, a digit, or F1 through F24 as the final key.")?,
        };
        let mut modifiers = 0;
        for part in prefix.split('+').map(str::trim) {
            let modifier = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => MOD_CONTROL,
                "alt" => MOD_ALT,
                "shift" => MOD_SHIFT,
                "win" => MOD_WIN,
                _ => return Err("Use modifiers such as Ctrl+Shift+O."),
            };
            if modifiers & modifier != 0 {
                return Err("Include each modifier once.");
            }
            modifiers |= modifier;
        }
        Ok(Some(Self { modifiers, key }))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationStyle {
    #[default]
    Minimal,
    Styled,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub automation: bool,
    pub default_profile: Profile,
    pub debounce_ms: u64,
    pub hotkey: String,
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub show_profile_notifications: bool,
    pub notification_duration_ms: u32,
    pub notification_style: NotificationStyle,
    pub notification_message_1: String,
    pub notification_message_2: String,
    pub verbose: bool,
    pub auto_scroll: bool,
    pub rules: Vec<Rule>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            automation: true,
            default_profile: Profile::One,
            debounce_ms: 250,
            hotkey: "Ctrl+Shift+O".into(),
            minimize_to_tray: true,
            close_to_tray: true,
            start_with_windows: false,
            start_minimized: false,
            show_profile_notifications: true,
            notification_duration_ms: 1_000,
            notification_style: NotificationStyle::Minimal,
            notification_message_1: Profile::One.default_notification().into(),
            notification_message_2: Profile::Two.default_notification().into(),
            verbose: false,
            auto_scroll: true,
            rules: Vec::new(),
        }
    }
}

impl Settings {
    pub fn notification_message(&self, profile: Profile) -> &str {
        let text = match profile {
            Profile::One => &self.notification_message_1,
            Profile::Two => &self.notification_message_2,
        };
        if text.trim().is_empty() {
            profile.default_notification()
        } else {
            text
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.debounce_ms > 5_000 {
            return Err("Switch delay must be between 0 and 5000 ms.".into());
        }
        if !(MIN_NOTIFICATION_MS..=MAX_NOTIFICATION_MS).contains(&self.notification_duration_ms) {
            return Err(format!(
                "Notification duration must be between {MIN_NOTIFICATION_MS} and {MAX_NOTIFICATION_MS} ms."
            ));
        }
        Hotkey::parse(&self.hotkey)?;
        for (index, rule) in self.rules.iter().enumerate() {
            rule.validate()
                .map_err(|error| format!("Rule {} · {error}", index + 1))?;
        }
        Ok(())
    }

    pub fn load(path: &Path) -> (Self, Option<String>) {
        let parsed = match fs::read_to_string(path) {
            Ok(text) => toml::from_str::<Self>(&text).map_err(|error| error.to_string()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return (Self::default(), None);
            }
            Err(error) => Err(error.to_string()),
        };
        match parsed.and_then(|settings| settings.validate().map(|()| settings)) {
            Ok(settings) => (settings, None),
            Err(error) => (
                Self {
                    automation: false,
                    ..Self::default()
                },
                Some(format!(
                    "Could not load {}. Automation is off. {error}",
                    path.display()
                )),
            ),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let data = toml::to_string_pretty(self).map_err(|error| error.to_string())?;
        let write = || -> io::Result<()> {
            let parent = path
                .parent()
                .ok_or_else(|| io::Error::other("Invalid settings directory"))?;
            let mut file = tempfile::NamedTempFile::new_in(parent)?;
            file.write_all(data.as_bytes())?;
            file.as_file().sync_all()?;
            file.persist(path)?;
            Ok(())
        };
        write().map_err(|error| format!("Could not save {}. {error}", path.display()))
    }
}

pub fn path_for(executable: &Path) -> PathBuf {
    executable.with_file_name("settings.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_use_case_insensitive_and_matching() {
        let mut rule = Rule {
            executable: " JaVaW.ExE ".into(),
            title: "Minecraft".into(),
            ..Rule::new()
        };
        assert!(rule.matches("javaw.exe", "MINECRAFT: Special Edition"));
        assert!(!rule.matches("java.exe", "Minecraft"));
        assert!(!rule.matches("javaw.exe", "Launcher"));
        rule.executable.clear();
        assert!(rule.matches("", "Minecraft"));
        rule.enabled = false;
        assert!(!rule.matches("javaw.exe", "Minecraft"));
        assert!(!Rule::new().matches("", ""));
        rule.title.clear();
        rule.executable = "javaw.exe".into();
        rule.enabled = true;
        assert!(rule.matches("JAVAW.EXE", ""));
    }

    #[test]
    fn settings_round_trip_and_replace() {
        let folder = tempfile::tempdir().unwrap();
        let file = path_for(&folder.path().join("SM809.exe"));
        assert_eq!(Settings::load(&file), (Settings::default(), None));
        let mut settings = Settings {
            default_profile: Profile::Two,
            ..Settings::default()
        };
        settings.rules.push(Rule {
            title: "Minecraft".into(),
            ..Rule::new()
        });
        settings.show_profile_notifications = false;
        settings.notification_duration_ms = 1_750;
        settings.hotkey = "Shift+Escape".into();
        settings.notification_style = NotificationStyle::Styled;
        settings.notification_message_1 = "Game & Office — café".into();
        settings.notification_message_2 = "競技モード".into();
        settings.save(&file).unwrap();
        assert_eq!(Settings::load(&file), (settings.clone(), None));
        settings.automation = false;
        settings.save(&file).unwrap();
        assert_eq!(Settings::load(&file), (settings, None));
        assert_eq!(folder.path().read_dir().unwrap().count(), 1);
    }

    #[test]
    fn old_settings_enable_default_notifications_and_validate_duration() {
        let settings: Settings = toml::from_str("automation = false").unwrap();
        assert!(!settings.automation);
        assert!(settings.show_profile_notifications);
        assert_eq!(settings.notification_duration_ms, 1_000);
        assert_eq!(settings.notification_style, NotificationStyle::Minimal);
        assert_eq!(settings.notification_message(Profile::One), "sm809 p1");
        assert_eq!(settings.notification_message(Profile::Two), "sm809 p2");

        let custom: Settings = toml::from_str(
            "notification_style = 'styled'\nnotification_message_1 = '  '\nnotification_message_2 = 'Office & café'",
        ).unwrap();
        assert_eq!(custom.notification_style, NotificationStyle::Styled);
        assert_eq!(custom.notification_message(Profile::One), "sm809 p1");
        assert_eq!(custom.notification_message(Profile::Two), "Office & café");

        for duration in [0, MIN_NOTIFICATION_MS - 1, MAX_NOTIFICATION_MS + 1] {
            let settings = Settings {
                notification_duration_ms: duration,
                ..Settings::default()
            };
            assert!(settings.validate().is_err());
        }
    }

    #[test]
    fn invalid_settings_are_preserved_and_automation_is_disabled() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.toml");
        for invalid in [
            "default_profile = 3",
            "debounce_ms = 5001",
            "hotkey = 'Ctrl+Ctrl+A'",
            "[",
        ] {
            fs::write(&file, invalid).unwrap();
            let (settings, issue) = Settings::load(&file);
            assert!(!settings.automation);
            assert!(issue.is_some());
            assert_eq!(fs::read_to_string(&file).unwrap(), invalid);
        }
    }

    #[test]
    fn hotkey_grammar() {
        assert!(Hotkey::parse(" Ctrl + Shift + o ").unwrap().is_some());
        assert!(Hotkey::parse("Win+F24").unwrap().is_some());
        assert_eq!(
            Hotkey::parse(" Shift + esc ").unwrap(),
            Hotkey::parse("Shift+Escape").unwrap()
        );
        assert_eq!(Hotkey::parse("").unwrap(), None);
        for invalid in [
            "Ctrl+Alt+",
            "Ctrl+Ctrl+O",
            "O",
            "Escape",
            "Ctrl+F25",
            "Ctrl++O",
        ] {
            assert!(Hotkey::parse(invalid).is_err(), "{invalid}");
        }
    }
}
