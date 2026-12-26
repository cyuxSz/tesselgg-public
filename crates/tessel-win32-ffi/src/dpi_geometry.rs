use crate::window_ops::DisplayRect;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DwmFrameMargins { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

#[cfg(windows)]
pub fn enable_per_monitor_v2_dpi_awareness() -> bool {
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok() }
}
#[cfg(not(windows))]
pub fn enable_per_monitor_v2_dpi_awareness() -> bool { true }

pub fn compensate_dwm_margins(desired: DisplayRect, m: DwmFrameMargins) -> DisplayRect {
    DisplayRect { x: desired.x - m.left, y: desired.y - m.top, w: desired.w + m.left + m.right, h: desired.h + m.top + m.bottom }
}

pub fn logical_to_physical_px(logical: i32, monitor_dpi: u32) -> i32 {
    let dpi = monitor_dpi.clamp(96, 480) as i64;
    // Mantén la aritmética y el redondeo existentes; al volver a i32, no desbordar ni envolver.
    let fisicos = ((i64::from(logical) * dpi) + 48) / 96;
    fisicos.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(windows)]
pub fn apply_dpi_compensated_borderless(target_pid: u32, desired: DisplayRect) -> bool {
    use std::mem::size_of;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::core::BOOL;
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
        SetWindowLongPtrW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
        WS_CAPTION, WS_THICKFRAME,
    };
    struct F { pid: u32, hwnd: Option<HWND> }
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        unsafe {
            let f = &mut *(lp.0 as *mut F);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == f.pid && IsWindowVisible(hwnd).as_bool() { f.hwnd = Some(hwnd); return BOOL(0); }
        }
        BOOL(1)
    }
    let mut f = F { pid: target_pid, hwnd: None };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut f as *mut F as isize));
        let Some(hwnd) = f.hwnd else { return false; };
        let st = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, st & !((WS_CAPTION.0 | WS_THICKFRAME.0) as isize));
        let (mut wr, mut er) = (RECT::default(), RECT::default());
        let m = if GetWindowRect(hwnd, &mut wr).is_ok()
            && DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut er as *mut RECT).cast(), size_of::<RECT>() as u32).is_ok()
        {
            DwmFrameMargins { left: (er.left - wr.left).max(0), top: (er.top - wr.top).max(0), right: (wr.right - er.right).max(0), bottom: (wr.bottom - er.bottom).max(0) }
        } else { DwmFrameMargins::default() };
        let adj = compensate_dwm_margins(desired, m);
        SetWindowPos(hwnd, None, adj.x, adj.y, adj.w, adj.h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED).is_ok()
    }
}
#[cfg(not(windows))]
pub fn apply_dpi_compensated_borderless(_target_pid: u32, _desired: DisplayRect) -> bool { true }

#[cfg(test)]
mod tests {
    use super::logical_to_physical_px;

    #[test]
    fn escala_con_limites_de_dpi_y_redondeo_original() {
        assert_eq!(logical_to_physical_px(100, 0), 100);
        assert_eq!(logical_to_physical_px(1, 144), 2);
        assert_eq!(logical_to_physical_px(100, 144), 150);
        assert_eq!(logical_to_physical_px(-100, 144), -149);
        assert_eq!(logical_to_physical_px(100, u32::MAX), 500);
    }

    #[test]
    fn convierte_extremos_sin_wrap_ni_panico() {
        assert_eq!(logical_to_physical_px(i32::MAX, 480), i32::MAX);
        assert_eq!(logical_to_physical_px(i32::MIN, 480), i32::MIN);
        assert_eq!(logical_to_physical_px(0, 480), 0);
    }
}
