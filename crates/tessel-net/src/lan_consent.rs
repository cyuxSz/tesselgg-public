#![forbid(unsafe_code)]
use anyhow::{bail, Result};

/// Estado de consentimiento explícito para descubrimiento/anuncio LAN.
/// Por diseño inicia siempre desactivado y jamás se hereda entre sesiones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LanConsentState {
    granted_session: Option<String>,
    revoked_count: u32,
}

impl LanConsentState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Concede permiso explícito de LAN únicamente para `session_id`.
    pub fn grant_for_session(&mut self, session_id: &str) -> Result<()> {
        let trimmed = session_id.trim();
        if trimmed.is_empty() || trimmed.len() > 128 || trimmed.chars().any(|c| c.is_control()) {
            bail!("Identificador de sesión inválido para consentimiento LAN");
        }
        self.granted_session = Some(trimmed.to_owned());
        Ok(())
    }

    /// Revoca inmediatamente el consentimiento activo. Devuelve `true` si había permiso activo.
    pub fn revoke(&mut self) -> bool {
        let was_active = self.granted_session.take().is_some();
        if was_active {
            self.revoked_count = self.revoked_count.saturating_add(1);
        }
        was_active
    }

    /// Al abrir una nueva sesión se limpia cualquier consentimiento previo (sin herencia automática).
    pub fn on_new_session(&mut self) {
        self.granted_session = None;
    }

    /// Devuelve `true` solo si el usuario concedió consentimiento explícito para esta sesión exacta.
    pub fn is_discovery_allowed(&self, session_id: &str) -> bool {
        let trimmed = session_id.trim();
        !trimmed.is_empty() && self.granted_session.as_deref() == Some(trimmed)
    }

    pub fn revoked_count(&self) -> u32 {
        self.revoked_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_discovery_is_disabled_by_default_and_requires_explicit_session_consent() -> Result<()> {
        let mut consent = LanConsentState::new();
        assert!(!consent.is_discovery_allowed("sess-1"));

        consent.grant_for_session("sess-1")?;
        assert!(consent.is_discovery_allowed("sess-1"));
        assert!(!consent.is_discovery_allowed("sess-2"));
        Ok(())
    }

    #[test]
    fn revocation_immediately_disables_lan_and_new_session_does_not_inherit() -> Result<()> {
        let mut consent = LanConsentState::new();
        consent.grant_for_session("sess-1")?;
        assert!(consent.revoke());
        assert!(!consent.is_discovery_allowed("sess-1"));
        assert_eq!(consent.revoked_count(), 1);
        assert!(!consent.revoke());

        consent.grant_for_session("sess-2")?;
        assert!(consent.is_discovery_allowed("sess-2"));
        consent.on_new_session();
        assert!(!consent.is_discovery_allowed("sess-2"));
        assert!(!consent.is_discovery_allowed("sess-3"));
        Ok(())
    }

    #[test]
    fn rejects_empty_or_control_char_session_ids() {
        let mut consent = LanConsentState::new();
        assert!(consent.grant_for_session("").is_err());
        assert!(consent.grant_for_session("   ").is_err());
        assert!(consent.grant_for_session("bad\nsess").is_err());
    }
}
