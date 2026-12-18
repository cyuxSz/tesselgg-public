use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum HotkeyAction { ReapplyLayouts, ToggleMuteSecondary }
#[cfg(windows)]
pub fn spawn_global_hotkey_listener<F>(running: Arc<AtomicBool>, mut on_action: F) -> std::thread::JoinHandle<()> where F: FnMut(HotkeyAction) + Send + 'static {
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT};
    use windows::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY};
    std::thread::spawn(move || unsafe {
        let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_SHIFT.0 | MOD_NOREPEAT.0);
        let _ = RegisterHotKey(None, 1, mods, 0x52); let _ = RegisterHotKey(None, 2, mods, 0x4D);
        let mut msg = MSG::default();
        while running.load(Ordering::Relaxed) {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_HOTKEY {
                    match msg.wParam.0 as i32 { 1 => on_action(HotkeyAction::ReapplyLayouts), 2 => on_action(HotkeyAction::ToggleMuteSecondary), _ => {} }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let _ = UnregisterHotKey(None, 1); let _ = UnregisterHotKey(None, 2);
    })
}
#[cfg(not(windows))]
pub fn spawn_global_hotkey_listener<F>(running: Arc<AtomicBool>, _on_action: F) -> std::thread::JoinHandle<()> where F: FnMut(HotkeyAction) + Send + 'static {
    std::thread::spawn(move || { while running.load(Ordering::Relaxed) { std::thread::sleep(std::time::Duration::from_millis(200)); } })
}
