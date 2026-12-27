//! El diagnóstico no abre los almacenes normales: al abrirlos pueden reparar archivos.

use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use gpui_kit::{prelude::FluentBuilder, *};
use tessel_core::{
    hardware::{self, Memory},
    profiles::PlayerProfile,
    store_paths,
    tessel_doctor::{
        ConfigurationState, DoctorInput, DoctorStatus, LocalPath, LocalPathState, Platform,
        ProfileState, diagnose, valid_local_path,
    },
};

use super::SectionsView;
use crate::{
    idioma::{Idioma, Par, secciones as i18n},
    settings,
    state::{AppStores, ControllerStore, SessionStore},
    views::split_editor::connected_screens,
};

#[derive(Default)]
pub(super) struct Doctor {
    data: Option<PathBuf>,
    pads: Option<(Entity<SessionStore>, Entity<ControllerStore>)>,
    rows: Option<Vec<Row>>,
    checking: bool,
}

struct Row {
    title: Par,
    status: DoctorStatus,
    text: [String; 2],
}

impl Row {
    fn new(title: Par, status: DoctorStatus, detail: impl Fn(Idioma) -> String) -> Self {
        Self { title, status, text: Idioma::ALL.map(detail) }
    }

    fn message(title: Par, status: DoctorStatus, message: Par) -> Self {
        Self::new(title, status, |i| message.get(i).to_owned())
    }

    fn reading(title: Par, value: Option<impl Fn(Idioma) -> String>) -> Self {
        match value {
            Some(show) => Self::new(title, DoctorStatus::Ok, show),
            None => Self::message(title, DoctorStatus::Warning, i18n::DOC_SIN_DATO),
        }
    }
}

fn directory(path: &Path) -> LocalPathState {
    use LocalPathState::*;
    if !valid_local_path(path) || store_paths::is_network_path(path) {
        return Inaccessible;
    }
    // Se comprueba cada componente antes de bajar al siguiente.
    let mut current = PathBuf::new();
    for part in path.components() {
        current.push(part);
        if !matches!(part, std::path::Component::Normal(_)) {
            continue;
        }
        let meta = match fs::symlink_metadata(&current) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Missing,
            Err(_) => return Inaccessible,
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return LinkOrReparsePoint;
            }
        }
        if meta.is_symlink() {
            return LinkOrReparsePoint;
        }
        if !meta.is_dir() {
            return NotDirectory;
        }
    }
    Directory
}

fn read_file(root: &Path, name: &str) -> io::Result<Vec<u8>> {
    let file = store_paths::open_inside(root, Path::new(name))?;
    // Un archivo dañado no debe agotar la memoria.
    const MAX: u64 = 16 << 20;
    let mut bytes = Vec::new();
    file.take(MAX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn profiles(root: &Path) -> io::Result<ProfileState> {
    #[derive(serde::Deserialize)]
    struct Index {
        profiles: Vec<PlayerProfile>,
        activo: Option<String>,
    }

    let bytes = read_file(root, "profiles/profiles.toml")?;
    let text = std::str::from_utf8(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
    let index: Index = toml::from_str(text).map_err(|_| io::ErrorKind::InvalidData)?;
    Ok(ProfileState {
        ids: index.profiles.into_iter().map(|profile| profile.id).collect(),
        active_id: index.activo,
    })
}

#[cfg(unix)]
fn free_bytes(path: &Path) -> Option<u64> {
    let stats = rustix::fs::statvfs(path).ok()?;
    (stats.f_bavail as u64).checked_mul(stats.f_frsize as u64)
}

#[cfg(windows)]
use tessel_win32_ffi::resources::free_bytes;

fn storage(data: Option<&Path>) -> Vec<Row> {
    use DoctorStatus::{Error, Ok as Healthy, Warning};
    let local_paths: Vec<_> = data.into_iter()
        .flat_map(|root| [root.to_owned(), root.join("profiles")])
        .map(|path| LocalPath { state: directory(&path), path })
        .collect();
    let root = data.filter(|_| local_paths[0].state == LocalPathState::Directory);
    let index = root.filter(|_| local_paths[1].state == LocalPathState::Directory).map(profiles);
    let failure = match &index {
        Some(Ok(_)) => None,
        Some(Err(e)) if e.kind() == io::ErrorKind::NotFound => Some((Warning, i18n::DOC_SIN_INDICE)),
        Some(Err(_)) => Some((Error, i18n::DOC_INDICE)),
        None => Some((Warning, i18n::DOC_SIN_DATO)),
    };
    let configuration = match root.map(|dir| read_file(dir, settings::SETTINGS_FILE)) {
        Some(Ok(bytes)) if settings::valid_settings(&bytes) => ConfigurationState::Valid,
        Some(Err(e)) if e.kind() == io::ErrorKind::NotFound => ConfigurationState::Missing,
        _ => ConfigurationState::Invalid,
    };
    let input = DoctorInput {
        profiles: index.and_then(|result| result.ok()).unwrap_or(ProfileState { ids: Vec::new(), active_id: None }),
        local_paths,
        configuration,
        free_bytes: root.and_then(free_bytes),
        required_bytes: 1 << 30,
        platform: match std::env::consts::OS {
            "windows" => Platform::Windows,
            "linux" => Platform::Linux,
            "macos" => Platform::MacOs,
            _ => Platform::Other,
        },
        supported_platforms: vec![Platform::Windows],
    };
    let mut rows = Vec::new();
    for check in diagnose(&input).checks {
        let status = check.status;
        let row = match check.name {
            "profiles" => {
                let (status, detail) = failure.unwrap_or((status, match status {
                    Healthy => i18n::DOC_PERFILES_OK,
                    Warning => i18n::DOC_SIN_ACTIVO,
                    Error => i18n::DOC_PERFILES_INVALIDOS,
                }));
                Row::message(i18n::DOC_PERFILES, status, detail)
            }
            "local_path" => {
                let path = input.local_paths.iter().find(|p| Some(&p.path) == check.path.as_ref());
                Row::new(i18n::DOC_DATOS, status, |i| {
                    let Some(local) = path else { return i18n::DOC_SIN_DATO.get(i).to_owned() };
                    let message = match local.state {
                        LocalPathState::Directory => i18n::DOC_CARPETA,
                        LocalPathState::Missing => i18n::DOC_FALTA,
                        LocalPathState::NotDirectory => i18n::DOC_NO_CARPETA,
                        LocalPathState::Inaccessible => i18n::DOC_ACCESO,
                        LocalPathState::LinkOrReparsePoint => i18n::DOC_ENLACE,
                    };
                    format!("{} · {}", message.get(i), local.path.display())
                })
            }
            "space" => Row::new(i18n::DOC_ESPACIO, status, |i| match input.free_bytes {
                Some(bytes) => i18n::espacio(i, bytes, input.required_bytes),
                None => i18n::DOC_SIN_DATO.get(i).to_owned(),
            }),
            "configuration" if root.is_none() => Row::message(i18n::DOC_AJUSTES, Warning, i18n::DOC_SIN_DATO),
            // Los ajustes se guardan al cambiar el primero: en una instalación nueva no hay archivo.
            "configuration" if configuration == ConfigurationState::Missing => Row::message(i18n::DOC_AJUSTES, Healthy, i18n::DOC_AUSENTES),
            "configuration" => Row::message(i18n::DOC_AJUSTES, status, match configuration {
                ConfigurationState::Valid => i18n::DOC_VALIDOS,
                ConfigurationState::Missing => i18n::DOC_AUSENTES,
                ConfigurationState::Invalid => i18n::DOC_INVALIDOS,
            }),
            "platform" => Row::message(i18n::DOC_PLATAFORMA, status,
                if status == Healthy { i18n::DOC_COMPATIBLE } else { i18n::DOC_NO_COMPATIBLE }),
            _ => continue,
        };
        rows.push(row);
    }
    rows
}

fn equipment(memory: Memory, screens: Option<usize>, pads: Option<usize>) -> [Row; 4] {
    [
        Row::reading(i18n::DOC_RAM, memory.ram.map(|(total, free)| {
            move |i| i18n::capacidad(i, total, Some(free))
        })),
        Row::reading(i18n::DOC_VRAM, memory.dedicated_vram.map(|total| {
            move |i| i18n::capacidad(i, total, None)
        })),
        Row::reading(i18n::DOC_PANTALLAS, screens.map(|n| move |_| n.to_string())),
        Row::reading(i18n::DOC_MANDOS, pads.map(|n| move |_| n.to_string())),
    ]
}

impl SectionsView {
    pub(in crate::views) fn connect_doctor(&mut self, stores: &AppStores) {
        self.doctor.data = stores.split_dir.clone();
        self.doctor.pads = Some((stores.session.clone(), stores.controller.clone()));
    }

    fn check_doctor(&mut self, cx: &mut Context<Self>) {
        self.inspect(cx, || (hardware::memory(), connected_screens().map(|list| list.len())));
    }

    fn inspect(&mut self, cx: &mut Context<Self>, probe: fn() -> (Memory, Option<usize>)) {
        if self.demo || self.doctor.checking {
            return;
        }
        self.doctor.checking = true;
        let data = self.doctor.data.clone();
        let pads = self.doctor.pads.as_ref().and_then(|(session, controller)| {
            let reader = controller.read(cx);
            (reader.reading() && reader.reader.is_some() && !reader.unavailable)
                .then(|| session.read(cx).pads.iter().flatten().count())
        });
        let task = cx.background_executor().spawn(async move {
            let mut rows = storage(data.as_deref());
            let (memory, screens) = probe();
            rows.extend(equipment(memory, screens, pads));
            rows
        });
        cx.spawn(async move |this, cx| {
            let rows = task.await;
            let _ = this.update(cx, |this, cx| {
                this.doctor.rows = Some(rows);
                this.doctor.checking = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_local_doctor(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        if self.doctor.rows.is_none() {
            self.check_doctor(cx);
        }
        let p = self.palette;
        let i = self.idioma;
        let header = div().flex().items_center().flex_wrap().justify_between().gap(px(12.))
            .child(self.heading(i18n::DOCTOR_TITULO.get(i), i18n::DOC_LOCAL.get(i)))
            .when(self.doctor.checking, |el| el.child(self.texto(i18n::DOC_LEYENDO.get(i), p.ink_muted)))
            .when(!self.doctor.checking, |el| el.child(
                self.boton_si(true, "doctor-check", i18n::DOC_REVISAR.get(i), true, cx, |this, cx| {
                    this.check_doctor(cx);
                    cx.notify();
                })
            ));
        let rows = self.doctor.rows.iter().flatten().map(|row| {
            let (label, color) = match row.status {
                DoctorStatus::Ok => (i18n::DOC_SEV_CORRECTO, p.ok),
                DoctorStatus::Warning => (i18n::DOC_SEV_ATENCION, p.warn),
                DoctorStatus::Error => (i18n::DOC_SEV_CRITICO, p.danger),
            };
            self.tarjeta().child(
                div().flex().items_center().flex_wrap().gap(px(8.))
                    .child(self.titulo(row.title.get(i), 14.))
                    .child(self.pill(label.get(i), color))
            ).child(self.texto(row.text[usize::from(i == Idioma::Es)].clone(), p.ink))
        });
        self.page("doctor-page").child(
            div().flex().flex_col().w_full().max_w(px(900.)).gap(px(10.)).child(header).children(rows)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn missing_readings_never_become_numbers() {
        for row in equipment(Memory::default(), None, None) {
            assert_eq!(row.status, DoctorStatus::Warning);
            assert!(row.text.iter().all(|s| !s.contains(|c: char| c.is_ascii_digit())));
        }
        let memory = Memory { ram: Some((3 << 30, 0)), dedicated_vram: Some(1 << 30) };
        let [ram, vram, screens, pads] = equipment(memory, Some(2), Some(0));
        assert!(ram.text.iter().all(|s| s.contains("3.0 GB") && s.contains("0.0 GB")));
        assert!(vram.text.iter().all(|s| s == "1.0 GB"));
        assert_eq!(screens.text[0], "2");
        assert_eq!(pads.text[1], "0");
    }

    #[gpui_kit::test]
    async fn rechecking_reads_changes_without_repairing_files(cx: &mut TestAppContext) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let config = root.join(settings::SETTINGS_FILE);
        let index = root.join("profiles/profiles.toml");
        fs::write(&config, "[").unwrap();
        let view = cx.new(|_| {
            let mut view = SectionsView::default();
            view.doctor.data = Some(root.clone());
            view
        });
        let check = |cx: &mut TestAppContext| {
            view.update(cx, |view, cx| {
                view.inspect(cx, || (Memory::default(), None));
                view.inspect(cx, || panic!("segunda lectura en curso"));
            });
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                assert!(!view.doctor.checking);
                let rows = view.doctor.rows.as_ref().unwrap();
                let status = |title| rows.iter().find(|r| r.title == title).unwrap().status;
                (status(i18n::DOC_AJUSTES), status(i18n::DOC_PERFILES))
            })
        };
        assert_eq!(check(cx), (DoctorStatus::Error, DoctorStatus::Warning));
        assert_eq!(fs::read_to_string(&config).unwrap(), "[");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_file(&config).unwrap();
        assert_eq!(check(cx).0, DoctorStatus::Ok);
        fs::write(&config, "{}").unwrap();
        fs::create_dir(root.join("profiles")).unwrap();
        let mut player = PlayerProfile::new("Ana", 1);
        player.id = "ana".into();
        let store = tessel_core::profiles::ProfileStore { profiles: vec![player] };
        let saved = toml::to_string(&store).unwrap();
        fs::write(&index, format!("activo = 'ana'\n{saved}")).unwrap();
        assert_eq!(check(cx), (DoctorStatus::Ok, DoctorStatus::Ok));
        fs::write(&index, format!("activo = 'otro'\n{saved}")).unwrap();
        assert_eq!(check(cx), (DoctorStatus::Ok, DoctorStatus::Error));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_data_folder_is_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let link = root.join("data");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert_eq!(directory(&link), LocalPathState::LinkOrReparsePoint);
        assert_eq!(directory(&link.join("profiles")), LocalPathState::LinkOrReparsePoint);
    }
}
