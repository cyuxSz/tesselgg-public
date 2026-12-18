#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GlassFxConfig { pub enabled: bool, pub suspend_during_gameplay: bool, pub downscale_factor: u8, pub tint_alpha: f32 }
impl Default for GlassFxConfig { fn default() -> Self { Self { enabled: true, suspend_during_gameplay: true, downscale_factor: 2, tint_alpha: 0.72 } } }
impl GlassFxConfig { pub fn is_active_for_frame(self, running: bool, min: bool) -> bool { self.enabled && !min && !(self.suspend_during_gameplay && running) } }
