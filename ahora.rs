fn without_folders(text: &str) -> String {
    const SEPARATORS: [char; 2] = ['/', '\\'];
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\n');
    let drive = |i: usize| at(i).is_ascii_alphabetic() && at(i + 1) == ':' && SEPARATORS.contains(&at(i + 2));
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let before = if i == 0 { ' ' } else { chars[i - 1] };
        let apart = !(before.is_alphanumeric() || matches!(before, '/' | '\\' | ':' | '.'));
        let share = at(i) == '\\' && at(i + 1) == '\\';
        let unix = at(i) == '/' && at(i + 1).is_alphanumeric() && !drive(i + 1);
        let url = chars[..i].ends_with(&['f', 'i', 'l', 'e', ':', '/', '/']);
        // La unidad va detrás de una barra en `\\?\C:\` y en `file:///C:/`.
        if !(drive(i) && !before.is_alphanumeric() || apart && (share || unix) || url && unix) {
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
        out.push_str("[...]");
        // `C:\Users\Ana`: ahí el nombre final es el del usuario.
        if !["users", "home"].contains(&folder.to_lowercase().as_str()) {
            out.push('/');
            out.push_str(&name);
        }
        i = end;
    }
    out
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
}
