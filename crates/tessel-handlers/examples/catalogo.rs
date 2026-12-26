//! Prepara una carpeta de handlers para publicarla: `catalogo <origen> <destino>`.

use std::{env, fs, path::Path, process::ExitCode};

use tessel_handlers::catalog::{INDEX, publish};

fn prepare(from: &Path, to: &Path) -> Result<usize, String> {
    let read = |error: std::io::Error| error.to_string();
    let mut files = Vec::new();
    for entry in fs::read_dir(from).map_err(read)? {
        let path = entry.map_err(read)?.path();
        if path.extension().is_some_and(|extension| extension == "toml") {
            files.push(path);
        }
    }
    files.sort();
    let contents = files.iter().map(fs::read).collect::<Result<Vec<_>, _>>().map_err(read)?;
    // Uno por uno, para decir cuál es el que no sirve.
    for (file, content) in files.iter().zip(&contents) {
        publish(std::slice::from_ref(content)).map_err(|rejected| format!("{}: {rejected:?}", file.display()))?;
    }
    let (names, index) = publish(&contents).map_err(|rejected| format!("{rejected:?}"))?;
    // Una carpeta con otra cosa se deja como está.
    fs::create_dir(to).map_err(read)?;
    for (name, content) in names.iter().zip(&contents) {
        fs::write(to.join(name), content).map_err(read)?;
    }
    fs::write(to.join(INDEX), index).map_err(read)?;
    Ok(names.len())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [from, to] = args.as_slice() else {
        eprintln!("uso: catalogo <carpeta de handlers> <carpeta nueva>");
        return ExitCode::from(2);
    };
    match prepare(Path::new(from), Path::new(to)) {
        Ok(count) => {
            println!("{count} handlers listos en {}", Path::new(to).display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
