#![forbid(unsafe_code)]
pub const MIN_SUNSHINE_VERSION: (u32, u32, u32) = (2026, 906, 222525);
pub const MIN_TAILSCALE_VERSION: (u32, u32, u32) = (1, 106, 3);
pub fn parse_semver_triple(raw: &str) -> Option<(u32, u32, u32)> {
    let core = raw.trim().trim_start_matches(['v', 'V']).split(['-', '+', ' ']).next()?;
    let mut parts = core.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next().unwrap_or("0").parse().ok()?))
}
pub fn is_sunshine_version_safe(v: &str) -> bool { parse_semver_triple(v).map(|t| t >= MIN_SUNSHINE_VERSION).unwrap_or(false) }
pub fn is_tailscale_version_safe(v: &str) -> bool { parse_semver_triple(v).map(|t| t >= MIN_TAILSCALE_VERSION).unwrap_or(false) }
