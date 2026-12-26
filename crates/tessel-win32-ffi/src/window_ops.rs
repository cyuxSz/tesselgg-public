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
