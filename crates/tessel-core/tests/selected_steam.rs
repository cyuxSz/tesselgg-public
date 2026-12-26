use std::fs;
use std::io::{self, Cursor, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use tessel_core::selected_steam::{
    evaluate_selection_choice, manifest_file_id, read_selected_steam_manifest as inspect,
    SelectedManifestOutcome, SelectedSteamGame, SteamInstallState, MAX_MANIFEST_BYTES,
};

const NAME: &str = "appmanifest_770001.acf";
const SECONDARY: &[u8] =
    include_bytes!("fixtures/steam-secondary/steamapps/appmanifest_770001.acf");

#[test]
fn valid_selection_returns_title_appid_and_install_state() {
    let result = inspect(NAME, Cursor::new(SECONDARY)).unwrap();
    assert_eq!(
        result,
        SelectedSteamGame {
            app_id: 770001,
            title: "Órbita de prueba".into(),
            install_state: SteamInstallState::Installed,
        }
    );
}

#[test]
fn cancel_selection_returns_cancelled_and_opens_nothing() {
    let mut opened = 0usize;
    let outcome = evaluate_selection_choice(None, |_| -> io::Result<Cursor<&[u8]>> {
        opened += 1;
        Ok(Cursor::new(SECONDARY))
    });
    assert_eq!(outcome, SelectedManifestOutcome::Cancelled);
    assert_eq!(opened, 0);
}

#[test]
fn invalid_manifest_or_filename_is_rejected_without_opening_unrelated_files() {
    let mut opened = 0usize;
    let bad_name = evaluate_selection_choice(
        Some(Path::new(r"C:\fake\profiles.toml")),
        |_| -> io::Result<Cursor<&[u8]>> {
            opened += 1;
            Ok(Cursor::new(SECONDARY))
        },
    );
    assert!(matches!(
        bad_name,
        SelectedManifestOutcome::Rejected {
            kind: io::ErrorKind::InvalidInput,
            ..
        }
    ));
    assert_eq!(opened, 0);

    let samples = [
        r#""AppState" { "extra" { "appid" "770001" "name" "nested" } }"#,
        r#""AppState" { "appid" "770001" "name" "one" "Name" "two" }"#,
        r#""AppState" { "appid" "invalid" "name" "one" }"#,
        r#""AppState" { "appid" "770001" }"#,
        r#""AppState" { "appid" "770001" "name" "one" "StateFlags" "bad" }"#,
        r#""AppState" { "appid" "770001" "name" "one" } "second" {}"#,
    ];
    for input in samples {
        assert_eq!(
            inspect(NAME, input.as_bytes()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

#[test]
fn read_only_selection_does_not_overwrite_or_scan_sibling_manifests() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tessel-pub-acf-{nanos}"));
    fs::create_dir_all(&dir).unwrap();

    let selected = dir.join(NAME);
    let sibling = dir.join("appmanifest_770002.acf");
    fs::write(&selected, SECONDARY).unwrap();
    fs::write(&sibling, b"NOT_VALID_VDF_MUST_NEVER_BE_READ").unwrap();

    let mut opened_paths = Vec::new();
    let outcome = evaluate_selection_choice(Some(&selected), |p| {
        opened_paths.push(p.to_path_buf());
        fs::File::open(p)
    });

    assert_eq!(
        outcome,
        SelectedManifestOutcome::Selected(SelectedSteamGame {
            app_id: 770001,
            title: "Órbita de prueba".into(),
            install_state: SteamInstallState::Installed,
        })
    );
    assert_eq!(opened_paths, vec![selected.clone()]);
    assert_eq!(fs::read(&selected).unwrap(), SECONDARY);
    assert_eq!(fs::read(&sibling).unwrap(), b"NOT_VALID_VDF_MUST_NEVER_BE_READ");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn respects_size_limit_and_install_state_variants() {
    let mut repeated = io::repeat(b'X').take((MAX_MANIFEST_BYTES * 3) as u64);
    assert_eq!(
        inspect(NAME, &mut repeated).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(manifest_file_id("APPMANIFEST_770001.ACF"), Some(770001));
    assert_eq!(manifest_file_id("sub/appmanifest_770001.acf"), None);

    let updating = br#""AppState" { "appid" "770001" "name" "Demo" "StateFlags" "1026" }"#;
    assert_eq!(
        inspect(NAME, &updating[..]).unwrap().install_state,
        SteamInstallState::InProgress(1026)
    );
    let unverified = br#""AppState" { "appid" "770001" "name" "Demo" }"#;
    assert_eq!(
        inspect(NAME, &unverified[..]).unwrap().install_state,
        SteamInstallState::Unverified
    );
}
