//! Un motivo con tipo encima de su causa. El `context` de `anyhow` esconde el tipo del motivo al
//! recorrer la cadena, y la interfaz lo necesita para mostrarlo en el idioma elegido.

use std::{error::Error, fmt};

/// Lo que falló y, debajo, por qué. Se muestra como el motivo solo.
#[derive(Debug)]
pub struct Caused<E> {
    reason: E,
    cause: anyhow::Error,
}

impl<E: fmt::Display> fmt::Display for Caused<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.reason.fmt(f)
    }
}

impl<E: Error> Error for Caused<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.cause.as_ref())
    }
}

/// El motivo de este eslabón de la cadena, si es de tipo `E`.
pub fn reason_in<'a, E: Error + 'static>(link: &'a (dyn Error + 'static)) -> Option<&'a E> {
    link.downcast_ref::<E>().or_else(|| link.downcast_ref::<Caused<E>>().map(|caused| &caused.reason))
}

/// Como `anyhow::Context`, con un motivo que se puede reconocer después con [`reason_in`].
pub(crate) trait Because<T> {
    fn because<E: Error + Send + Sync + 'static>(self, reason: E) -> anyhow::Result<T>
    where
        Self: Sized,
    {
        self.because_with(|| reason)
    }

    fn because_with<E: Error + Send + Sync + 'static>(self, reason: impl FnOnce() -> E) -> anyhow::Result<T>;
}

impl<T, X: Into<anyhow::Error>> Because<T> for Result<T, X> {
    fn because_with<E: Error + Send + Sync + 'static>(self, reason: impl FnOnce() -> E) -> anyhow::Result<T> {
        self.map_err(|cause| anyhow::Error::new(Caused { reason: reason(), cause: cause.into() }))
    }
}

impl<T> Because<T> for Option<T> {
    fn because_with<E: Error + Send + Sync + 'static>(self, reason: impl FnOnce() -> E) -> anyhow::Result<T> {
        self.ok_or_else(|| anyhow::Error::new(reason()))
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;
    use crate::{profiles::ProfileError, safe_store::SafeStoreError};

    #[test]
    fn every_reason_keeps_its_type_and_its_cause() {
        let error = Err::<(), _>(io::Error::from(io::ErrorKind::PermissionDenied))
            .because(SafeStoreError::MissingFileName)
            .because(ProfileError::ReadBackupFailed)
            .because(ProfileError::ImportRolledBack)
            .unwrap_err();
        let links: Vec<_> = error.chain().collect();
        assert_eq!(links.len(), 4);
        assert!(matches!(reason_in(links[0]), Some(ProfileError::ImportRolledBack)));
        assert!(matches!(reason_in(links[1]), Some(ProfileError::ReadBackupFailed)));
        assert_eq!(reason_in(links[2]), Some(&SafeStoreError::MissingFileName));
        assert_eq!(
            links[3].downcast_ref::<io::Error>().map(io::Error::kind),
            Some(io::ErrorKind::PermissionDenied)
        );
    }

    #[test]
    fn a_missing_value_is_the_reason_itself() {
        let error = None::<()>.because(ProfileError::NewerRemaps).unwrap_err();
        assert!(matches!(error.downcast_ref(), Some(ProfileError::NewerRemaps)));
        assert_eq!(error.chain().count(), 1);
    }
}
