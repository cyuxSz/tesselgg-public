use anyhow::Result;
use std::path::Path;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo { pub index: usize, pub name: String, pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub is_primary: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayRect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
impl MonitorInfo { pub fn rect(&self) -> DisplayRect { DisplayRect { x: self.x, y: self.y, w: self.w, h: self.h } } }

#[cfg(windows)]
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::core::BOOL;
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW};
    unsafe extern "system" fn cb(hm: HMONITOR, _hdc: HDC, _r: *mut RECT, lp: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(lp.0 as *mut Vec<MonitorInfo>);
            let mut info = MONITORINFOEXW::default(); info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(hm, &mut info.monitorInfo as *mut _).as_bool() {
                let r = info.monitorInfo.rcMonitor;
                let end = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
                list.push(MonitorInfo { index: list.len(), name: String::from_utf16_lossy(&info.szDevice[..end]), x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, is_primary: (info.monitorInfo.dwFlags & 1) != 0 });
            }
        }
        BOOL(1)
    }
    let mut ms: Vec<MonitorInfo> = Vec::new();
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut ms as *mut Vec<MonitorInfo> as isize)); }
    ms.sort_by(|a, b| b.is_primary.cmp(&a.is_primary).then(a.x.cmp(&b.x)));
    for (i, m) in ms.iter_mut().enumerate() { m.index = i; }
    if ms.is_empty() { ms.push(MonitorInfo { index: 0, name: "DISPLAY1".into(), x: 0, y: 0, w: 1920, h: 1080, is_primary: true }); }
    ms
}
#[cfg(not(windows))]
pub fn enumerate_monitors() -> Vec<MonitorInfo> { vec![MonitorInfo { index: 0, name: "DISPLAY1".into(), x: 0, y: 0, w: 1920, h: 1080, is_primary: true }] }

#[cfg(windows)]
pub fn set_process_priority_below_normal(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, PROCESS_SET_INFORMATION};
    unsafe { if let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) { let ok = SetPriorityClass(h, BELOW_NORMAL_PRIORITY_CLASS).is_ok(); let _ = CloseHandle(h); return ok; } }
    false
}
#[cfg(not(windows))]
pub fn set_process_priority_below_normal(_pid: u32) -> bool { false }

#[cfg(windows)]
pub fn boost_sunshine_priority(high: bool) -> Result<usize> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows::Win32::System::Threading::{OpenProcess, SetPriorityClass, HIGH_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_SET_INFORMATION};
    let class = if high { HIGH_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
    let mut n = 0;
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let end = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..end]).eq_ignore_ascii_case("sunshine.exe") {
                    if let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, e.th32ProcessID) { if SetPriorityClass(h, class).is_ok() { n += 1; } let _ = CloseHandle(h); }
                }
                if Process32NextW(snap, &mut e).is_err() { break; }
            }
        }
        let _ = CloseHandle(snap);
    }
    Ok(n)
}
#[cfg(not(windows))]
pub fn boost_sunshine_priority(_high: bool) -> Result<usize> { Ok(0) }

#[cfg(windows)]
pub fn scan_running_exe_names() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    let mut names = Vec::new();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    let end = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                    names.push(String::from_utf16_lossy(&e.szExeFile[..end]));
                    if Process32NextW(snap, &mut e).is_err() { break; }
                }
            }
            let _ = CloseHandle(snap);
        }
    }
    names
}
#[cfg(not(windows))]
pub fn scan_running_exe_names() -> Vec<String> { Vec::new() }

pub fn is_hidhide_installed() -> bool {
    #[cfg(windows)] { Path::new(r"C:\Windows\System32\drivers\HidHide.sys").is_file() }
    #[cfg(not(windows))] { false }
}

#[cfg(windows)]
pub fn poll_xinput_slot(slot: u32) -> Option<(u16, u8, u8)> {
    use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    let mut st = XINPUT_STATE::default();
    if unsafe { XInputGetState(slot, &mut st) } == 0 { Some((st.Gamepad.wButtons.0, st.Gamepad.bLeftTrigger, st.Gamepad.bRightTrigger)) } else { None }
}
#[cfg(not(windows))]
pub fn poll_xinput_slot(_slot: u32) -> Option<(u16, u8, u8)> { None }

/// Converts `0x00RRGGBB` into Win32 `COLORREF` (`0x00BBGGRR`).
#[inline]
pub const fn rgb_to_colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    (b << 16) | (g << 8) | r
}

/// Applies Win32 DWM immersive dark mode (`DWMWA_USE_IMMERSIVE_DARK_MODE = 20`) and
/// optional Windows 11 caption/text colors (`35`, `36`) to match the active app theme.
#[cfg(windows)]
pub fn apply_window_theme(hwnd_raw: isize, dark_mode: bool, caption_rgb: u32, text_rgb: u32) -> bool {
    use core::ffi::c_void;
    use windows::core::BOOL;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWINDOWATTRIBUTE, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    };

    if hwnd_raw == 0 {
        return false;
    }

    let hwnd = HWND(hwnd_raw as *mut c_void);
    let dark_val = BOOL(if dark_mode { 1 } else { 0 });
    let dark_ok = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark_val).cast(),
            std::mem::size_of::<BOOL>() as u32,
        )
        .is_ok()
    };

    // Fallback attribute 19 for older Windows 10 builds (18985..19041) if 20 failed.
    let dark_ok = if dark_ok {
        true
    } else {
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(19),
                (&raw const dark_val).cast(),
                std::mem::size_of::<BOOL>() as u32,
            )
            .is_ok()
        }
    };

    let caption_color = rgb_to_colorref(caption_rgb);
    let text_color = rgb_to_colorref(text_rgb);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            (&raw const caption_color).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            (&raw const text_color).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }

    dark_ok
}

#[cfg(not(windows))]
pub fn apply_window_theme(
    _hwnd_raw: isize,
    _dark_mode: bool,
    _caption_rgb: u32,
    _text_rgb: u32,
) -> bool {
    false
}

/// Cloaks or uncloaks a Win32 window via `DWMWA_CLOAK` (13) so the first DirectComposition
/// frame can render and present before any pixel becomes visible on screen.
#[cfg(windows)]
pub fn set_window_cloaked(hwnd_raw: isize, cloaked: bool) -> bool {
    use core::ffi::c_void;
    use windows::core::BOOL;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};

    if hwnd_raw == 0 {
        return false;
    }

    let hwnd = HWND(hwnd_raw as *mut c_void);
    let value = BOOL(if cloaked { 1 } else { 0 });
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&raw const value).cast(),
            std::mem::size_of::<BOOL>() as u32,
        )
        .is_ok()
    }
}

#[cfg(not(windows))]
pub fn set_window_cloaked(_hwnd_raw: isize, _cloaked: bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_to_colorref_swaps_red_and_blue_channels() {
        assert_eq!(rgb_to_colorref(0x0E1116), 0x0016110E);
        assert_eq!(rgb_to_colorref(0xF2F4F7), 0x00F7F4F2);
        assert_eq!(rgb_to_colorref(0xFF0000), 0x000000FF);
        assert_eq!(rgb_to_colorref(0x00FF00), 0x0000FF00);
        assert_eq!(rgb_to_colorref(0x0000FF), 0x00FF0000);
    }

    #[test]
    fn null_hwnd_is_safely_rejected() {
        assert!(!apply_window_theme(0, true, 0x0E1116, 0xF0F4F8));
        assert!(!set_window_cloaked(0, true));
        assert!(!set_window_cloaked(0, false));
    }
}
