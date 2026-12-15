//! Win32 side of the spike, through windows-sys.

use std::io;

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::{
    GetAwarenessFromDpiAwarenessContext, GetDpiForMonitor, GetThreadDpiAwarenessContext,
    MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, MONITORINFOF_PRIMARY,
    SM_SWAPBUTTON, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW, WS_EX_APPWINDOW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT,
};
use windows_sys::core::BOOL;

use super::GlobalPointer;
use crate::geometry::{Monitor, PhysRect};

pub struct Platform;

impl Platform {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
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
        let primary = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        // SAFETY: plain query call without pointers.
        let state = unsafe { GetAsyncKeyState(i32::from(primary)) };
        Ok(GlobalPointer {
            x: point.x,
            y: point.y,
            primary_down: state < 0,
        })
    }

    pub fn fix_up_own_windows(&self) -> Vec<String> {
        Vec::new()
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
        Ok(search.1.into_iter().map(describe_window).collect())
    }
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
    let mut class = [0u16; 256];
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: the buffers and the rect are valid for the sizes given.
    let (visible, ex_style) = unsafe {
        GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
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
        wide_to_string(&class),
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
