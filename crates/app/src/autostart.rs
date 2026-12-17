//! Start at login (docs/specs.md, sections 4.9 and 6.5): the `todoist-bubble` value of the current
//! user's Run key on Windows, `~/.config/autostart/todoist-bubble.desktop` on Linux, both pointing
//! at the running executable. Every normal launch writes or removes the entry to match the setting
//! (lot 9 decision), so a moved executable keeps starting.

use auto_launch::{AutoLaunch, AutoLaunchBuilder};

/// The Run value's name and the autostart file's name.
const NAME: &str = "todoist-bubble";

/// Writes the entry when `on`, removes it otherwise. Removing an absent entry is not an error.
pub fn set(on: bool) -> Result<(), String> {
    let entry = entry()?;
    let result = if on { entry.enable() } else { entry.disable() };
    result.map_err(|err| err.to_string())
}

fn entry() -> Result<AutoLaunch, String> {
    let exe = std::env::current_exe()
        .map_err(|err| format!("cannot find the running executable: {err}"))?;
    let path = exe
        .to_str()
        .ok_or_else(|| format!("the executable path {} is not Unicode", exe.display()))?;
    let mut builder = AutoLaunchBuilder::new();
    builder.set_app_name(NAME).set_app_path(path);
    // The current user's Run key only: the default tries the machine-wide key first.
    #[cfg(windows)]
    builder.set_windows_enable_mode(auto_launch::WindowsEnableMode::CurrentUser);
    #[cfg(target_os = "linux")]
    builder.set_linux_launch_mode(auto_launch::LinuxLaunchMode::XdgAutostart);
    builder.build().map_err(|err| err.to_string())
}
