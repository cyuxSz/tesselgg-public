//! Traducción por tipo de los errores y avisos que llegan desde `tessel-core`.

use std::io;

use tessel_core::{
    portable_mode::PortableModeError,
    profile_migration::{MigrationError, MigrationNotice},
    profiles::ProfileError,
    reason::reason_in,
    safe_store::{DamagedFileNotice, SafeStoreError},
    split_screen::{SplitOpenNotice, SplitStoreError},
    zip_guard::ZipGuardError,
};

use super::Idioma;

pub fn archivo_danado(idioma: Idioma, notice: &DamagedFileNotice) -> String {
    let file = notice.file.display();
    let aside = notice.aside.display();
    match idioma {
        Idioma::En => format!("{file} was damaged. It was kept as {aside}."),
        Idioma::Es => format!("{file} estaba dañado. Se conservó como {aside}."),
    }
}

pub fn aviso_migracion(idioma: Idioma, notice: &MigrationNotice) -> String {
    match (idioma, notice) {
        (Idioma::En, MigrationNotice::Copied(old)) => format!(
            "Copied profiles from {}; the original was kept.",
            old.display()
        ),
        (Idioma::Es, MigrationNotice::Copied(old)) => format!(
            "Se copiaron los perfiles de {}; el original se conserva.",
            old.display()
        ),
        (Idioma::En, MigrationNotice::BothHaveData(old)) => format!(
            "Notice: there are also profiles in {}. They were not merged or modified.",
            old.display()
        ),
        (Idioma::Es, MigrationNotice::BothHaveData(old)) => format!(
            "Aviso: también hay perfiles en {}. No se mezclaron ni se modificaron.",
            old.display()
        ),
        (Idioma::En, MigrationNotice::Untrusted(old)) => format!(
            "Notice: profiles from an older version exist in {}. They were not copied because it cannot be verified that only your account modified them. They remain there unchanged.",
            old.display()
        ),
        (Idioma::Es, MigrationNotice::Untrusted(old)) => format!(
            "Aviso: hay perfiles de una versión anterior en {}. No se copiaron porque no se puede comprobar que solo tu cuenta los haya modificado. Siguen ahí, sin cambios.",
            old.display()
        ),
        (Idioma::En, MigrationNotice::DamagedIndex(damaged)) => {
            format!("Notice: {}", archivo_danado(idioma, damaged))
        }
        (Idioma::Es, MigrationNotice::DamagedIndex(damaged)) => {
            format!("Aviso: {}", archivo_danado(idioma, damaged))
        }
    }
}

pub fn aviso_apertura_dividida(idioma: Idioma, notice: &SplitOpenNotice) -> String {
    match (idioma, notice) {
        (_, SplitOpenNotice::Damaged(damaged)) => archivo_danado(idioma, damaged),
        (Idioma::En, SplitOpenNotice::SomeDamaged(damaged)) => format!(
            "{} Only the damaged layouts were lost; the rest are still there.",
            archivo_danado(idioma, damaged)
        ),
        (Idioma::Es, SplitOpenNotice::SomeDamaged(damaged)) => format!(
            "{} Solo se perdieron los acomodos dañados; los demás siguen.",
            archivo_danado(idioma, damaged)
        ),
        (Idioma::En, SplitOpenNotice::ReadFailed(error)) => {
            format!("Could not read Split screen layouts: {}", formatear_anyhow(idioma, error))
        }
        (Idioma::Es, SplitOpenNotice::ReadFailed(error)) => {
            format!("No se pueden leer los acomodos de Vista dividida: {}", formatear_anyhow(idioma, error))
        }
    }
}

pub fn safe_store(idioma: Idioma, error: &SafeStoreError) -> String {
    match (idioma, error) {
        (Idioma::En, SafeStoreError::LockIsSymlink(p)) => format!("{} is a link", p.display()),
        (Idioma::En, SafeStoreError::LockBusy) => "another window of the app is using them".to_owned(),
        (Idioma::En, SafeStoreError::CreateDirFailed(p)) => format!("Could not create {}", p.display()),
        (Idioma::En, SafeStoreError::CheckFileFailed(p)) => format!("Could not check {}", p.display()),
        (Idioma::En, SafeStoreError::AlreadyExists(p)) => format!("{} already exists. Choose another name", p.display()),
        (Idioma::En, SafeStoreError::SaveOverSymlink(p)) => format!("Cannot save over a link: {}", p.display()),
        (Idioma::En, SafeStoreError::PrepareSaveFailed(p)) => format!("Could not prepare saving {}", p.display()),
        (Idioma::En, SafeStoreError::SaveFailed(p)) => format!("Could not save {}", p.display()),
        (Idioma::En, SafeStoreError::ReadFailed(p)) => format!("Cannot read {}", p.display()),
        (Idioma::En, SafeStoreError::MissingFileName) => "Missing file name".to_owned(),
        (Idioma::En, SafeStoreError::SetAsideFailed(p)) => format!("Could not set aside damaged file {}", p.display()),
        (Idioma::Es, other) => other.to_string(),
    }
}

pub fn split_store(idioma: Idioma, error: &SplitStoreError) -> String {
    match (idioma, error) {
        (Idioma::En, SplitStoreError::TemporarySession) => {
            "This session is temporary and it would be lost on close".to_owned()
        }
        (Idioma::En, SplitStoreError::NewerFormat) => {
            "they were saved by a newer version of TesselGG".to_owned()
        }
        (Idioma::Es, other) => other.to_string(),
    }
}

pub fn portable_mode(idioma: Idioma, error: &PortableModeError) -> String {
    match (idioma, error) {
        (Idioma::En, PortableModeError::MissingUserDataDir) => {
            "Could not find the user data folder".to_owned()
        }
        (Idioma::Es, other) => other.to_string(),
    }
}

pub fn zip_guard(idioma: Idioma, error: &ZipGuardError) -> String {
    match (idioma, error) {
        (Idioma::En, ZipGuardError::TooManySaveFiles { name, max_files }) => {
            format!("'{name}' does not fit: the bundle allows at most {max_files} save files")
        }
        (Idioma::En, ZipGuardError::EntryTooLarge { name, size, max_entry_bytes }) => {
            format!("'{name}' does not fit: it is {size} bytes and the max per file is {max_entry_bytes}")
        }
        (Idioma::En, ZipGuardError::TotalTooLarge { name, total, max_total_bytes }) => {
            format!("'{name}' does not fit: with that file the bundle totals {total} bytes and the max total is {max_total_bytes}")
        }
        (Idioma::En, ZipGuardError::TooManyEntries) => "Too many ZIP entries".to_owned(),
        (Idioma::En, ZipGuardError::OverlappingCheckFailed) => "Could not check ZIP overlaps".to_owned(),
        (Idioma::En, ZipGuardError::OverlappingEntries) => "Overlapping ZIP entries".to_owned(),
        (Idioma::En, ZipGuardError::ReadEntryNameFailed) => "Could not read ZIP entry name".to_owned(),
        (Idioma::En, ZipGuardError::SymlinkForbidden) => "Symlink forbidden in ZIP".to_owned(),
        (Idioma::En, ZipGuardError::ZipSlip(name)) => format!("Zip Slip: '{name}'"),
        (Idioma::En, ZipGuardError::InvalidPath) => "Invalid ZIP path".to_owned(),
        (Idioma::En, ZipGuardError::ZipBombBlocked) => "Zip Bomb blocked".to_owned(),
        (Idioma::En, ZipGuardError::PathEscape) => "Path escape blocked".to_owned(),
        (Idioma::En, ZipGuardError::ExtractionCapExceeded) => "Extraction limit exceeded".to_owned(),
        (Idioma::Es, other) => other.to_string(),
    }
}

pub fn migracion(idioma: Idioma, error: &MigrationError) -> String {
    match (idioma, error) {
        (Idioma::En, MigrationError::ReadDirFailed(p)) => format!("Cannot read {}", p.display()),
        (Idioma::En, MigrationError::NoParentDir) => "Profiles folder has no parent folder".to_owned(),
        (Idioma::En, MigrationError::CreateParentFailed(p)) => format!("Could not create {}", p.display()),
        (Idioma::En, MigrationError::CopyInProgress) => "Another window is copying profiles".to_owned(),
        (Idioma::En, MigrationError::LegacyNotLocalDir) => "Previous location is not a local folder".to_owned(),
        (Idioma::En, MigrationError::LegacyNotDir) => "Previous location is not a folder".to_owned(),
        (Idioma::En, MigrationError::LegacyInUse) => "Profiles in the previous location are in use; close the other window".to_owned(),
        (Idioma::En, MigrationError::PartialNotLocalDir) => "Partial copy is not a local folder".to_owned(),
        (Idioma::En, MigrationError::RemovePartialFailed) => "Could not discard interrupted copy".to_owned(),
        (Idioma::En, MigrationError::CopyFailed) => "Could not copy previous profiles".to_owned(),
        (Idioma::En, MigrationError::VerifyFailed) => "Copied previous profiles do not match the original".to_owned(),
        (Idioma::En, MigrationError::TargetNotLocalDir) => "Profiles folder is not a local folder".to_owned(),
        (Idioma::En, MigrationError::PublishFailed) => "Could not publish copied profiles".to_owned(),
        (Idioma::Es, other) => other.to_string(),
    }
}

pub fn perfil(idioma: Idioma, error: &ProfileError) -> String {
    match (idioma, error) {
        (Idioma::En, ProfileError::NewerFieldWouldBeLost(key)) => format!(
            "This PC's profile has data from a newer version of TesselGG (\"{key}\") and replacing it would erase it. You can add the bundle as new"
        ),
        (Idioma::En, ProfileError::NewerRemaps) => {
            "This profile's button map was saved by a newer version of TesselGG. It was not changed".to_owned()
        }
        (Idioma::En, ProfileError::IndexParseFailed) => "Profiles index cannot be parsed".to_owned(),
        (Idioma::En, ProfileError::IndexReadFailed) => "Cannot read profiles index".to_owned(),
        (Idioma::En, ProfileError::PrepareProfilesDirFailed) => "Could not prepare profiles folder".to_owned(),
        (Idioma::En, ProfileError::ProfilesDirNotFound) => "Profiles folder not found".to_owned(),
        (Idioma::En, ProfileError::IndexMissing) => "Profiles index is missing. Reopen profiles".to_owned(),
        (Idioma::En, ProfileError::AtLeastOneProfile) => "At least one profile must remain".to_owned(),
        (Idioma::En, ProfileError::DuplicateProfileId) => "Two profiles share the same identifier".to_owned(),
        (Idioma::En, ProfileError::DeleteCopyFailed(p)) => format!("Could not delete {}", p.display()),
        (Idioma::En, ProfileError::ProfileDataUnreadable) => "Profile data could not be read back. Nothing was saved".to_owned(),
        (Idioma::En, ProfileError::ProfileDataTooLarge) => "Profile data is too large".to_owned(),
        (Idioma::En, ProfileError::MissingProfileToml) => "Missing profile.toml".to_owned(),
        (Idioma::En, ProfileError::ProfileTomlSymlink) => "profile.toml cannot be a symlink".to_owned(),
        (Idioma::En, ProfileError::ProfileTomlTooLarge) => "profile.toml is too large".to_owned(),
        (Idioma::En, ProfileError::ProfileTomlEmpty) => "profile.toml is empty".to_owned(),
        (Idioma::En, ProfileError::ResolveProfilesDirFailed) => "Could not resolve profiles folder".to_owned(),
        (Idioma::En, ProfileError::BundleOrProfileChanged) => {
            "The bundle or this PC's profile changed since you chose it. Nothing was imported; open it again.".to_owned()
        }
        (Idioma::En, ProfileError::PrepareSavesBackupFailed) => "Could not prepare save backup".to_owned(),
        (Idioma::En, ProfileError::CompleteSavesBackupFailed) => {
            "Could not finish save backup. Profile was not imported.".to_owned()
        }
        (Idioma::En, ProfileError::IncompleteBundleMissingSave(missing)) => format!(
            "The bundle is incomplete: missing save \"{missing}\". Export it again or import it over the profile that has it."
        ),
        (Idioma::En, ProfileError::OpenBundleFailed) => "Could not open bundle".to_owned(),
        (Idioma::En, ProfileError::BundleNotFile) => "Bundle is not a file".to_owned(),
        (Idioma::En, ProfileError::BundleTooLarge) => "Bundle is too large to be a profile".to_owned(),
        (Idioma::En, ProfileError::ReadBackupsFailed) => "Cannot read backups".to_owned(),
        (Idioma::En, ProfileError::InvalidBackupName) => "Invalid backup name".to_owned(),
        (Idioma::En, ProfileError::ProfileNoLongerExists) => "Profile no longer exists".to_owned(),
        (Idioma::En, ProfileError::BackupNoLongerExists) => "Backup no longer exists".to_owned(),
        (Idioma::En, ProfileError::BackupDamaged) => "Backup is damaged".to_owned(),
        (Idioma::En, ProfileError::BackupCurrentSavesFailed) => {
            "Could not back up current saves. Nothing was restored.".to_owned()
        }
        (Idioma::En, ProfileError::ReadBackupFailed) => {
            "Could not read backup. Nothing was restored.".to_owned()
        }
        (Idioma::En, ProfileError::BackupEmpty) => "Backup contains no saves".to_owned(),
        (Idioma::En, ProfileError::InvalidProfileId) => "Invalid profile identifier".to_owned(),
        (Idioma::En, ProfileError::ReservedWindowsProfileId) => "Profile identifier reserved on Windows".to_owned(),
        (Idioma::En, ProfileError::InvalidProfileName) => "Invalid profile name".to_owned(),
        (Idioma::En, ProfileError::InvalidProfileController) => "Invalid profile controller".to_owned(),
        (Idioma::En, ProfileError::TargetNotLocalDir) => "Profile target is not a local folder".to_owned(),
        (Idioma::En, ProfileError::TargetOutsideProfilesDir) => "Target is outside the profiles folder".to_owned(),
        (Idioma::En, ProfileError::CheckTargetFailed) => "Could not check profile target".to_owned(),
        (Idioma::En, ProfileError::SavesDirNotLocal(p)) => format!("Saves folder is not local: {}", p.display()),
        (Idioma::En, ProfileError::SaveNotOrdinary(p)) => format!("Save is not a regular local file: {}", p.display()),
        (Idioma::En, ProfileError::SaveNameUnsupported(p)) => format!("Unsupported save name: {}", p.display()),
        (Idioma::En, ProfileError::ProfileNoParentDir) => "Profile has no parent folder".to_owned(),
        (Idioma::En, ProfileError::NonLocalPath(p)) => format!("Non-local path: {}", p.display()),
        (Idioma::En, ProfileError::UnexpectedFileType(p)) => format!("Unexpected file type: {}", p.display()),
        (Idioma::En, ProfileError::MissingSave(p)) => format!("Missing save: {}", p.display()),
        (Idioma::En, ProfileError::JournalInvalidBackupName) => "Journal contains an invalid backup name".to_owned(),
        (Idioma::En, ProfileError::ActiveImport) => "An import is already active".to_owned(),
        (Idioma::En, ProfileError::ActiveImportOrLockUnavailable) => {
            "An import is already active or the system does not allow locking it".to_owned()
        }
        (Idioma::En, ProfileError::InvalidRecoveredNotice) => "Invalid recovered saves notice".to_owned(),
        (Idioma::En, ProfileError::SaveNotInRecovered) => "That save is not among the recovered ones".to_owned(),
        (Idioma::En, ProfileError::InvalidRecoveredPath) => "Invalid recovered save path".to_owned(),
        (Idioma::En, ProfileError::MissingStageDirName) => "Missing staging folder name".to_owned(),
        (Idioma::En, ProfileError::InvalidProfileIndex) => "Invalid profiles index".to_owned(),
        (Idioma::En, ProfileError::IndexChangedReload) => "Profiles index changed; reload before importing".to_owned(),
        (Idioma::En, ProfileError::IndexChangedDuringImport) => "Profiles index changed during import".to_owned(),
        (Idioma::En, ProfileError::SavesChangedDuringImport) => {
            "Saves changed during import: close the game and try again".to_owned()
        }
        (Idioma::En, ProfileError::MissingTempBackupName) => "Missing temporary backup name".to_owned(),
        (Idioma::En, ProfileError::PendingImportExists) => "Another import is pending".to_owned(),
        (Idioma::En, ProfileError::MissingTempBackup) => "Missing temporary backup".to_owned(),
        (Idioma::En, ProfileError::BackupNameExists) => "A backup with that name already exists".to_owned(),
        (Idioma::En, ProfileError::ImportStoppedPendingRecovery { cause, undo }) => format!(
            "Import stopped ({}); recovery pending ({})",
            formatear_anyhow(idioma, cause),
            formatear_anyhow(idioma, undo)
        ),
        (Idioma::En, ProfileError::ImportRolledBackWithSave(kept)) => format!(
            "Profile was not imported: previous state was restored. The game saved during import and that save was kept at {}",
            kept.display()
        ),
        (Idioma::En, ProfileError::ImportRolledBack) => {
            "Profile was not imported: previous state was restored".to_owned()
        }
        (Idioma::En, ProfileError::NoConflictSpace) => "No space left to set aside conflicting data".to_owned(),
        (Idioma::En, ProfileError::MissingRecoveryPlan) => "Missing recovery plan".to_owned(),
        (Idioma::En, ProfileError::MissingRecoveryData) => "Missing recovery data".to_owned(),
        (Idioma::En, ProfileError::AmbiguousRestoreState(name)) => format!("Ambiguous state restoring {name}"),
        (Idioma::En, ProfileError::AmbiguousRestoreCopy(name)) => format!("Ambiguous copy restoring {name}"),
        (Idioma::En, ProfileError::UnexpectedState(name)) => format!("Unexpected state of {name}"),
        (Idioma::En, ProfileError::MissingPendingBackup) => "Missing pending backup to roll back".to_owned(),
        (Idioma::En, ProfileError::CommittedTargetIncomplete) => "Committed target is incomplete".to_owned(),
        (Idioma::En, ProfileError::CommittedBackupIncomplete) => "Committed backup is incomplete".to_owned(),
        (Idioma::En, ProfileError::MissingCommitReceipt) => "Missing receipt for committed import".to_owned(),
        (Idioma::Es, other) => other.to_string(),
    }
}

pub fn formatear_io(idioma: Idioma, error: &io::Error) -> String {
    if let Some(inner) = error.get_ref().and_then(|e| e.downcast_ref::<SafeStoreError>()) {
        return safe_store(idioma, inner);
    }
    error.to_string()
}

/// Traduce un `anyhow::Error` recorriendo su cadena por tipos conocidos de `tessel-core`.
pub fn formatear_anyhow(idioma: Idioma, error: &anyhow::Error) -> String {
    error
        .chain()
        .map(|cause| {
            if let Some(e) = reason_in::<ProfileError>(cause) {
                perfil(idioma, e)
            } else if let Some(e) = reason_in::<SafeStoreError>(cause) {
                safe_store(idioma, e)
            } else if let Some(e) = reason_in::<MigrationError>(cause) {
                migracion(idioma, e)
            } else if let Some(e) = reason_in::<ZipGuardError>(cause) {
                zip_guard(idioma, e)
            } else if let Some(e) = reason_in::<SplitStoreError>(cause) {
                split_store(idioma, e)
            } else if let Some(e) = reason_in::<PortableModeError>(cause) {
                portable_mode(idioma, e)
            } else if let Some(e) = cause.downcast_ref::<io::Error>() {
                formatear_io(idioma, e)
            } else {
                cause.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(": ")
}
