//! Where the application keeps its files (docs/specs.md, section 6.5).

use std::path::PathBuf;

use directories::ProjectDirs;

#[derive(Clone, Debug)]
pub struct Paths {
    pub settings_file: PathBuf,
    pub cache_file: PathBuf,
    pub logs_dir: PathBuf,
}

impl Paths {
    /// Windows: `%APPDATA%\todoist-bubble\config\settings.toml`, then
    /// `%LOCALAPPDATA%\todoist-bubble\data\cache.sqlite3` and `logs\`. Linux: the XDG config, data
    /// and state folders, each with a `todoist-bubble` folder.
    pub fn from_os() -> Result<Self, String> {
        let dirs = ProjectDirs::from("", "", "todoist-bubble")
            .ok_or("the home folder of the user cannot be found")?;
        Ok(Self {
            settings_file: dirs.config_dir().join("settings.toml"),
            cache_file: dirs.data_local_dir().join("cache.sqlite3"),
            logs_dir: logs_dir(&dirs)?,
        })
    }
}

#[cfg(windows)]
fn logs_dir(dirs: &ProjectDirs) -> Result<PathBuf, String> {
    Ok(dirs.data_local_dir().join("logs"))
}

#[cfg(not(windows))]
fn logs_dir(dirs: &ProjectDirs) -> Result<PathBuf, String> {
    let state = dirs
        .state_dir()
        .ok_or("the XDG state folder of the user cannot be found")?;
    Ok(state.join("logs"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn ends_with(path: &Path, tail: &[&str]) -> bool {
        let components: Vec<_> = path
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect();
        components.ends_with(
            &tail
                .iter()
                .map(|part| (*part).to_owned())
                .collect::<Vec<_>>(),
        )
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_match_the_spec() {
        let paths = Paths::from_os().expect("the user has a profile");
        assert!(ends_with(
            &paths.settings_file,
            &["todoist-bubble", "config", "settings.toml"]
        ));
        assert!(ends_with(
            &paths.cache_file,
            &["todoist-bubble", "data", "cache.sqlite3"]
        ));
        assert!(ends_with(
            &paths.logs_dir,
            &["todoist-bubble", "data", "logs"]
        ));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_paths_match_the_spec() {
        let paths = Paths::from_os().expect("the user has a home folder");
        assert!(ends_with(
            &paths.settings_file,
            &["todoist-bubble", "settings.toml"]
        ));
        assert!(ends_with(
            &paths.cache_file,
            &["todoist-bubble", "cache.sqlite3"]
        ));
        assert!(ends_with(&paths.logs_dir, &["todoist-bubble", "logs"]));
    }
}
