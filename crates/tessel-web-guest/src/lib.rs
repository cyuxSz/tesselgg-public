#![forbid(unsafe_code)]
pub mod touch_overlay;
pub mod webrtc_session;
pub const EMBEDDED_GUEST_HTML: &str = include_str!("../assets/guest_client.html");
