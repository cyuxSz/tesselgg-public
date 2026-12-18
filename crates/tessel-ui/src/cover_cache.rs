#![forbid(unsafe_code)]
use anyhow::Result;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use tokio::sync::mpsc;

pub const DEFAULT_MAX_GPU_COVERS: usize = 56;
pub struct DecodedThumb { pub key: String, pub size: [usize; 2], pub rgba: Vec<u8> }

pub fn build_thumbnail_on_disk(src: &Path, cache_dir: &Path, key: &str) -> Result<PathBuf> {
    use image::{ImageFormat, ImageReader, Limits};
    std::fs::create_dir_all(cache_dir)?;
    let dest = cache_dir.join(format!("{key}.webp"));
    if dest.exists() { return Ok(dest); }
    let mut lim = Limits::default(); lim.max_image_width = Some(4096); lim.max_image_height = Some(4096); lim.max_alloc = Some(64 * 1024 * 1024);
    let mut r = ImageReader::open(src)?.with_guessed_format()?; r.limits(lim);
    r.decode()?.resize_to_fill(300, 450, image::imageops::FilterType::Triangle).save_with_format(&dest, ImageFormat::WebP)?;
    Ok(dest)
}

pub struct CoverTextureCache {
    max_entries: usize, textures: HashMap<String, egui::TextureHandle>, lru: VecDeque<String>,
    pending: HashSet<String>, req_tx: mpsc::Sender<(String, PathBuf)>, ready_rx: mpsc::Receiver<DecodedThumb>,
}
impl CoverTextureCache {
    pub fn new(cache_dir: PathBuf, max_entries: usize, rt: &tokio::runtime::Handle, ctx: egui::Context) -> Self {
        let (req_tx, mut req_rx) = mpsc::channel::<(String, PathBuf)>(128);
        let (ready_tx, ready_rx) = mpsc::channel::<DecodedThumb>(64);
        rt.spawn(async move {
            while let Some((key, src)) = req_rx.recv().await {
                let (cd, kc) = (cache_dir.clone(), key.clone());
                if let Ok(Ok(t)) = tokio::task::spawn_blocking(move || -> Result<DecodedThumb> {
                    let tp = build_thumbnail_on_disk(&src, &cd, &kc)?;
                    let rgba = image::ImageReader::open(&tp)?.with_guessed_format()?.decode()?.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    Ok(DecodedThumb { key: kc, size: [w as usize, h as usize], rgba: rgba.into_raw() })
                }).await { let _ = ready_tx.send(t).await; ctx.request_repaint(); }
            }
        });
        Self { max_entries: max_entries.max(8), textures: HashMap::new(), lru: VecDeque::new(), pending: HashSet::new(), req_tx, ready_rx }
    }
    pub fn poll_uploads(&mut self, ctx: &egui::Context) {
        while let Ok(t) = self.ready_rx.try_recv() {
            self.pending.remove(&t.key);
            let h = ctx.load_texture(format!("cover::{}", t.key), egui::ColorImage::from_rgba_unmultiplied(t.size, &t.rgba), egui::TextureOptions::LINEAR);
            self.lru.retain(|k| k != &t.key); self.lru.push_back(t.key.clone()); self.textures.insert(t.key, h);
            while self.textures.len() > self.max_entries { if let Some(old) = self.lru.pop_front() { self.textures.remove(&old); ctx.forget_image(&format!("cover::{old}")); } }
        }
    }
    pub fn get_or_request(&mut self, key: &str, src: &Path) -> Option<egui::TextureId> {
        if let Some(t) = self.textures.get(key) { let id = t.id(); self.lru.retain(|k| k != key); self.lru.push_back(key.into()); return Some(id); }
        if self.pending.insert(key.into()) { let _ = self.req_tx.try_send((key.into(), src.to_path_buf())); }
        None
    }
    pub fn trim_for_active_game(&mut self, ctx: &egui::Context) {
        for k in self.textures.keys() { ctx.forget_image(&format!("cover::{k}")); }
        self.textures.clear(); self.lru.clear(); self.pending.clear();
    }
}
