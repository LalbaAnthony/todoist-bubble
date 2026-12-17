//! X11 side of the spike, through x11rb, on its own connection next to winit's.

use std::cell::RefCell;
use std::collections::HashSet;

use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, KeyButMask, VisualClass,
    Window,
};
use x11rb::rust_connection::RustConnection;

use super::GlobalPointer;
use crate::geometry::{Monitor, PhysRect};

/// `_NET_WM_STATE` client message action.
const NET_WM_STATE_ADD: u32 = 1;
/// `_NET_WM_STATE` source indication: a normal application.
const SOURCE_APPLICATION: u32 = 1;

pub struct Platform {
    conn: RustConnection,
    screen_num: usize,
    root: Window,
    fixed_windows: RefCell<HashSet<Window>>,
}

impl Platform {
    pub fn new() -> Result<Self, String> {
        let (conn, screen_num) =
            x11rb::connect(None).map_err(|e| format!("cannot connect to the X server: {e}"))?;
        let root = conn
            .setup()
            .roots
            .get(screen_num)
            .ok_or_else(|| format!("X screen {screen_num} does not exist"))?
            .root;
        Ok(Self {
            conn,
            screen_num,
            root,
            fixed_windows: RefCell::new(HashSet::new()),
        })
    }

    pub fn monitors(&self) -> Result<Vec<Monitor>, String> {
        let reply = self
            .conn
            .randr_get_monitors(self.root, true)
            .map_err(error)?
            .reply()
            .map_err(error)?;
        let work_area = self.work_area()?;
        Ok(reply
            .monitors
            .iter()
            .map(|monitor| {
                let bounds = PhysRect::from_origin_size(
                    monitor.x.into(),
                    monitor.y.into(),
                    monitor.width.into(),
                    monitor.height.into(),
                );
                Monitor {
                    name: self.atom_name(monitor.name),
                    bounds,
                    work_area: work_area
                        .and_then(|area| intersection(area, bounds))
                        .unwrap_or(bounds),
                    scale: None,
                    primary: monitor.primary,
                }
            })
            .collect())
    }

    pub fn pointer(&self) -> Result<GlobalPointer, String> {
        let reply = self
            .conn
            .query_pointer(self.root)
            .map_err(error)?
            .reply()
            .map_err(error)?;
        Ok(GlobalPointer {
            x: reply.root_x.into(),
            y: reply.root_y.into(),
            primary_down: reply.mask.contains(KeyButMask::BUTTON1),
            secondary_down: reply.mask.contains(KeyButMask::BUTTON3),
        })
    }

    /// The active window's bounds when the window manager shows it fullscreen
    /// (`_NET_WM_STATE_FULLSCREEN`) and it belongs to another process.
    pub fn fullscreen_candidate(&self) -> Result<Option<PhysRect>, String> {
        let Some(&active) = self
            .property32(self.root, self.atom("_NET_ACTIVE_WINDOW")?)?
            .first()
        else {
            return Ok(None);
        };
        if active == 0 {
            return Ok(None);
        }
        if self.property32(active, self.atom("_NET_WM_PID")?)?.first() == Some(&std::process::id())
        {
            return Ok(None);
        }
        let states = self.property32(active, self.atom("_NET_WM_STATE")?)?;
        if !states.contains(&self.atom("_NET_WM_STATE_FULLSCREEN")?) {
            return Ok(None);
        }
        let geometry = self
            .conn
            .get_geometry(active)
            .map_err(error)?
            .reply()
            .map_err(error)?;
        let origin = self
            .conn
            .translate_coordinates(active, self.root, 0, 0)
            .map_err(error)?
            .reply()
            .map_err(error)?;
        Ok(Some(PhysRect::from_origin_size(
            origin.dst_x.into(),
            origin.dst_y.into(),
            geometry.width.into(),
            geometry.height.into(),
        )))
    }

    /// Whether a Super key is down, which egui does not report: the `Mod4` modifier, Super's in
    /// the usual keymaps.
    pub fn super_down(&self) -> bool {
        self.conn
            .query_pointer(self.root)
            .map_err(error)
            .and_then(|cookie| cookie.reply().map_err(error))
            .is_ok_and(|reply| reply.mask.contains(KeyButMask::MOD4))
    }

    /// winit ignores the taskbar flag on X11: ask the window manager through `_NET_WM_STATE`.
    pub fn fix_up_own_windows(&self) -> Vec<String> {
        let windows = match self.own_window_ids() {
            Ok(windows) => windows,
            Err(err) => return vec![format!("listing own windows failed: {err}")],
        };
        let mut lines = Vec::new();
        for window in windows {
            if self.fixed_windows.borrow().contains(&window) {
                continue;
            }
            match self.title(window) {
                Ok(title) if super::keeps_taskbar(&title) => {
                    self.fixed_windows.borrow_mut().insert(window);
                    lines.push(format!(
                        "window {window:#x} \"{title}\" keeps its taskbar entry"
                    ));
                    continue;
                }
                Ok(_) => {}
                Err(err) => {
                    lines.push(format!("reading the title of {window:#x} failed: {err}"));
                    continue;
                }
            }
            match self.skip_taskbar(window) {
                Ok(()) => {
                    self.fixed_windows.borrow_mut().insert(window);
                    lines.push(format!(
                        "asked the WM to skip the taskbar and pager for window {window:#x}"
                    ));
                }
                Err(err) => lines.push(format!("skip taskbar for {window:#x} failed: {err}")),
            }
        }
        lines
    }

    pub fn environment(&self) -> Vec<(String, String)> {
        let mut lines: Vec<(String, String)> = [
            "XDG_SESSION_TYPE",
            "XDG_CURRENT_DESKTOP",
            "DESKTOP_SESSION",
            "WAYLAND_DISPLAY",
            "DISPLAY",
        ]
        .into_iter()
        .map(|name| {
            let value = std::env::var(name).unwrap_or_else(|_| "unset".to_owned());
            (name.to_owned(), value)
        })
        .collect();

        let setup = self.conn.setup();
        lines.push((
            "X server".to_owned(),
            format!(
                "{} release {}",
                String::from_utf8_lossy(&setup.vendor),
                setup.release_number
            ),
        ));
        lines.push(("Window manager".to_owned(), self.window_manager()));
        lines.push(("Compositor".to_owned(), self.compositor()));
        lines.push(("32-bit TrueColor visual".to_owned(), self.argb_visual()));
        lines.push(("Xft.dpi".to_owned(), self.xft_dpi()));
        for hint in [
            "_NET_WORKAREA",
            "_NET_WM_STATE_ABOVE",
            "_NET_WM_STATE_SKIP_TASKBAR",
            "_NET_ACTIVE_WINDOW",
        ] {
            let supported = match self.supports(hint) {
                Ok(true) => "supported".to_owned(),
                Ok(false) => "not supported".to_owned(),
                Err(err) => err,
            };
            lines.push((hint.to_owned(), supported));
        }
        lines
    }

    pub fn own_windows(&self) -> Result<Vec<String>, String> {
        let net_wm_state = self.atom("_NET_WM_STATE")?;
        let net_wm_window_type = self.atom("_NET_WM_WINDOW_TYPE")?;
        self.own_window_ids()?
            .into_iter()
            .map(|window| {
                let title = self.title(window)?;
                let states = self.atom_names(&self.property32(window, net_wm_state)?);
                let types = self.atom_names(&self.property32(window, net_wm_window_type)?);
                let attributes = self
                    .conn
                    .get_window_attributes(window)
                    .map_err(error)?
                    .reply()
                    .map_err(error)?;
                let geometry = self
                    .conn
                    .get_geometry(window)
                    .map_err(error)?
                    .reply()
                    .map_err(error)?;
                Ok(format!(
                    "{window:#x} \"{title}\" depth {}, override-redirect {}, type [{}], state [{}]",
                    geometry.depth,
                    attributes.override_redirect,
                    types.join(" "),
                    states.join(" ")
                ))
            })
            .collect()
    }

    fn own_window_ids(&self) -> Result<Vec<Window>, String> {
        let pid_atom = self.atom("_NET_WM_PID")?;
        let clients = self.property32(self.root, self.atom("_NET_CLIENT_LIST")?)?;
        let pid = std::process::id();
        let mut own = Vec::new();
        for window in clients {
            if self.property32(window, pid_atom)?.first() == Some(&pid) {
                own.push(window);
            }
        }
        Ok(own)
    }

    fn title(&self, window: Window) -> Result<String, String> {
        Ok(
            String::from_utf8_lossy(&self.property(window, self.atom("_NET_WM_NAME")?)?.value)
                .into_owned(),
        )
    }

    fn skip_taskbar(&self, window: Window) -> Result<(), String> {
        let event = ClientMessageEvent::new(
            32,
            window,
            self.atom("_NET_WM_STATE")?,
            [
                NET_WM_STATE_ADD,
                self.atom("_NET_WM_STATE_SKIP_TASKBAR")?,
                self.atom("_NET_WM_STATE_SKIP_PAGER")?,
                SOURCE_APPLICATION,
                0,
            ],
        );
        self.conn
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            )
            .map_err(error)?;
        self.conn.flush().map_err(error)
    }

    fn work_area(&self) -> Result<Option<PhysRect>, String> {
        let values = self.property32(self.root, self.atom("_NET_WORKAREA")?)?;
        let desktop = self
            .property32(self.root, self.atom("_NET_CURRENT_DESKTOP")?)?
            .first()
            .copied()
            .unwrap_or(0) as usize;
        Ok(values.as_chunks::<4>().0.get(desktop).map(|area| {
            PhysRect::from_origin_size(
                area[0] as i32,
                area[1] as i32,
                area[2] as i32,
                area[3] as i32,
            )
        }))
    }

    fn window_manager(&self) -> String {
        let check = || -> Result<String, String> {
            let Some(&wm_window) = self
                .property32(self.root, self.atom("_NET_SUPPORTING_WM_CHECK")?)?
                .first()
            else {
                return Ok("none advertised (_NET_SUPPORTING_WM_CHECK unset)".to_owned());
            };
            let name = self.property(wm_window, self.atom("_NET_WM_NAME")?)?.value;
            Ok(String::from_utf8_lossy(&name).into_owned())
        };
        check().unwrap_or_else(|err| err)
    }

    fn compositor(&self) -> String {
        let check = || -> Result<String, String> {
            let selection = self.atom(&format!("_NET_WM_CM_S{}", self.screen_num))?;
            let owner = self
                .conn
                .get_selection_owner(selection)
                .map_err(error)?
                .reply()
                .map_err(error)?
                .owner;
            Ok(if owner == x11rb::NONE {
                "none".to_owned()
            } else {
                format!("running (selection owner {owner:#x})")
            })
        };
        check().unwrap_or_else(|err| err)
    }

    fn argb_visual(&self) -> String {
        let screen = &self.conn.setup().roots[self.screen_num];
        let found = screen.allowed_depths.iter().any(|depth| {
            depth.depth == 32
                && depth
                    .visuals
                    .iter()
                    .any(|visual| visual.class == VisualClass::TRUE_COLOR)
        });
        if found { "available" } else { "missing" }.to_owned()
    }

    fn xft_dpi(&self) -> String {
        let check = || -> Result<String, String> {
            let resources = self
                .property(self.root, AtomEnum::RESOURCE_MANAGER.into())?
                .value;
            let resources = String::from_utf8_lossy(&resources);
            Ok(resources
                .lines()
                .find_map(|line| line.strip_prefix("Xft.dpi:"))
                .map(|value| value.trim().to_owned())
                .unwrap_or_else(|| "unset".to_owned()))
        };
        check().unwrap_or_else(|err| err)
    }

    fn supports(&self, hint: &str) -> Result<bool, String> {
        let supported = self.property32(self.root, self.atom("_NET_SUPPORTED")?)?;
        Ok(supported.contains(&self.atom(hint)?))
    }

    fn atom(&self, name: &str) -> Result<Atom, String> {
        Ok(self
            .conn
            .intern_atom(false, name.as_bytes())
            .map_err(error)?
            .reply()
            .map_err(error)?
            .atom)
    }

    fn atom_name(&self, atom: Atom) -> String {
        self.conn
            .get_atom_name(atom)
            .map_err(error)
            .and_then(|cookie| cookie.reply().map_err(error))
            .map(|reply| String::from_utf8_lossy(&reply.name).into_owned())
            .unwrap_or_else(|err| format!("atom {atom} ({err})"))
    }

    fn atom_names(&self, atoms: &[Atom]) -> Vec<String> {
        atoms.iter().map(|&atom| self.atom_name(atom)).collect()
    }

    fn property(
        &self,
        window: Window,
        property: Atom,
    ) -> Result<x11rb::protocol::xproto::GetPropertyReply, String> {
        self.conn
            .get_property(false, window, property, AtomEnum::ANY, 0, 1 << 16)
            .map_err(error)?
            .reply()
            .map_err(error)
    }

    fn property32(&self, window: Window, property: Atom) -> Result<Vec<u32>, String> {
        Ok(self
            .property(window, property)?
            .value32()
            .map(Iterator::collect)
            .unwrap_or_default())
    }
}

/// `_NET_WORKAREA` spans the whole virtual screen: a monitor's work area is its part of it.
fn intersection(a: PhysRect, b: PhysRect) -> Option<PhysRect> {
    let rect = PhysRect {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    };
    (rect.width() > 0 && rect.height() > 0).then_some(rect)
}

fn error(err: impl std::fmt::Display) -> String {
    err.to_string()
}
