//! Si la app falla, deja escrito qué pasó: en Windows no hay consola donde verlo. Todo se queda en este
//! equipo, y de cada ruta solo se escribe el nombre final: las carpetas dicen quién es el usuario.

use std::{
    fs,
    io::{self, Write},
    panic,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

const DIR: &str = "fallos";
/// Dice qué registro cerró la app, hasta que se avisa al abrirla otra vez.
const PENDING: &str = "pendiente";
const KEEP: usize = 10;
/// Un fallo que se repite no llena el disco. El que cierra la app se escribe siempre.
const MAX_PER_RUN: usize = 5;
const MAX_MESSAGE: usize = 4_000;

/// Qué parte del programa es este proceso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parte {
    App,
    /// El que se queda mientras se juega.
    Vigilante,
}

struct Registro {
    dir: PathBuf,
    parte: Parte,
    written: AtomicUsize,
}

static REGISTRO: OnceLock<Registro> = OnceLock::new();

/// Desde aquí, cada fallo de este programa queda en `data_dir`. Se llama una vez y desde el hilo principal: un fallo
/// suyo cierra la app, y los demás no.
pub fn vigilar(data_dir: &Path, parte: Parte) {
    let registro = REGISTRO.get_or_init(|| Registro { dir: data_dir.join(DIR), parte, written: AtomicUsize::new(0) });
    let main = thread::current().id();
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        before(info);
        let here = thread::current();
        let closes = here.id() == main;
        let message = info.payload_as_str().unwrap_or("?");
        let place = info.location().map(ToString::to_string).unwrap_or_default();
        registro.escribir(message, &place, here.name().unwrap_or("?"), closes);
    }));
}

/// Apunta algo que salió mal sin que nada se cayera.
#[track_caller]
pub fn anotar(message: &str) {
    if let Some(registro) = REGISTRO.get() {
        let place = panic::Location::caller().to_string();
        registro.escribir(message, &place, thread::current().name().unwrap_or("?"), false);
    }
}

impl Registro {
    fn escribir(&self, message: &str, place: &str, thread: &str, closes: bool) {
        if self.written.fetch_add(1, Ordering::Relaxed) >= MAX_PER_RUN && !closes {
            return;
        }
        // Ya se está fallando: si tampoco se puede escribir, no hay más que hacer.
        let _ = save(&self.dir, &report(message, place, thread, self.parte), closes);
    }
}

fn report(message: &str, place: &str, thread: &str, parte: Parte) -> String {
    // Uno enorme no se copia entero: puede estar faltando memoria.
    let start: String = message.chars().take(2 * MAX_MESSAGE).collect();
    let message: String = without_folders(&start).chars().take(MAX_MESSAGE).collect();
    // De una dependencia sí interesa cuál es; su carpeta es la del equipo que compiló.
    let place = place
        .split_once("index.crates.io-")
        .and_then(|(_, rest)| rest.split_once(['/', '\\']))
        .map_or_else(|| without_folders(place), |(_, rest)| rest.to_owned());
    format!(
        "TesselGG {}\n{} {}\nprocess: {}\nthread: {thread}\nat: {place}\n\n{message}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        match parte {
            Parte::App => "app",
            Parte::Vigilante => "watcher",
        },
    )
}

/// Cambia las carpetas de cada ruta completa por `[...]`. Una ruta con espacios no dice dónde acaba: ante la duda
/// se quita de más.
fn without_folders(text: &str) -> String {
    const SEPARATORS: [char; 2] = ['/', '\\'];
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\n');
    let drive = |i: usize| at(i).is_ascii_alphabetic() && at(i + 1) == ':' && SEPARATORS.contains(&at(i + 2));
    let user = std::env::home_dir().and_then(|home| Some(home.file_name()?.to_string_lossy().to_lowercase()));
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let before = if i == 0 { ' ' } else { chars[i - 1] };
        let apart = !(before.is_alphanumeric() || matches!(before, '/' | '\\' | ':' | '.'));
        let share = at(i) == '\\' && at(i + 1) == '\\';
        // Sin unidad: `\Users\Ana`. Otra barra suelta puede no ser una ruta.
        let rooted = chars[i..].iter().take(7).collect::<String>().eq_ignore_ascii_case(r"\users\");
        let unix = at(i) == '/' && at(i + 1).is_alphanumeric() && !drive(i + 1);
        let url = chars[..i].ends_with(&['f', 'i', 'l', 'e', ':', '/', '/']);
        // La unidad va detrás de una barra en `\\?\C:\` y en `file:///C:/`.
        if !(drive(i) && !before.is_alphanumeric() || apart && (share || unix || rooted) || before == ':' && share || url && unix) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = if drive(i) { i + 2 } else { i };
        let mut end = start;
        while end < chars.len() && !matches!(chars[end], '"' | '<' | '>' | '|' | '*' | '\n' | '\r' | ':') && !drive(end) {
            end += 1;
        }
        if share && drive(end) {
            i = end;
            continue;
        }
        let mut parts = chars[start..end].split(|c| SEPARATORS.contains(c)).filter(|part| !part.is_empty());
        let name: String = parts.next_back().into_iter().flatten().collect();
        let folder: String = parts.next_back().into_iter().flatten().collect();
        // Su carpeta puede estar en otro sitio. Detrás de la ruta puede venir más texto.
        let personal = user.as_ref().is_some_and(|user| {
            let name = name.to_lowercase();
            name.match_indices(user.as_str()).any(|(at, found)| {
                !name[..at].ends_with(char::is_alphanumeric) && !name[at + found.len()..].starts_with(char::is_alphanumeric)
            })
        });
        out.push_str("[...]");
        // `C:\Users\Ana`: ahí el nombre final es el del usuario.
        if !personal && !["users", "home"].contains(&folder.to_lowercase().as_str()) {
            out.push('/');
            out.push_str(&name);
        }
        i = end;
    }
    out
}

fn save(dir: &Path, text: &str, closes: bool) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let (mut file, name) = (0..100)
        .find_map(|copy| {
            let name = format!("{now:015}-{}-{copy:02}.txt", std::process::id());
            match fs::File::create_new(dir.join(&name)) {
                Ok(file) => Some(Ok((file, name))),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => None,
                Err(error) => Some(Err(error)),
            }
        })
        .unwrap_or_else(|| Err(io::ErrorKind::AlreadyExists.into()))?;
    file.write_all(text.as_bytes())?;
    if closes {
        fs::write(dir.join(PENDING), &name)?;
    }
    forget_old(dir)?;
    Ok(dir.join(name))
}

fn is_ours(name: &str) -> bool {
    name.strip_suffix(".txt").is_some_and(|name| {
        name.split('-').count() == 3 && name.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Solo los que escribió la app: cualquier otro archivo de esa carpeta se queda.
fn forget_old(dir: &Path) -> io::Result<()> {
    let mut names: Vec<String> =
        fs::read_dir(dir)?.flatten().filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| is_ours(name)).collect();
    names.sort_unstable();
    for old in &names[..names.len().saturating_sub(KEEP)] {
        // Uno que no se deja borrar no salva a los demás.
        let _ = fs::remove_file(dir.join(old));
    }
    Ok(())
}

/// El registro del fallo que cerró la app la última vez. Solo se dice una vez.
pub fn ultimo(data_dir: &Path) -> Option<PathBuf> {
    let dir = data_dir.join(DIR);
    let pending = dir.join(PENDING);
    let name = fs::read_to_string(&pending).ok()?;
    let _ = fs::remove_file(&pending);
    let file = dir.join(&name);
    (is_ours(&name) && file.is_file()).then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHILD: &str = "TESSEL_PRUEBA_FALLO";

    fn logs(data: &Path) -> Vec<String> {
        let mut found: Vec<String> = fs::read_dir(data.join(DIR))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| is_ours(name))
            .collect();
        found.sort();
        found
    }

    /// En otro proceso: lo que se instala vale para todo el programa.
    #[test]
    fn a_crash_is_written_and_told_once() {
        if let Some(data) = std::env::var_os(CHILD) {
            let data = PathBuf::from(data);
            vigilar(&data, Parte::Vigilante);
            let other = thread::Builder::new().name("otro".into()).spawn(|| panic!("aparte")).unwrap();
            assert!(other.join().is_err());
            // Un fallo que no cierra la app no se anuncia.
            assert_eq!((logs(&data).len(), ultimo(&data)), (1, None));
            // Tampoco lo que salió mal sin que nada se cayera.
            anotar(&format!("no volvió: {}", data.join("Ana").join("tesselgg.exe").display()));
            assert_eq!((logs(&data).len(), ultimo(&data)), (2, None));
            let secret = data.join("Ana").join("juego");
            panic!("no abre {}: ni {secret:?}", secret.display());
        }
        let data = tempfile::tempdir().unwrap();
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "fallos::tests::a_crash_is_written_and_told_once", "--test-threads=1"])
            .env(CHILD, data.path())
            .output()
            .unwrap();
        assert!(!run.status.success());
        let all = logs(data.path());
        assert_eq!(all.len(), 3, "{}", String::from_utf8_lossy(&run.stderr));
        let first = fs::read_to_string(data.path().join(DIR).join(&all[0])).unwrap();
        assert!(first.contains("thread: otro") && first.contains("aparte") && first.contains("fallos.rs:"), "{first}");
        let noted = fs::read_to_string(data.path().join(DIR).join(&all[1])).unwrap();
        assert!(noted.contains("process: watcher") && noted.contains("fallos.rs:"), "{noted}");
        assert!(noted.contains("no volvió: [...]/tesselgg.exe") && !noted.contains("Ana"), "{noted}");
        let file = ultimo(data.path()).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with(concat!("TesselGG ", env!("CARGO_PKG_VERSION"))), "{text}");
        assert!(text.contains("no abre [...]/juego: ni \"[...]/juego\"") && !text.contains("Ana"), "{text}");
        assert_eq!(ultimo(data.path()), None);
        assert!(file.is_file());
    }

    #[test]
    fn only_the_last_logs_stay_and_nothing_else_is_deleted() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path().join(DIR);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("notas.txt"), "mías").unwrap();
        fs::write(dir.join("1-2-tres.txt"), "mías").unwrap();
        let written: Vec<PathBuf> = (0..KEEP + 3).map(|_| save(&dir, "x", false).unwrap()).collect();
        assert_eq!(logs(data.path()).len(), KEEP);
        assert!(written.last().unwrap().is_file());
        assert!(dir.join("notas.txt").is_file() && dir.join("1-2-tres.txt").is_file());
    }

    #[test]
    fn a_strange_notice_opens_nothing() {
        let data = tempfile::tempdir().unwrap();
        assert_eq!(ultimo(data.path()), None);
        let dir = data.path().join(DIR);
        fs::create_dir(&dir).unwrap();
        fs::write(data.path().join("ajustes.json"), "{}").unwrap();
        for name in ["../ajustes.json", "", "1-2-3.txt", "."] {
            fs::write(dir.join(PENDING), name).unwrap();
            assert_eq!(ultimo(data.path()), None, "{name}");
            assert!(!dir.join(PENDING).exists());
        }
    }

    #[test]
    fn a_huge_message_is_cut() {
        assert!(report(&"ñ".repeat(100_000), "a.rs:1:1", "main", Parte::App).len() < MAX_MESSAGE * 2 + 200);
    }

    #[test]
    fn folders_never_reach_the_log() {
        for (text, clean) in [
            (r"C:\Users\Ana\AppData\Roaming\TesselGG\ajustes.json", "[...]/ajustes.json"),
            (r#"Os { path: "C:\\Users\\Ana\\Mis juegos\\a.exe" }"#, r#"Os { path: "[...]/a.exe" }"#),
            (r"C:\Users\Ana", "[...]"),
            (r"c:/users/Ana/: no", "[...]: no"),
            (r"de D:\Ana\a.txt a E:\Ana\b.txt", "de [...]/a.txt a [...]/b.txt"),
            (r"\\casa\Ana\juego.exe: no", "[...]/juego.exe: no"),
            (r"ruta:\\casa\Ana\juego.exe", "ruta:[...]/juego.exe"),
            (r"no abre \Users\Ana\juego.exe", "no abre [...]/juego.exe"),
            ("(/home/Ana/juegos/a.sh)", "([...]/a.sh)"),
            ("no abre /home/Ana", "no abre [...]"),
            // Así las da Windows al resolver un enlace, y así van en una dirección.
            (r"\\?\C:\Users\Ana\juego.exe: no", "[...]/juego.exe: no"),
            (r#""\\\\?\\C:\\Users\\Ana\\a.exe""#, r#""[...]/a.exe""#),
            (r"\\?\UNC\casa\Ana\juego.exe", "[...]/juego.exe"),
            ("file:///C:/Users/Ana/a.txt", "file:///[...]/a.txt"),
            ("file:///home/Ana/juegos/a.sh", "file://[...]/a.sh"),
            // Lo que no es una ruta completa se queda igual.
            ("https://example.com/a/b", "https://example.com/a/b"),
            ("index 3/4: 1 / 2, y/o", "index 3/4: 1 / 2, y/o"),
            ("", ""),
        ] {
            assert_eq!(without_folders(text), clean, "{text}");
        }
        let user = std::env::home_dir().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(without_folders(&format!(r"D:\Perfiles\{user}: no")), "[...]: no");
        assert_eq!(without_folders(&format!(r"no abre D:\Perfiles\{}", user.to_uppercase())), "no abre [...]");
        assert_eq!(without_folders(&format!(r"D:\Perfiles\perfil-{user}.json")), "[...]");
        assert_eq!(without_folders(&format!(r"D:\Perfiles\x{user}x.json")), format!("[...]/x{user}x.json"));
        let place = r"C:\Users\ci\.cargo\registry\src\index.crates.io-1949cf8c6b5b\gpui-0.3.16\src\app.rs:10:5";
        let text = report("x", place, "main", Parte::App);
        assert!(text.contains("at: gpui-0.3.16\\src\\app.rs:10:5\n"), "{text}");
        assert!(report("x", r"crates\a\src\b.rs:1:2", "main", Parte::App).contains("at: crates\\a\\src\\b.rs:1:2\n"));
    }
}
