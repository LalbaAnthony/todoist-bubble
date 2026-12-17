//! The settings model and its file, `settings.toml` (docs/specs.md, section 4.9).
//!
//! The file has one flat key per setting. A key the app does not know is ignored and reported to
//! the caller; a missing key takes its default; a value the app does not accept refuses the whole
//! file. The app writes a new file from a template, with the allowed values in comments, and edits
//! an existing one in place.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml_edit::{DocumentMut, Item, TomlError, Value};

pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+Space";

/// The keys of `settings.toml`, in file order.
const KEYS: [&str; 7] = [
    "hotkey",
    "start_with_os",
    "show_bubble",
    "bubble_size",
    "theme",
    "language",
    "log_level",
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The global hotkey as the user wrote it; parsed when it is registered.
    pub hotkey: String,
    pub start_with_os: bool,
    pub show_bubble: bool,
    pub bubble_size: BubbleSize,
    pub theme: Theme,
    pub language: Language,
    pub log_level: LogLevel,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.to_owned(),
            start_with_os: true,
            show_bubble: true,
            bubble_size: BubbleSize::M,
            theme: Theme::System,
            language: Language::System,
            log_level: LogLevel::Info,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum BubbleSize {
    S,
    M,
    L,
}

impl BubbleSize {
    fn as_str(self) -> &'static str {
        match self {
            Self::S => "S",
            Self::M => "M",
            Self::L => "L",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Language {
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "fr")]
    French,
}

impl Language {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::English => "en",
            Self::French => "fr",
        }
    }
}

/// Ordered from the fewest messages to the most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("cannot read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// The message names the line and column, and quotes the line.
    #[error("{}: {message}", path.display())]
    Invalid { path: PathBuf, message: String },
    #[error("cannot write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// The settings read from the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSettings {
    pub settings: Settings,
    /// Keys of the file the app does not know, ignored.
    pub unknown_keys: Vec<String>,
    /// The file did not exist and was written with the defaults.
    pub created: bool,
}

impl Settings {
    /// Parses the content of `settings.toml`. Returns the settings and the unknown keys.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), String> {
        let settings: Settings = toml::from_str(text).map_err(|err| err.to_string())?;
        let table: toml::Table = toml::from_str(text).map_err(|err| err.to_string())?;
        let unknown_keys = table
            .keys()
            .filter(|key| !KEYS.contains(&key.as_str()))
            .cloned()
            .collect();
        Ok((settings, unknown_keys))
    }

    /// The content of `settings.toml`: a header line, then one key per line with its allowed
    /// values in a comment.
    pub fn to_toml(&self) -> String {
        let hotkey = toml::Value::String(self.hotkey.clone()).to_string();
        format!(
            "# Bubble for Todoist settings\n\
             hotkey = {hotkey}  # a key combination, such as Ctrl+Alt+Space\n\
             start_with_os = {}  # true or false\n\
             show_bubble = {}  # true or false\n\
             bubble_size = \"{}\"  # S, M or L\n\
             theme = \"{}\"  # system, light or dark\n\
             language = \"{}\"  # system, en or fr\n\
             log_level = \"{}\"  # error, warn, info, debug or trace\n",
            self.start_with_os,
            self.show_bubble,
            self.bubble_size.as_str(),
            self.theme.as_str(),
            self.language.as_str(),
            self.log_level.as_str(),
        )
    }

    /// Reads the file at `path`; when it does not exist, writes it with the defaults, creating its
    /// folder.
    pub fn load_or_create(path: &Path) -> Result<LoadedSettings, SettingsError> {
        match fs::read_to_string(path) {
            Ok(text) => {
                let (settings, unknown_keys) =
                    Self::parse(&text).map_err(|message| SettingsError::Invalid {
                        path: path.to_owned(),
                        message,
                    })?;
                Ok(LoadedSettings {
                    settings,
                    unknown_keys,
                    created: false,
                })
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let settings = Self::default();
                settings.save(path)?;
                Ok(LoadedSettings {
                    settings,
                    unknown_keys: Vec::new(),
                    created: true,
                })
            }
            Err(source) => Err(SettingsError::Read {
                path: path.to_owned(),
                source,
            }),
        }
    }

    /// Writes the settings to `path` through a temporary file, so that a crash never leaves it
    /// half written, creating its folder. An existing file is edited in place (lot 9 decision):
    /// see [`Settings::edit`]. A missing file is written from the template.
    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        let text = match fs::read_to_string(path) {
            Ok(current) => self
                .edit(&current)
                .map_err(|message| SettingsError::Invalid {
                    path: path.to_owned(),
                    message,
                })?,
            Err(err) if err.kind() == io::ErrorKind::NotFound => self.to_toml(),
            Err(source) => {
                return Err(SettingsError::Read {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        let write_error = |source| SettingsError::Write {
            path: path.to_owned(),
            source,
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(write_error)?;
        }
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        fs::write(&temporary, text).map_err(write_error)?;
        fs::rename(&temporary, path).map_err(write_error)
    }

    /// `current`, the text of `settings.toml`, with these settings: only the keys whose value
    /// differs are rewritten, each keeping its comment; the comments, the order and the unknown
    /// keys stay. A missing key counts as its default: it is added, with the template's comment,
    /// only when the setting differs from the default.
    pub fn edit(&self, current: &str) -> Result<String, String> {
        let mut document: DocumentMut =
            current.parse().map_err(|err: TomlError| err.to_string())?;
        let template: DocumentMut = self
            .to_toml()
            .parse()
            .map_err(|err: TomlError| format!("the settings template does not parse: {err}"))?;
        let defaults: DocumentMut = Self::default()
            .to_toml()
            .parse()
            .map_err(|err: TomlError| format!("the settings template does not parse: {err}"))?;
        for key in KEYS {
            let (Some((template_key, template_item)), Some(default)) = (
                template.as_table().get_key_value(key),
                defaults.get(key).and_then(Item::as_value),
            ) else {
                return Err(format!("the settings template has no {key}"));
            };
            let Some(wanted) = template_item.as_value() else {
                return Err(format!("the settings template's {key} is not a value"));
            };
            match document.get_mut(key) {
                Some(item) => match item.as_value_mut() {
                    Some(value) => {
                        if !same_value(value, wanted) {
                            let decor = value.decor().clone();
                            *value = wanted.clone();
                            *value.decor_mut() = decor;
                        }
                    }
                    None => return Err(format!("{key} is not a value")),
                },
                None => {
                    if !same_value(default, wanted) {
                        document.insert_formatted(template_key, template_item.clone());
                    }
                }
            }
        }
        Ok(document.to_string())
    }
}

/// Whether two values of the settings are equal, whatever their formatting.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::String(a), Value::String(b)) => a.value() == b.value(),
        (Value::Boolean(a), Value::Boolean(b)) => a.value() == b.value(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_spec() {
        let settings = Settings::default();
        assert_eq!(settings.hotkey, "Ctrl+Alt+Space");
        assert!(settings.start_with_os);
        assert!(settings.show_bubble);
        assert_eq!(settings.bubble_size, BubbleSize::M);
        assert_eq!(settings.theme, Theme::System);
        assert_eq!(settings.language, Language::System);
        assert_eq!(settings.log_level, LogLevel::Info);
    }

    #[test]
    fn the_written_file_reads_back() {
        let settings = Settings {
            hotkey: "Ctrl+Shift+\"K\"".to_owned(),
            start_with_os: false,
            show_bubble: false,
            bubble_size: BubbleSize::L,
            theme: Theme::Dark,
            language: Language::French,
            log_level: LogLevel::Trace,
        };
        let (read, unknown) = Settings::parse(&settings.to_toml()).expect("the file parses");
        assert_eq!(read, settings);
        assert!(unknown.is_empty());
    }

    #[test]
    fn the_default_file_lists_the_allowed_values() {
        let text = Settings::default().to_toml();
        assert!(text.starts_with("# Bubble for Todoist settings\n"));
        assert!(text.contains("bubble_size = \"M\"  # S, M or L\n"));
        assert!(text.contains("language = \"system\"  # system, en or fr\n"));
        assert!(text.contains("log_level = \"info\"  # error, warn, info, debug or trace\n"));
    }

    #[test]
    fn missing_keys_take_their_default_and_unknown_keys_are_reported() {
        let (settings, unknown) =
            Settings::parse("theme = \"dark\"\nthem = \"light\"\n").expect("the file parses");
        assert_eq!(
            settings,
            Settings {
                theme: Theme::Dark,
                ..Settings::default()
            }
        );
        assert_eq!(unknown, vec!["them".to_owned()]);
    }

    #[test]
    fn an_unknown_value_names_its_line() {
        let error =
            Settings::parse("show_bubble = true\ntheme = \"blue\"\n").expect_err("blue is refused");
        assert!(error.contains("line 2"), "{error}");
        assert!(error.contains("blue"), "{error}");
    }

    #[test]
    fn a_syntax_error_is_refused() {
        assert!(Settings::parse("theme = dark\n").is_err());
    }

    #[test]
    fn a_wrong_type_is_refused() {
        assert!(Settings::parse("show_bubble = \"yes\"\n").is_err());
    }

    #[test]
    fn an_edit_rewrites_only_the_changed_value_and_keeps_its_comment() {
        let current = "# my settings\ntheme = \"system\"  # system, light or dark\n\n# mine\nshow_bubble = true # keep it\nfoo = 1\n";
        let settings = Settings {
            theme: Theme::Dark,
            ..Settings::default()
        };
        let edited = settings.edit(current).expect("the file is edited");
        assert_eq!(
            edited,
            "# my settings\ntheme = \"dark\"  # system, light or dark\n\n# mine\nshow_bubble = true # keep it\nfoo = 1\n"
        );
    }

    #[test]
    fn an_edit_adds_a_missing_key_only_when_it_leaves_its_default() {
        let current = "theme = \"light\"\n";
        let same = Settings {
            theme: Theme::Light,
            ..Settings::default()
        };
        assert_eq!(same.edit(current).expect("the file is edited"), current);

        let changed = Settings {
            theme: Theme::Light,
            show_bubble: false,
            ..Settings::default()
        };
        let edited = changed.edit(current).expect("the file is edited");
        assert_eq!(
            edited,
            "theme = \"light\"\nshow_bubble = false  # true or false\n"
        );
        let (read, _) = Settings::parse(&edited).expect("the edited file parses");
        assert_eq!(read, changed);
    }

    #[test]
    fn an_edit_of_the_template_reads_back() {
        let settings = Settings {
            hotkey: "Ctrl+Shift+K".to_owned(),
            start_with_os: false,
            show_bubble: false,
            bubble_size: BubbleSize::S,
            theme: Theme::Light,
            language: Language::English,
            log_level: LogLevel::Debug,
        };
        let edited = settings
            .edit(&Settings::default().to_toml())
            .expect("the file is edited");
        assert_eq!(edited, settings.to_toml());
    }

    #[test]
    fn an_edit_refuses_a_file_that_does_not_parse() {
        assert!(Settings::default().edit("theme = dark\n").is_err());
    }

    #[test]
    fn save_edits_an_existing_file_in_place() {
        let folder = std::env::temp_dir().join(format!(
            "bubble-core-settings-{}-{}",
            std::process::id(),
            line!()
        ));
        let path = folder.join("settings.toml");
        fs::create_dir_all(&folder).expect("the test folder is created");
        fs::write(&path, "# mine\nunknown = 3\n").expect("the test writes the file");
        let settings = Settings {
            log_level: LogLevel::Trace,
            ..Settings::default()
        };
        settings.save(&path).expect("the file is saved");
        assert_eq!(
            fs::read_to_string(&path).expect("the file exists"),
            "# mine\nunknown = 3\nlog_level = \"trace\"  # error, warn, info, debug or trace\n"
        );
        fs::remove_dir_all(&folder).expect("the test folder is removed");
    }

    #[test]
    fn log_levels_are_ordered() {
        assert!(LogLevel::Error < LogLevel::Warn);
        assert!(LogLevel::Info < LogLevel::Trace);
    }

    #[test]
    fn load_or_create_writes_the_defaults_once() {
        let folder = std::env::temp_dir().join(format!(
            "bubble-core-settings-{}-{}",
            std::process::id(),
            line!()
        ));
        let path = folder.join("config").join("settings.toml");

        let first = Settings::load_or_create(&path).expect("the file is created");
        assert!(first.created);
        assert_eq!(first.settings, Settings::default());
        assert_eq!(
            fs::read_to_string(&path).expect("the file exists"),
            Settings::default().to_toml()
        );

        fs::write(&path, "theme = \"light\"\n").expect("the test rewrites the file");
        let second = Settings::load_or_create(&path).expect("the file is read");
        assert!(!second.created);
        assert_eq!(second.settings.theme, Theme::Light);

        fs::write(&path, "theme = \"blue\"\n").expect("the test rewrites the file");
        assert!(matches!(
            Settings::load_or_create(&path),
            Err(SettingsError::Invalid { .. })
        ));

        fs::remove_dir_all(&folder).expect("the test folder is removed");
    }
}
