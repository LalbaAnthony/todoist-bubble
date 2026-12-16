//! Desktop settings through the XDG desktop portal (Linux), on its own blocking D-Bus connection.

use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";
const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
const ENABLE_ANIMATIONS: &str = "enable-animations";

/// GNOME's "Animations" switch; an error on desktops whose portal does not expose it.
pub fn gnome_animations() -> Result<Option<bool>, String> {
    let conn = Connection::session().map_err(|err| format!("no D-Bus session bus: {err}"))?;
    let reply = conn
        .call_method(
            Some(DESTINATION),
            PATH,
            Some(INTERFACE),
            "ReadOne",
            &(GNOME_INTERFACE, ENABLE_ANIMATIONS),
        )
        .map_err(|err| format!("the XDG desktop portal gave no {ENABLE_ANIMATIONS}: {err}"))?;
    let value: OwnedValue = reply
        .body()
        .deserialize()
        .map_err(|err| format!("unreadable {ENABLE_ANIMATIONS} from the portal: {err}"))?;
    bool::try_from(value)
        .map(Some)
        .map_err(|err| format!("{ENABLE_ANIMATIONS} from the portal is not a boolean: {err}"))
}
