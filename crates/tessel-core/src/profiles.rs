#![forbid(unsafe_code)]
use crate::delta_sync::{compute_save_delta, create_rollback_snapshot, load_baseline_manifest, save_baseline_manifest, scan_saves_manifest, write_delta_bundle};
use crate::zip_guard::{extract_archive_safely, ZipExtractPolicy};
use anyhow::{bail, Context, Result};
use image::{ImageReader, Limits};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerProfile { pub id: String, pub nickname: String, pub avatar_rgb: [u8; 3], pub steam_id: u64, pub preferred_controller: String, pub swap_nintendo_abxy: bool }
impl PlayerProfile {
    pub fn new(nick: impl Into<String>, seed: u64) -> Self {
        let nickname = nick.into();
        let id: String = nickname.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let pal = [[0, 113, 227], [48, 209, 88], [255, 159, 10], [191, 90, 242]];
        Self { id, nickname, avatar_rgb: pal[(seed as usize) % 4], steam_id: 76561197960287930u64 + seed * 17, preferred_controller: "Xbox".into(), swap_nintendo_abxy: true }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProfileStore { #[serde(default)] pub profiles: Vec<PlayerProfile> }
impl ProfileStore {
    pub fn load(dir: &Path) -> Self {
        let mut s = fs::read_to_string(dir.join("profiles.toml")).ok().and_then(|r| toml::from_str(&r).ok()).unwrap_or_default();
        if s.profiles.is_empty() { s.profiles.push(PlayerProfile::new("Host (P1)", 0)); s.profiles.push(PlayerProfile::new("Invitado (P2)", 1)); }
        s
    }
    pub fn save(&self, dir: &Path) -> Result<()> { fs::create_dir_all(dir)?; fs::write(dir.join("profiles.toml"), toml::to_string_pretty(self)?)?; Ok(()) }
    pub fn upsert(&mut self, p: PlayerProfile) { if let Some(e) = self.profiles.iter_mut().find(|x| x.id == p.id) { *e = p; } else { self.profiles.push(p); } }
}

pub fn decode_safe_profile_image_rgba(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let mut lim = Limits::default(); lim.max_image_width = Some(4096); lim.max_image_height = Some(4096); lim.max_alloc = Some(128 * 1024 * 1024);
    let mut r = ImageReader::open(path)?.with_guessed_format()?; r.limits(lim);
    let rgba = r.decode()?.to_rgba8(); let (w, h) = rgba.dimensions(); Ok((w, h, rgba.into_raw()))
}

pub fn export_tesselprofile_delta(profiles_dir: &Path, profile: &PlayerProfile, out: &Path) -> Result<usize> {
    let pdir = profiles_dir.join(&profile.id);
    let cur = scan_saves_manifest(&profile.id, &pdir.join("saves"))?;
    let base = load_baseline_manifest(&pdir);
    let delta = compute_save_delta(&cur, &base);
    let n = write_delta_bundle(&pdir, &toml::to_string_pretty(profile)?, &cur, &delta, base.files.is_empty(), out)?;
    let _ = save_baseline_manifest(&pdir, &cur);
    Ok(n)
}

pub fn import_tesselprofile_safe(profiles_dir: &Path, bundle: &Path, store: &mut ProfileStore) -> Result<PlayerProfile> {
    let mut archive = ZipArchive::new(File::open(bundle)?)?;
    let mut raw = String::new();
    { archive.by_name("profile.toml").context("Falta profile.toml")?.take(64 * 1024).read_to_string(&mut raw)?; }
    if raw.is_empty() { bail!("profile.toml vacío"); }
    let profile: PlayerProfile = toml::from_str(&raw)?;
    let tdir = profiles_dir.join(&profile.id);
    let _ = create_rollback_snapshot(&tdir);
    let _ = extract_archive_safely(&mut archive, &tdir, ZipExtractPolicy::PROFILE_STRICT)?;
    if let Ok(m) = scan_saves_manifest(&profile.id, &tdir.join("saves")) { let _ = save_baseline_manifest(&tdir, &m); }
    store.upsert(profile.clone()); store.save(profiles_dir)?; Ok(profile)
}
