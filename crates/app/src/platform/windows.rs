//! Win32 side of the spike, through windows-sys.

use std::cell::RefCell;
use std::collections::HashSet;
use std::io;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
#[cfg(feature = "wgpu")]
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmGetWindowAttribute,
    DwmSetWindowAttribute,
};
#[cfg(feature = "wgpu")]
use windows_sys::Win32::Graphics::Gdi::{
    BLACK_BRUSH, GetStockObject, RDW_ERASE, RDW_ERASENOW, RDW_INVALIDATE, RedrawWindow,
};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::{
    GetAwarenessFromDpiAwarenessContext, GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow,
    GetSystemMetricsForDpi, GetThreadDpiAwarenessContext, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LBUTTON, VK_LWIN, VK_RBUTTON, VK_RWIN,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIcon, EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, IsWindowVisible, MONITORINFOF_PRIMARY,
    SM_CXICON, SM_CXSMICON, SM_SWAPBUTTON, SPI_GETCLIENTAREAANIMATION, STYLESTRUCT,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    SendMessageW, SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, WM_DPICHANGED,
    WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCPAINT, WM_SETICON, WM_STYLECHANGING,
    WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};
#[cfg(feature = "wgpu")]
use windows_sys::Win32::UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, SetClassLongPtrW};
use windows_sys::core::BOOL;

use super::GlobalPointer;
use crate::geometry::{Monitor, PhysRect};
use crate::icon_art;
use crate::theme::Mode;

/// The desktop and the taskbars: as the foreground window, they never hide the bubble.
const SHELL_WINDOW_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

/// The "Animation effects" setting of Windows.
pub fn animations_enabled() -> Result<bool, String> {
    let mut animations: BOOL = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut animations as *mut BOOL).cast(),
            0,
        )
    };
    if ok == 0 {
        Err(last_error(
            "SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)",
        ))
    } else {
        Ok(animations != 0)
    }
}

/// The notification area's icon size at the system scale: 16 px at 100 %, 20 at 125 %, and so on.
pub fn small_icon_size() -> u32 {
    // SAFETY: plain query calls without pointers.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
    u32::try_from(size)
        .ok()
        .filter(|size| *size > 0)
        .unwrap_or(16)
}

/// The theme of the window icons, 1 for light and 2 for dark; 0 until a theme is applied, while
/// winit's icon stays.
static ICON_MODE: AtomicU8 = AtomicU8::new(0);
/// The window icons drawn so far, by theme and side in pixels, as `HICON` values. A window keeps
/// using the icon it was given, so they live as long as the process: a few per theme and DPI.
static ICONS: Mutex<Vec<(Mode, i32, usize)>> = Mutex::new(Vec::new());

pub fn set_icon_mode(mode: Mode) {
    let value = match mode {
        Mode::Light => 1,
        Mode::Dark => 2,
    };
    ICON_MODE.store(value, Ordering::Relaxed);
}

fn icon_mode() -> Option<Mode> {
    match ICON_MODE.load(Ordering::Relaxed) {
        1 => Some(Mode::Light),
        2 => Some(Mode::Dark),
        _ => None,
    }
}

/// The window icon of `mode`, `size` pixels square, drawn on first use.
fn icon_handle(mode: Mode, size: i32) -> Option<HICON> {
    let mut icons = ICONS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, _, handle)) = icons
        .iter()
        .find(|(icon_mode, side, _)| *icon_mode == mode && *side == size)
    {
        return Some(*handle as HICON);
    }
    let side = u32::try_from(size).ok().filter(|side| *side > 0)?;
    let pixels = icon_art::window_pixels(mode, side);
    // CreateIcon takes 32-bit pixels in BGRA order with straight alpha. The AND mask, one bit per
    // pixel in rows of whole 16-bit words, is unused when the pixels have an alpha channel.
    let bgra: Vec<u8> = pixels
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha])
        .collect();
    let mask = vec![0u8; side.div_ceil(16) as usize * 2 * side as usize];
    // SAFETY: both buffers hold a `size`-pixel square, at 32 and 1 bits per pixel.
    let handle = unsafe {
        CreateIcon(
            std::ptr::null_mut(),
            size,
            size,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
    };
    if handle.is_null() {
        tracing::warn!(
            "cannot create a {size} px window icon: {}",
            io::Error::last_os_error()
        );
        return None;
    }
    icons.push((mode, size, handle as usize));
    Some(handle)
}

/// The DPI of the window, or of the system when the window gives none.
fn window_dpi(hwnd: HWND) -> u32 {
    // SAFETY: plain query calls without pointers.
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => unsafe { GetDpiForSystem() },
        dpi => dpi,
    }
}

/// Gives the window both icons of `mode`, drawn at its DPI: the large one shows in the taskbar
/// and in Alt+Tab. Runs in the window's subclass procedure, the only place `DefSubclassProc`
/// works.
///
/// # Safety
///
/// Called from [`keep_frame_off`] only, for the window it runs for.
unsafe fn set_icons(hwnd: HWND, mode: Mode) {
    let dpi = window_dpi(hwnd);
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        // SAFETY: plain query call without pointers.
        let size = unsafe { GetSystemMetricsForDpi(metric, dpi) };
        if let Some(icon) = icon_handle(mode, size) {
            // SAFETY: the icon lives as long as the process; the caller runs in the subclass
            // procedure of `hwnd`.
            unsafe { DefSubclassProc(hwnd, WM_SETICON, kind as WPARAM, icon as LPARAM) };
        }
    }
}

/// Draws the icons of a window that has just been given [`keep_frame_off`]: any `WM_SETICON`
/// makes it set both icons in the current theme. The small icon is sent, so that the window gets
/// at least that one if the subclass is missing.
fn draw_icons(hwnd: HWND) -> Option<String> {
    let mode = icon_mode()?;
    // SAFETY: plain query call without pointers.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, window_dpi(hwnd)) };
    let icon = icon_handle(mode, size)?;
    // SAFETY: a window of this thread; the icon lives as long as the process.
    unsafe { SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon as LPARAM) };
    Some(format!("{mode:?} icons"))
}

/// The class winit registers for its windows: the bubble and the panel.
const WINIT_WINDOW_CLASS: &str = "Window Class";

pub struct Platform {
    /// Windows already fixed up, by handle.
    fixed_windows: RefCell<HashSet<usize>>,
}

impl Platform {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            fixed_windows: RefCell::new(HashSet::new()),
        })
    }

    pub fn monitors(&self) -> Result<Vec<Monitor>, String> {
        let mut handles: Vec<HMONITOR> = Vec::new();
        // SAFETY: the callback only runs during the call and receives a pointer to `handles`.
        let ok = unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(collect_monitor),
                &mut handles as *mut Vec<HMONITOR> as LPARAM,
            )
        };
        if ok == 0 {
            return Err(last_error("EnumDisplayMonitors"));
        }
        handles.into_iter().map(monitor).collect()
    }

    pub fn pointer(&self) -> Result<GlobalPointer, String> {
        let mut point = POINT { x: 0, y: 0 };
        // SAFETY: `point` is a valid out pointer.
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err(last_error("GetCursorPos"));
        }
        // SAFETY: plain query calls without pointers.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let (primary, secondary) = if swapped {
            (VK_RBUTTON, VK_LBUTTON)
        } else {
            (VK_LBUTTON, VK_RBUTTON)
        };
        // SAFETY: plain query calls without pointers.
        let (primary, secondary) = unsafe {
            (
                GetAsyncKeyState(i32::from(primary)),
                GetAsyncKeyState(i32::from(secondary)),
            )
        };
        Ok(GlobalPointer {
            x: point.x,
            y: point.y,
            primary_down: primary < 0,
            secondary_down: secondary < 0,
        })
    }

    /// The foreground window's visible bounds when it may be fullscreen: a window of another
    /// process without a title bar, neither the desktop nor a taskbar. A maximized window keeps
    /// its title bar, so it never counts, even over an auto-hidden taskbar.
    pub fn fullscreen_candidate(&self) -> Result<Option<PhysRect>, String> {
        // SAFETY: plain query call without pointers.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return Ok(None);
        }
        let mut pid = 0u32;
        // SAFETY: `pid` is a valid out pointer.
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        // SAFETY: plain query call without pointers.
        if pid == unsafe { GetCurrentProcessId() } {
            return Ok(None);
        }
        if SHELL_WINDOW_CLASSES.contains(&class_name(hwnd).as_str()) {
            return Ok(None);
        }
        // SAFETY: plain query call without pointers.
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        if style & WS_CAPTION == WS_CAPTION {
            return Ok(None);
        }
        let mut bounds = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: the attribute writes one RECT, the size given, to the pointer.
        let result = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as _,
                (&mut bounds as *mut RECT).cast(),
                std::mem::size_of::<RECT>() as u32,
            )
        };
        // SAFETY: `bounds` is a valid out pointer.
        if result != 0 && unsafe { GetWindowRect(hwnd, &mut bounds) } == 0 {
            return Err(last_error("GetWindowRect"));
        }
        Ok(Some(rect(bounds)))
    }

    /// Whether a Windows key is down, which egui does not report.
    pub fn super_down(&self) -> bool {
        // SAFETY: plain query calls without pointers.
        unsafe {
            GetAsyncKeyState(i32::from(VK_LWIN)) < 0 || GetAsyncKeyState(i32::from(VK_RWIN)) < 0
        }
    }

    /// Windows 11 draws a shadow around winit's windows, which keep `WS_CAPTION` and, for the
    /// undecorated shadow egui asks for, a 1 px non-client strip at the top; it also draws a 1 px
    /// border and rounds their corners: all of them outline the transparent margin. With wgpu, the
    /// swap chain is a DirectComposition visual over the window's GDI surface, which shows white
    /// while nothing paints it: it is painted black, which the blur-behind winit sets on
    /// transparent windows turns transparent.
    pub fn fix_up_own_windows(&self) -> Vec<String> {
        let windows = match own_window_handles() {
            Ok(windows) => windows,
            Err(err) => return vec![format!("listing own windows failed: {err}")],
        };
        let mut lines = Vec::new();
        for hwnd in windows {
            if class_name(hwnd) != WINIT_WINDOW_CLASS
                || self.fixed_windows.borrow().contains(&(hwnd as usize))
            {
                continue;
            }
            let actions: Vec<String> = [
                remove_frame(hwnd),
                set_dwm_attribute(hwnd, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, "border removed"),
                set_dwm_attribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    DWMWCP_DONOTROUND as u32,
                    "corners square",
                ),
            ]
            .into_iter()
            .chain(paint_gdi_surface_black(hwnd))
            .chain(draw_icons(hwnd))
            .collect();
            self.fixed_windows.borrow_mut().insert(hwnd as usize);
            lines.push(format!("window {hwnd:?}: {}", actions.join(", ")));
        }
        lines
    }

    pub fn environment(&self) -> Vec<(String, String)> {
        let mut lines = vec![("OS".to_owned(), os_version())];

        // SAFETY: plain query calls without pointers.
        let awareness =
            unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) };
        let awareness = match awareness {
            0 => "unaware".to_owned(),
            1 => "system aware".to_owned(),
            2 => "per-monitor aware".to_owned(),
            other => format!("unknown ({other})"),
        };
        lines.push(("DPI awareness".to_owned(), awareness));

        let mut animations: BOOL = 0;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes a BOOL to the given pointer.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut animations as *mut BOOL).cast(),
                0,
            )
        };
        let animations = if ok == 0 {
            last_error("SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)")
        } else if animations != 0 {
            "on".to_owned()
        } else {
            "off".to_owned()
        };
        lines.push(("Animation effects".to_owned(), animations));
        lines
    }

    pub fn own_windows(&self) -> Result<Vec<String>, String> {
        Ok(own_window_handles()?
            .into_iter()
            .map(describe_window)
            .collect())
    }
}

/// The top-level windows of this process.
fn own_window_handles() -> Result<Vec<HWND>, String> {
    // SAFETY: plain query call without pointers.
    let mut search = (unsafe { GetCurrentProcessId() }, Vec::<HWND>::new());
    // SAFETY: the callback only runs during the call and receives a pointer to `search`.
    let ok = unsafe {
        EnumWindows(
            Some(collect_own_window),
            &mut search as *mut (u32, Vec<HWND>) as LPARAM,
        )
    };
    if ok == 0 {
        return Err(last_error("EnumWindows"));
    }
    Ok(search.1)
}

/// Id of [`keep_frame_off`] among the window's subclasses.
const FRAME_SUBCLASS_ID: usize = 1;

/// Takes the window frame off for good: `WS_CAPTION`, which winit sets again on many state changes,
/// and the 1 px non-client strip winit keeps at the top for the undecorated shadow egui asks for.
fn remove_frame(hwnd: HWND) -> String {
    // SAFETY: plain calls on a window of this thread; the subclass procedure is a static
    // function that removes itself when the window is destroyed.
    unsafe {
        if SetWindowSubclass(hwnd, Some(keep_frame_off), FRAME_SUBCLASS_ID, 0) == 0 {
            return last_error("SetWindowSubclass");
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_CAPTION as isize));
        let flags = SWP_FRAMECHANGED
            | SWP_NOMOVE
            | SWP_NOSIZE
            | SWP_NOZORDER
            | SWP_NOOWNERZORDER
            | SWP_NOACTIVATE;
        if SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, flags) == 0 {
            return last_error("SetWindowPos(SWP_FRAMECHANGED)");
        }
    }
    "frame removed".to_owned()
}

unsafe extern "system" fn keep_frame_off(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        WM_STYLECHANGING if wparam as i32 == GWL_STYLE => {
            // SAFETY: for GWL_STYLE, WM_STYLECHANGING carries a pointer to a STYLESTRUCT.
            let styles = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
            styles.styleNew &= !WS_CAPTION;
        }
        // The whole window is client area: returning 0 keeps the proposed rectangle as is.
        WM_NCCALCSIZE if wparam != 0 => return 0,
        // Without a caption, the default handling paints a classic title bar over the window
        // when it loses the focus; -1 asks it not to repaint the non-client area.
        WM_NCACTIVATE => {
            // SAFETY: forwards the message to the next procedure of the window.
            return unsafe { DefSubclassProc(hwnd, message, wparam, -1) };
        }
        // winit's windows have no non-client area: nothing to paint there.
        WM_NCPAINT => return 0,
        // winit sets only the small icon, from the viewport builder's image, which Windows would
        // scale: both icons are drawn at the window's DPI in the current theme instead.
        WM_SETICON => {
            if let Some(mode) = icon_mode() {
                // SAFETY: this is the subclass procedure of `hwnd`.
                unsafe { set_icons(hwnd, mode) };
                return 0;
            }
        }
        WM_DPICHANGED => {
            // SAFETY: forwards the message to the next procedure of the window.
            let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
            if let Some(mode) = icon_mode() {
                // SAFETY: this is the subclass procedure of `hwnd`.
                unsafe { set_icons(hwnd, mode) };
            }
            return result;
        }
        WM_NCDESTROY => {
            // SAFETY: removes this procedure from the window it was set on.
            unsafe { RemoveWindowSubclass(hwnd, Some(keep_frame_off), FRAME_SUBCLASS_ID) };
        }
        _ => {}
    }
    // SAFETY: forwards the message to the next procedure of the window.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Sets a 32-bit DWM window attribute; returns `done`, or why it failed (Windows 10 refuses the
/// Windows 11 attributes).
fn set_dwm_attribute(hwnd: HWND, attribute: i32, value: u32, done: &str) -> String {
    // SAFETY: `value` outlives the call and its size is given.
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute as u32,
            (&value as *const u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    if result == 0 {
        done.to_owned()
    } else {
        format!("DwmSetWindowAttribute({attribute}) failed with {result:#x}")
    }
}

/// Paints the window's GDI surface black, now and on every later erase, through the class brush:
/// the class is winit's, shared by this process's windows only.
#[cfg(feature = "wgpu")]
fn paint_gdi_surface_black(hwnd: HWND) -> Option<String> {
    // SAFETY: plain calls on a window of this thread; a stock brush needs no cleanup.
    unsafe {
        let brush = GetStockObject(BLACK_BRUSH);
        SetLastError(0);
        if SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush as isize) == 0 && GetLastError() != 0 {
            return Some(last_error("SetClassLongPtrW(GCLP_HBRBACKGROUND)"));
        }
        let flags = RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW;
        if RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), flags) == 0 {
            return Some(last_error("RedrawWindow"));
        }
    }
    Some("GDI surface painted black".to_owned())
}

/// glow draws into the GDI surface itself: nothing to paint.
#[cfg(not(feature = "wgpu"))]
fn paint_gdi_surface_black(_hwnd: HWND) -> Option<String> {
    None
}

fn class_name(hwnd: HWND) -> String {
    let mut class = [0u16; 256];
    // SAFETY: the buffer is valid for the size given.
    unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    wide_to_string(&class)
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data` is the `Vec<HMONITOR>` passed by `Platform::monitors`.
    let handles = unsafe { &mut *(data as *mut Vec<HMONITOR>) };
    handles.push(monitor);
    1
}

unsafe extern "system" fn collect_own_window(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the tuple passed by `Platform::own_windows`.
    let (pid, windows) = unsafe { &mut *(data as *mut (u32, Vec<HWND>)) };
    let mut window_pid = 0u32;
    // SAFETY: `window_pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut window_pid) };
    if window_pid == *pid {
        windows.push(hwnd);
    }
    1
}

fn monitor(handle: HMONITOR) -> Result<Monitor, String> {
    // SAFETY: MONITORINFOEXW is plain data; zero is a valid value for every field.
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: cbSize announces the extended structure, which `info` is.
    let ok = unsafe {
        GetMonitorInfoW(
            handle,
            (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>(),
        )
    };
    if ok == 0 {
        return Err(last_error("GetMonitorInfoW"));
    }
    let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
    // SAFETY: both out pointers are valid.
    let result = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    let scale = (result == 0).then(|| dpi_x as f32 / 96.0);
    Ok(Monitor {
        name: wide_to_string(&info.szDevice),
        bounds: rect(info.monitorInfo.rcMonitor),
        work_area: rect(info.monitorInfo.rcWork),
        scale,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

fn describe_window(hwnd: HWND) -> String {
    let mut title = [0u16; 256];
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: the buffer and the rect are valid for the sizes given.
    let (visible, ex_style) = unsafe {
        GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        GetWindowRect(hwnd, &mut bounds);
        (
            IsWindowVisible(hwnd) != 0,
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32,
        )
    };
    let flags: Vec<&str> = [
        (WS_EX_TOPMOST, "TOPMOST"),
        (WS_EX_TOOLWINDOW, "TOOLWINDOW"),
        (WS_EX_APPWINDOW, "APPWINDOW"),
        (WS_EX_NOACTIVATE, "NOACTIVATE"),
        (WS_EX_LAYERED, "LAYERED"),
        (WS_EX_TRANSPARENT, "TRANSPARENT"),
        (WS_EX_NOREDIRECTIONBITMAP, "NOREDIRECTIONBITMAP"),
    ]
    .into_iter()
    .filter(|(flag, _)| ex_style & flag != 0)
    .map(|(_, name)| name)
    .collect();
    format!(
        "{:?} \"{}\" class {} {} {}, ex-style [{}]",
        hwnd,
        wide_to_string(&title),
        class_name(hwnd),
        if visible { "visible" } else { "hidden" },
        rect(bounds),
        flags.join(" ")
    )
}

fn os_version() -> String {
    // SAFETY: OSVERSIONINFOW is plain data; zero is a valid value for every field.
    let mut info: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
    // SAFETY: `info` is a valid, sized out structure.
    let status = unsafe { RtlGetVersion(&mut info) };
    if status != 0 {
        return format!("RtlGetVersion failed with status {status:#x}");
    }
    format!(
        "Windows {}.{} build {}",
        info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
    )
}

fn rect(rect: RECT) -> PhysRect {
    PhysRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn wide_to_string(buffer: &[u16]) -> String {
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

fn last_error(call: &str) -> String {
    format!("{call} failed: {}", io::Error::last_os_error())
}
