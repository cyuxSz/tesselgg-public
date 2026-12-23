#![forbid(unsafe_code)]
use anyhow::Result;
pub struct SessionFirewallGuard<F: FnOnce(&str, u16) -> Result<()>> { label: String, port: u16, cleanup: Option<F> }
impl<F: FnOnce(&str, u16) -> Result<()>> SessionFirewallGuard<F> {
    pub fn new(label: impl Into<String>, port: u16, cleanup: F) -> Self { Self { label: label.into(), port, cleanup: Some(cleanup) } }
}
impl<F: FnOnce(&str, u16) -> Result<()>> Drop for SessionFirewallGuard<F> {
    fn drop(&mut self) { if let Some(f) = self.cleanup.take() { let _ = f(&self.label, self.port); } }
}
