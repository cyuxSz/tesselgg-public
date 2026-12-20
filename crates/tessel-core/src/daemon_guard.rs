#![forbid(unsafe_code)]

pub const MIN_SUNSHINE_VERSION: (u32, u32, u32) = (2026, 906, 222525);
pub const MIN_TAILSCALE_VERSION: (u32, u32, u32) = (1, 106, 3);

/// Comparison with a supported release floor, not a vulnerability verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionMinimumStatus {
    MeetsMinimum,
    BelowMinimum,
    Prerelease,
    Invalid,
}

type VersionTriple = (u32, u32, u32);

/// Parse a stable version token. Keep accepting a missing patch as zero and
/// decimal calendar versions. Valid build metadata does not affect the result.
pub fn parse_semver_triple(raw: &str) -> Option<(u32, u32, u32)> {
    let (version, prerelease) = parse_version_token(raw)?;
    (!prerelease).then_some(version)
}

fn parse_version_token(raw: &str) -> Option<(VersionTriple, bool)> {
    let raw = raw.trim();
    let raw = raw.strip_prefix(['v', 'V']).unwrap_or(raw);
    let release = match raw.split_once('+') {
        Some((release, build)) if valid_identifiers(build, false) => release,
        Some(_) => return None,
        None => raw,
    };
    let (core, prerelease) = match release.split_once('-') {
        Some((core, tag)) if valid_identifiers(tag, true) => (core, true),
        Some(_) => return None,
        None => (release, false),
    };

    let mut parts = core.split('.');
    let version = (
        decimal(parts.next()?)?,
        decimal(parts.next()?)?,
        decimal(parts.next().unwrap_or("0"))?,
    );
    if parts.next().is_some() {
        return None;
    }
    Some((version, prerelease))
}

fn decimal(part: &str) -> Option<u32> {
    if part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

fn valid_identifiers(value: &str, prerelease: bool) -> bool {
    value.split('.').all(|part| {
        !part.is_empty()
            && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            && !(prerelease
                && part.len() > 1
                && part.starts_with('0')
                && part.bytes().all(|c| c.is_ascii_digit()))
    })
}

fn minimum_status(raw: &str, minimum: VersionTriple) -> VersionMinimumStatus {
    use VersionMinimumStatus::*;
    match parse_version_token(raw) {
        None => Invalid,
        Some((_, true)) => Prerelease,
        Some((version, false)) if version >= minimum => MeetsMinimum,
        Some((_, false)) => BelowMinimum,
    }
}

pub fn sunshine_version_status(raw: &str) -> VersionMinimumStatus {
    minimum_status(raw, MIN_SUNSHINE_VERSION)
}

pub fn tailscale_version_status(raw: &str) -> VersionMinimumStatus {
    minimum_status(raw, MIN_TAILSCALE_VERSION)
}

/// Compatibility gate only: a version string cannot prove that a binary is safe.
pub fn is_sunshine_version_safe(v: &str) -> bool {
    sunshine_version_status(v) == VersionMinimumStatus::MeetsMinimum
}

/// Compatibility gate only: a version string cannot prove that a binary is safe.
pub fn is_tailscale_version_safe(v: &str) -> bool {
    tailscale_version_status(v) == VersionMinimumStatus::MeetsMinimum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_releases_compare_numerically_at_the_existing_floors() {
        use VersionMinimumStatus::{BelowMinimum, MeetsMinimum};

        assert_eq!(sunshine_version_status("v2026.906.222524"), BelowMinimum);
        assert_eq!(sunshine_version_status("v2026.906.222525"), MeetsMinimum);
        assert_eq!(sunshine_version_status(" 2026.907.000001 "), MeetsMinimum);
        assert_eq!(tailscale_version_status("1.106"), BelowMinimum);
        assert_eq!(tailscale_version_status("1.106.2"), BelowMinimum);
        assert_eq!(tailscale_version_status("1.106.3"), MeetsMinimum);
        assert_eq!(tailscale_version_status("V1.106.3+packager.001"), MeetsMinimum);
        assert!(is_tailscale_version_safe("1.106.10"));
    }

    #[test]
    fn genuine_prereleases_never_pass_even_above_the_floor() {
        for version in ["1.106.3-rc.1", "v1.107.0-beta.1+linux.001"] {
            assert_eq!(tailscale_version_status(version), VersionMinimumStatus::Prerelease);
            assert!(!is_tailscale_version_safe(version));
            assert_eq!(parse_semver_triple(version), None);
        }
        let sunshine = "v2026.1001.223001-preview.3";
        assert_eq!(sunshine_version_status(sunshine), VersionMinimumStatus::Prerelease);
        assert!(!is_sunshine_version_safe(sunshine));
    }

    #[test]
    fn invalid_tokens_are_distinct_from_prereleases() {
        for version in [
            "", "1", "1.106.", "1.106.3.0", "1.106.3 unknown", "vv1.106.3",
            "1.106.3-", "1.106.3-rc..1", "1.106.3-rc.01", "1.106.3+",
            "1.106.3+wrong+metadata", "1.106.3+ética", "4294967296.106.3",
        ] {
            assert_eq!(tailscale_version_status(version), VersionMinimumStatus::Invalid, "{version:?}");
            assert!(!is_tailscale_version_safe(version), "{version:?}");
        }
    }
}
