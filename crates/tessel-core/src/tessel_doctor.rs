#![forbid(unsafe_code)]

use crate::profiles::validate_profile_id;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorStatus {
    Ok,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorCheck {
    pub name: &'static str,
    pub status: DoctorStatus,
    pub message: &'static str,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorReport {
    pub checks: Vec<DoctorCheck>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalPathState {
    Directory,
    Missing,
    NotDirectory,
    Inaccessible,
    LinkOrReparsePoint,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPath {
    pub path: PathBuf,
    pub state: LocalPathState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileState {
    pub ids: Vec<String>,
    pub active_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigurationState {
    Valid,
    Missing,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    MacOs,
    Other,
}

/// Observations supplied by the caller. The doctor never probes the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorInput {
    pub profiles: ProfileState,
    pub local_paths: Vec<LocalPath>,
    pub free_bytes: Option<u64>,
    pub required_bytes: u64,
    pub configuration: ConfigurationState,
    pub platform: Platform,
    pub supported_platforms: Vec<Platform>,
}

pub fn diagnose(input: &DoctorInput) -> DoctorReport {
    use DoctorStatus::*;

    let ids: BTreeSet<_> = input.profiles.ids.iter().collect();
    let profiles = if ids.len() != input.profiles.ids.len()
        || ids.iter().any(|id| validate_profile_id(id).is_err())
        || input
            .profiles
            .active_id
            .as_ref()
            .is_some_and(|id| !ids.contains(id))
    {
        (Error, "Invalid profile identifiers or active profile")
    } else if input.profiles.active_id.is_none() {
        (Warning, "No active profile")
    } else {
        (Ok, "Profile identifiers and active profile are consistent")
    };

    let mut checks = vec![check("profiles", profiles)];
    if input.local_paths.is_empty() {
        checks.push(check("local_path", (Warning, "No local paths supplied")));
    }
    for local in &input.local_paths {
        let result = if !valid_local_path(&local.path) {
            (Error, "Invalid absolute local path")
        } else {
            match local.state {
                LocalPathState::Directory => (Ok, "Local directory available"),
                LocalPathState::Missing => (Warning, "Local directory missing"),
                LocalPathState::NotDirectory => (Error, "Path is not a directory"),
                LocalPathState::Inaccessible => (Error, "Local path inaccessible"),
                LocalPathState::LinkOrReparsePoint => (Error, "Linked local path"),
            }
        };
        let mut path_check = check("local_path", result);
        path_check.path = Some(local.path.clone());
        checks.push(path_check);
    }

    checks.push(check(
        "space",
        match input.free_bytes {
            Some(free) if free >= input.required_bytes => (Ok, "Sufficient free space"),
            Some(_) => (Error, "Insufficient free space"),
            None => (Warning, "Free space unknown"),
        },
    ));
    checks.push(check(
        "configuration",
        match input.configuration {
            ConfigurationState::Valid => (Ok, "Configuration valid"),
            ConfigurationState::Missing => (Warning, "Configuration missing"),
            ConfigurationState::Invalid => (Error, "Configuration invalid"),
        },
    ));
    checks.push(check(
        "platform",
        if input.supported_platforms.contains(&input.platform) {
            (Ok, "Platform supported")
        } else {
            (Error, "Platform unsupported")
        },
    ));
    DoctorReport { checks }
}

fn check(name: &'static str, (status, message): (DoctorStatus, &'static str)) -> DoctorCheck {
    DoctorCheck {
        name,
        status,
        message,
        path: None,
    }
}

pub fn valid_local_path(path: &Path) -> bool {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if !matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return false;
        }
        if path.components().any(|part| match part {
            Component::Normal(name) => name.to_str().is_none_or(|name| {
                name.ends_with(['.', ' '])
                    || name.chars().any(|c| {
                        c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*' | '/')
                    })
            }),
            _ => false,
        }) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> DoctorInput {
        DoctorInput {
            profiles: ProfileState {
                ids: vec!["p1".into()],
                active_id: Some("p1".into()),
            },
            local_paths: vec![LocalPath {
                path: if cfg!(windows) {
                    "C:/synthetic/nonexistent"
                } else {
                    "/synthetic/nonexistent"
                }
                .into(),
                state: LocalPathState::Directory,
            }],
            free_bytes: Some(100),
            required_bytes: 100,
            configuration: ConfigurationState::Valid,
            platform: Platform::Windows,
            supported_platforms: vec![Platform::Windows],
        }
    }

    #[test]
    fn healthy_synthetic_observations_are_deterministic() {
        let input = input();
        let original = input.clone();
        let report = diagnose(&input);
        assert_eq!(report, diagnose(&input));
        assert_eq!(input, original);
        assert_eq!(report.checks.len(), 5);
        assert!(report.checks.iter().all(|c| c.status == DoctorStatus::Ok));
    }

    #[test]
    fn missing_observations_warn() {
        let mut input = input();
        input.profiles.active_id = None;
        input.local_paths.clear();
        input.free_bytes = None;
        input.configuration = ConfigurationState::Missing;
        assert!(
            diagnose(&input).checks[..4]
                .iter()
                .all(|c| c.status == DoctorStatus::Warning)
        );
    }

    #[test]
    fn rejects_inconsistent_profiles() {
        for profiles in [
            ProfileState {
                ids: vec!["p1".into(), "p1".into()],
                active_id: None,
            },
            ProfileState {
                ids: vec![" ".into()],
                active_id: None,
            },
            ProfileState {
                ids: vec!["p1".into()],
                active_id: Some("unknown".into()),
            },
        ] {
            let mut input = input();
            input.profiles = profiles;
            assert_eq!(diagnose(&input).checks[0].status, DoctorStatus::Error);
        }
    }

    #[test]
    fn rejects_identifiers_that_profile_operations_reject() {
        let mut invalid = vec!["../escape".to_string(), "Uppercase".into(), "a".repeat(65)];
        if cfg!(windows) {
            invalid.push("con".into());
        }
        for id in invalid {
            let mut input = input();
            input.profiles = ProfileState {
                ids: vec![id.clone()],
                active_id: Some(id.clone()),
            };
            assert_eq!(
                diagnose(&input).checks[0].status,
                DoctorStatus::Error,
                "{id}"
            );
        }
    }

    #[test]
    fn rejects_invalid_paths_and_reports_each_observation() {
        let mut input = input();
        let absolute = input.local_paths[0].path.clone();
        input.local_paths = vec![
            LocalPath {
                path: "relative".into(),
                state: LocalPathState::Directory,
            },
            LocalPath {
                path: absolute.join("../escape"),
                state: LocalPathState::Directory,
            },
        ];
        for state in [
            LocalPathState::Missing,
            LocalPathState::NotDirectory,
            LocalPathState::Inaccessible,
            LocalPathState::LinkOrReparsePoint,
        ] {
            input.local_paths.push(LocalPath {
                path: absolute.clone(),
                state,
            });
        }
        let statuses: Vec<_> = diagnose(&input).checks[1..7]
            .iter()
            .map(|c| c.status)
            .collect();
        use DoctorStatus::*;
        assert_eq!(statuses, [Error, Error, Warning, Error, Error, Error]);
    }

    #[test]
    fn insufficient_space_invalid_configuration_and_unsupported_platform_fail() {
        let mut input = input();
        input.free_bytes = Some(99);
        input.configuration = ConfigurationState::Invalid;
        input.platform = Platform::Other;
        assert!(
            diagnose(&input).checks[2..]
                .iter()
                .all(|c| c.status == DoctorStatus::Error)
        );
    }

    #[cfg(windows)]
    #[test]
    fn rejects_nonlocal_and_ambiguous_windows_paths() {
        let mut input = input();
        for path in [
            r"\\server\share",
            r"\\.\C:\data",
            r"C:\data:stream",
            r"C:\data. ",
        ] {
            input.local_paths[0].path = path.into();
            let report = diagnose(&input);
            assert_eq!(report.checks[1].status, DoctorStatus::Error);
            assert_eq!(report.checks[1].path.as_deref(), Some(Path::new(path)));
        }
    }
}
