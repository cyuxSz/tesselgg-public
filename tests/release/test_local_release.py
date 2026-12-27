"""Offline tests on synthetic Cargo workspaces; the game and real profiles are never accessed."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
import zipfile

SCRIPTS = Path(__file__).resolve().parents[2] / "scripts"
PWSH = os.environ.get("PWSH") or shutil.which("pwsh") or shutil.which("powershell")
CARGO = shutil.which("cargo")
RUSTC = shutil.which("rustc")
VERSION = "1.2.3-rc.1+build.4"
MEMBERS = ["tesselgg.exe", "LICENSE", "SOURCE.txt", "THIRD-PARTY.txt"]


def fake_app(folder, says):
    """A tiny program that only answers --version, as the app does before opening anything."""
    source = folder / "fake.rs"
    source.write_text(
        'fn main(){let a=std::env::args().nth(1);assert_eq!(a.as_deref(),Some("--version"));'
        f'println!("{says}");}}', encoding="utf-8")
    subprocess.run([RUSTC, "--crate-name", "fake", "-o", folder / "tesselgg.exe", source],
                   check=True, capture_output=True)
    return folder / "tesselgg.exe"


@unittest.skipUnless(PWSH and CARGO and RUSTC, "PowerShell and Rust required")
class LocalTools(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        shared = tempfile.TemporaryDirectory()
        cls.addClassCleanup(shared.cleanup)
        cls.app = fake_app(Path(shared.name), f"TesselGG {VERSION}")

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.env = dict(os.environ, CARGO_HOME=str(self.root / ".cargo"), CARGO_NET_OFFLINE="true",
                        POWERSHELL_TELEMETRY_OPTOUT="1", POWERSHELL_UPDATECHECK="Off")
        self.manifest = self.root / "Cargo.toml"
        self.manifest.write_text(
            '[workspace]\nexclude=["vendor"]\n'
            f'[package]\nname="tessel-ui-gpui"\nversion="{VERSION}"\nedition="2021"\n'
            '[[bin]]\nname="tesselgg"\npath="main.rs"\n[profile.release-fast]\ninherits="release"\n'
            '[dependencies]\nwith-text={path="vendor/with-text"}\nno-text={path="vendor/no-text"}\n'
            '[dev-dependencies]\nonly-tests={path="vendor/only-tests"}\n'
            '[build-dependencies]\nonly-build={path="vendor/only-build"}\n'
            "[target.'cfg(unix)'.dependencies]\nonly-unix={path=\"vendor/only-unix\"}\n",
            encoding="utf-8")
        for name in ("with-text", "no-text", "only-tests", "only-build", "only-unix"):
            self.vendor(name, 'license="MIT"\nrepository="https://example.org/' + name + '"\n')
        (self.root / "vendor/with-text/LICENSE-MIT").write_text("Text of with-text\n", encoding="utf-8")
        fonts = self.root / "assets/fonts"
        fonts.mkdir(parents=True)
        (fonts / "ChakraPetch-OFL.txt").write_text("Text of the font\n", encoding="utf-8")
        self.main = self.root / "main.rs"
        self.main.write_text('fn main(){println!("FIXTURE_RAN");}', encoding="utf-8")
        subprocess.run([CARGO, "generate-lockfile", "--offline"], cwd=self.root,
                       env=self.env, check=True, capture_output=True)
        self.exe = self.root / "tesselgg.exe"
        shutil.copy2(self.app, self.exe)
        (self.root / "LICENSE").write_bytes(b"Synthetic licence text\n")
        (self.root / "private-canary.txt").write_text("must not be included", encoding="utf-8")

    def vendor(self, name, extra):
        folder = self.root / "vendor" / name
        (folder / "src").mkdir(parents=True, exist_ok=True)
        (folder / "src/lib.rs").write_text("", encoding="utf-8")
        (folder / "Cargo.toml").write_text(
            f'[package]\nname="{name}"\nversion="0.1.0"\nedition="2021"\n{extra}', encoding="utf-8")

    def run_script(self, name, *args):
        return subprocess.run([PWSH, "-NoProfile", "-NoLogo", "-NonInteractive",
                               "-File", str(SCRIPTS / name), *map(str, args)],
                              cwd=self.root, env=self.env, capture_output=True, text=True, timeout=60)

    def pack(self, exe=None, out="out", *more):
        return self.run_script("package_release.ps1", "-Executable", exe or self.exe,
                               "-Workspace", self.root, "-OutputDirectory", self.root / out, *more)

    def test_a_fork_names_its_own_source(self):
        url = "https://example.org/fork/tree/v1.2.3"
        result = self.pack(None, "fork", "-SourceUrl", url)
        self.assertEqual(result.returncode, 0, result.stderr)
        with zipfile.ZipFile(result.stdout.strip()) as z:
            source = z.read("SOURCE.txt").decode("utf-8")
        self.assertIn(f"Source code of this version: {url}\n", source)
        self.assertNotIn("tesselgg-public", source)
        for bad in ("aqui", "http://example.org/fork", "https://", "https://example.org:abc/fork"):
            self.assertNotEqual(self.pack(None, "bad", "-SourceUrl", bad).returncode, 0, bad)

    def test_archive_identity_member_and_reproducibility(self):
        archives = []
        for dirname in ("one", "two"):
            result = self.pack(out=dirname)
            self.assertEqual(result.returncode, 0, result.stderr)
            target = self.root / dirname / "TesselGG-v1.2.3-rc.1+build.4-Windows-Binary.zip"
            self.assertEqual(Path(result.stdout.strip()), target)
            with zipfile.ZipFile(target) as z:
                self.assertEqual(z.namelist(), MEMBERS)
                self.assertEqual(z.read("tesselgg.exe"), self.exe.read_bytes())
                self.assertEqual(z.read("LICENSE"), (self.root / "LICENSE").read_bytes())
                source = z.read("SOURCE.txt").decode("utf-8")
                self.assertIn("GPL-3.0-or-later", source)
                self.assertIn("/tesselgg-public/tree/v1.2.3-rc.1+build.4\n", source)
                self.assertEqual({i.date_time for i in z.infolist()}, {(2000, 1, 1, 0, 0, 0)})
            archives.append(target.read_bytes())
        self.assertEqual(*archives)

    def test_existing_archive_not_overwritten_or_truncated(self):
        self.assertEqual(self.pack().returncode, 0)
        target, = (self.root / "out").iterdir()
        target.write_bytes(b"keep")
        self.assertNotEqual(self.pack().returncode, 0)
        self.assertEqual(target.read_bytes(), b"keep")
        self.assertEqual(list(target.parent.iterdir()), [target])

    def test_missing_lock_fails_before_any_output(self):
        (self.root / "Cargo.lock").unlink()
        self.assertNotEqual(self.pack().returncode, 0)
        self.assertFalse((self.root / "out").exists())

    def test_missing_licence_fails_before_any_output(self):
        (self.root / "LICENSE").unlink()
        self.assertNotEqual(self.pack().returncode, 0)
        self.assertFalse((self.root / "out").exists())

    def test_linked_licence_fails_before_any_output(self):
        licence = self.root / "LICENSE"
        licence.unlink()
        try:
            licence.symlink_to(self.root / "private-canary.txt")
        except OSError:
            self.skipTest("this account cannot create symbolic links")
        self.assertNotEqual(self.pack(out="linked").returncode, 0)
        self.assertFalse((self.root / "linked").exists())

    def test_unrelated_input_refused(self):
        self.assertNotEqual(self.pack(self.root / "private-canary.txt").returncode, 0)
        self.assertFalse((self.root / "out").exists())

    def test_empty_executable_refused(self):
        self.exe.write_bytes(b"")
        self.assertNotEqual(self.pack().returncode, 0)
        self.assertFalse((self.root / "out").exists())

    def test_notices_name_only_what_travels_in_the_app(self):
        result = self.pack()
        self.assertEqual(result.returncode, 0, result.stderr)
        with zipfile.ZipFile(result.stdout.strip()) as z:
            notices = z.read("THIRD-PARTY.txt").decode("utf-8")
        self.assertIn("Text of the font", notices)
        self.assertIn("=== with-text 0.1.0 ===\nLicense: MIT", notices)
        self.assertIn("Text of with-text", notices)
        # Without its text, it is still listed and the script says so.
        self.assertIn("https://example.org/no-text", notices)
        self.assertIn("no-text 0.1.0", result.stderr)
        for other in ("only-tests", "only-build", "only-unix", "private-canary", str(self.root)):
            self.assertNotIn(other, notices)

    def test_a_known_text_fills_the_gap(self):
        self.vendor("seahash", 'license="MIT"\n')
        self.manifest.write_text(self.manifest.read_text(encoding="utf-8").replace(
            'no-text={', 'seahash={path="vendor/seahash"}\nno-text={'), encoding="utf-8")
        subprocess.run([CARGO, "generate-lockfile", "--offline"], cwd=self.root,
                       env=self.env, check=True, capture_output=True)
        result = self.pack()
        self.assertEqual(result.returncode, 0, result.stderr)
        with zipfile.ZipFile(result.stdout.strip()) as z:
            notices = z.read("THIRD-PARTY.txt").decode("utf-8")
        own = notices.split("=== seahash 0.1.0 ===")[1].split("===")[0]
        self.assertIn("Permission is hereby granted", own)
        self.assertNotIn("seahash", result.stderr)

    def test_every_kept_text_is_used(self):
        folder = SCRIPTS / "release/licencias"
        script = (SCRIPTS / "release/third_party.ps1").read_text(encoding="utf-8")
        for text in folder.iterdir():
            self.assertIn(f"= '{text.stem}'", script)
            self.assertGreater(text.stat().st_size, 500, text.name)

    def test_dependency_without_licence_fails_before_output(self):
        self.vendor("no-text", "")
        self.assertNotEqual(self.pack().returncode, 0)
        self.assertFalse((self.root / "out").exists())

    def test_another_program_or_version_refused(self):
        for says in ("TesselGG 9.9.9", "OTHER"):
            other = self.root / "other"
            other.mkdir(exist_ok=True)
            self.assertNotEqual(self.pack(fake_app(other, says)).returncode, 0, says)
        self.assertFalse((self.root / "out").exists())

    def test_missing_app_fails_before_output(self):
        self.manifest.write_text(self.manifest.read_text().replace('"tessel-ui-gpui"', '"unrelated"'),
                                 encoding="utf-8")
        self.assertNotEqual(self.pack().returncode, 0)
        self.assertFalse((self.root / "out").exists())

    def test_locked_runner_runs_synthetic_project(self):
        run = self.run_script("test_and_run.ps1")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("FIXTURE_RAN", run.stdout)

    def test_locked_runner_does_not_run_after_a_failed_test(self):
        self.main.write_text(self.main.read_text() + '\n#[test] fn bad(){assert!(false);}', encoding="utf-8")
        run = self.run_script("test_and_run.ps1")
        self.assertNotEqual(run.returncode, 0)
        self.assertNotIn("FIXTURE_RAN", run.stdout)

    def test_runner_forwards_program_exit_status(self):
        self.main.write_text("fn main(){std::process::exit(23);}", encoding="utf-8")
        self.assertEqual(self.run_script("test_and_run.ps1").returncode, 23)


if __name__ == "__main__":
    unittest.main()
