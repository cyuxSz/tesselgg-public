#![forbid(unsafe_code)]

use std::{
    collections::HashSet,
    io::Write,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Mutex, OnceLock,
    },
    time::Instant,
};

static PROCESS_START: OnceLock<Instant> = OnceLock::new();
static PERF_ENABLED: OnceLock<bool> = OnceLock::new();

static INIT_LOGGED: AtomicBool = AtomicBool::new(false);
static WINDOW_VISIBLE_DONE: AtomicBool = AtomicBool::new(false);
static FIRST_FRAME_DONE: AtomicBool = AtomicBool::new(false);
static CATALOG_READY_DONE: AtomicBool = AtomicBool::new(false);
static COVERS_VISIBLE_DONE: AtomicBool = AtomicBool::new(false);
static SUMMARY_DONE: AtomicBool = AtomicBool::new(false);

static WINDOW_VISIBLE_US: AtomicU64 = AtomicU64::new(0);
static FIRST_FRAME_US: AtomicU64 = AtomicU64::new(0);
static CATALOG_READY_US: AtomicU64 = AtomicU64::new(0);
static COVERS_VISIBLE_US: AtomicU64 = AtomicU64::new(0);

static RASTER_DISK_HITS: AtomicUsize = AtomicUsize::new(0);
static RASTER_RESVG_RENDERS: AtomicUsize = AtomicUsize::new(0);

struct VisibleCoverTracker {
    expected: HashSet<String>,
    ready: HashSet<String>,
}

static VISIBLE_COVERS: OnceLock<Mutex<VisibleCoverTracker>> = OnceLock::new();

fn tracker() -> &'static Mutex<VisibleCoverTracker> {
    VISIBLE_COVERS.get_or_init(|| {
        Mutex::new(VisibleCoverTracker {
            expected: HashSet::new(),
            ready: HashSet::new(),
        })
    })
}

pub fn is_enabled() -> bool {
    *PERF_ENABLED.get_or_init(|| {
        std::env::var("TESSEL_PERF")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
    })
}

fn start_instant() -> Instant {
    *PROCESS_START.get_or_init(Instant::now)
}

fn elapsed_us() -> u64 {
    start_instant().elapsed().as_micros() as u64
}

fn emit_line(line: &str) {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{line}");
    let _ = err.flush();
}

/// Debe llamarse lo antes posible en `main()` o `run_app()`.
pub fn init_process_start() {
    let _ = start_instant();
    if is_enabled()
        && INIT_LOGGED
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    {
        emit_line("[TESSEL_PERF] inicio_proceso=0.0ms");
    }
}

pub fn mark_window_visible() {
    if WINDOW_VISIBLE_DONE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let us = elapsed_us();
        WINDOW_VISIBLE_US.store(us, Ordering::Release);
        if is_enabled() {
            emit_line(&format!(
                "[TESSEL_PERF] ventana_visible={:.1}ms",
                us as f64 / 1000.0
            ));
        }
        maybe_emit_summary();
    }
}

pub fn mark_first_frame() {
    if FIRST_FRAME_DONE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let us = elapsed_us();
        FIRST_FRAME_US.store(us, Ordering::Release);
        if is_enabled() {
            emit_line(&format!(
                "[TESSEL_PERF] primer_frame={:.1}ms",
                us as f64 / 1000.0
            ));
        }
        maybe_emit_summary();
    }
}

pub fn mark_catalog_ready(games_count: usize) {
    if CATALOG_READY_DONE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let us = elapsed_us();
        CATALOG_READY_US.store(us, Ordering::Release);
        if is_enabled() {
            emit_line(&format!(
                "[TESSEL_PERF] catalogo_listo={:.1}ms games={games_count}",
                us as f64 / 1000.0
            ));
        }
        maybe_emit_summary();
    }
}

pub fn record_raster_hit(from_disk: bool) {
    if from_disk {
        RASTER_DISK_HITS.fetch_add(1, Ordering::Relaxed);
    } else {
        RASTER_RESVG_RENDERS.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn register_visible_cover_keys(keys: impl IntoIterator<Item = String>) {
    if let Ok(mut guard) = tracker().lock() {
        for key in keys {
            guard.expected.insert(key);
        }
        if !guard.expected.is_empty() && guard.expected.is_subset(&guard.ready) {
            drop(guard);
            mark_visible_covers_ready();
        }
    }
}

pub fn mark_cover_key_ready(key: &str) {
    if COVERS_VISIBLE_DONE.load(Ordering::Acquire) {
        return;
    }
    let all_ready = if let Ok(mut guard) = tracker().lock() {
        guard.ready.insert(key.to_owned());
        !guard.expected.is_empty() && guard.expected.is_subset(&guard.ready)
    } else {
        false
    };
    if all_ready {
        mark_visible_covers_ready();
    }
}

pub fn mark_visible_covers_ready() {
    if COVERS_VISIBLE_DONE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let us = elapsed_us();
        COVERS_VISIBLE_US.store(us, Ordering::Release);
        if is_enabled() {
            let disk = RASTER_DISK_HITS.load(Ordering::Relaxed);
            let resvg = RASTER_RESVG_RENDERS.load(Ordering::Relaxed);
            emit_line(&format!(
                "[TESSEL_PERF] portadas_visibles={:.1}ms disk_hits={disk} resvg_renders={resvg}",
                us as f64 / 1000.0
            ));
        }
        maybe_emit_summary();
    }
}

/// Con `TESSEL_PERF`, cada tanto cuenta lo que pesan las imágenes guardadas.
pub fn watch_memory(cx: &mut gpui_kit::App) {
    if !is_enabled() {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let mb = |bytes: usize| bytes as f64 / 1_048_576.;
            emit_line(&format!(
                "[TESSEL_PERF] memoria {} ambiente={:.1}MB tesos={:.1}MB",
                crate::views::artwork::memory_report(),
                mb(crate::ambientes::imagenes::bytes()),
                mb(crate::teso::imagenes::bytes()),
            ));
        }
    })
    .detach();
}

fn maybe_emit_summary() {
    if !is_enabled() {
        return;
    }
    if WINDOW_VISIBLE_DONE.load(Ordering::Acquire)
        && FIRST_FRAME_DONE.load(Ordering::Acquire)
        && CATALOG_READY_DONE.load(Ordering::Acquire)
        && COVERS_VISIBLE_DONE.load(Ordering::Acquire)
        && SUMMARY_DONE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    {
        let win = WINDOW_VISIBLE_US.load(Ordering::Acquire) as f64 / 1000.0;
        let frame = FIRST_FRAME_US.load(Ordering::Acquire) as f64 / 1000.0;
        let cat = CATALOG_READY_US.load(Ordering::Acquire) as f64 / 1000.0;
        let cov = COVERS_VISIBLE_US.load(Ordering::Acquire) as f64 / 1000.0;
        let disk = RASTER_DISK_HITS.load(Ordering::Relaxed);
        let resvg = RASTER_RESVG_RENDERS.load(Ordering::Relaxed);
        emit_line(&format!(
            "[TESSEL_PERF] resumen proceso=0.0ms ventana_visible={win:.1}ms primer_frame={frame:.1}ms catalogo_listo={cat:.1}ms portadas_visibles={cov:.1}ms disk_hits={disk} resvg_renders={resvg}"
        ));
    }
}
