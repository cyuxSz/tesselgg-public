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


@unittest.skipUnless(PWSH and CARGO, "PowerShell and Cargo required")
class LocalTools(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.env = dict(os.environ, CARGO_HOME=str(self.root / ".cargo"), CARGO_NET_OFFLINE="true",
                        POWERSHELL_TELEMETRY_OPTOUT="1", POWERSHELL_UPDATECHECK="Off")
        self.manifest = self.root / "Cargo.toml"
        self.manifest.write_text(
            '[workspace]\n[package]\nname="tessel-cli"\nversion="1.2.3-rc.1+build.4"\nedition="2021"\n'
            '[[bin]]\nname="tesselgg"\npath="main.rs"\n[profile.release-fast]\ninherits="release"\n',
            encoding="utf-8")
        self.main = self.root / "main.rs"
        self.main.write_text('fn main(){println!("FIXTURE_RAN");}', encoding="utf-8")
        subprocess.run([CARGO, "generate-lockfile", "--offline"], cwd=self.root,
                       env=self.env, check=True, capture_output=True)
        self.exe = self.root / "tesselgg.exe"
        self.exe.write_bytes(b"Synthetic packaging bytes; never execute.\n")
        (self.root / "LICENSE").write_bytes(b"Synthetic licence text\n")
        (self.root / "private-canary.txt").write_text("must not be included", encoding="utf-8")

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
                self.assertEqual(z.namelist(), ["tesselgg.exe", "LICENSE", "SOURCE.txt"])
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

    def test_missing_cli_fails_before_output(self):
        self.manifest.write_text(self.manifest.read_text().replace('"tessel-cli"', '"unrelated"'),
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
