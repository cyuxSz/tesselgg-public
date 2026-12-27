"""Local checks for the release license list, independent of workflows and advisory services."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[2]
POLICY = ROOT / "scripts" / "ci" / "deny-licenses.toml"
CARGO = shutil.which("cargo")
DENY = os.environ.get("CARGO_DENY") or shutil.which("cargo-deny")
EXPECTED = {
    "0BSD", "MIT", "MIT-0", "Apache-2.0", "Apache-2.0 WITH LLVM-exception",
    "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0", "CDLA-Permissive-2.0",
    "ISC", "MPL-2.0", "OFL-1.1", "Ubuntu-font-1.0", "Unicode-3.0", "Unlicense", "Zlib",
}


class Policy(unittest.TestCase):
    def test_the_only_advisory_exception_goes_away_with_its_cause(self):
        with POLICY.open("rb") as f:
            advisories = tomllib.load(f)["advisories"]
        self.assertEqual(set(advisories), {"ignore"})
        self.assertEqual([one["id"] for one in advisories["ignore"]], ["RUSTSEC-2026-0724"])
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))["package"]
        old = [p["version"] for p in lock if p["name"] == "zbus"
               and tuple(map(int, p["version"].split(".")[:2])) < (6, 9)]
        self.assertTrue(old, "zbus is fixed: remove RUSTSEC-2026-0724 here, in deny-licenses.toml, "
                             "in audit-workspace.ps1 and in test_audit_workspace.py")

    def test_license_only_exact_policy(self):
        with POLICY.open("rb") as f:
            cfg = tomllib.load(f)
        self.assertEqual(set(cfg), {"advisories", "licenses"})
        self.assertEqual(cfg["licenses"].keys(), {"allow", "confidence-threshold", "exceptions"})
        licenses = cfg["licenses"]["allow"]
        self.assertEqual(len(licenses), len(EXPECTED))
        self.assertEqual(set(licenses), EXPECTED)
        self.assertEqual(cfg["licenses"]["confidence-threshold"], 0.8)
        # Every own crate declares its layer, and only those under the GPL are excepted.
        declared = {}
        shared = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["license"]
        for manifest in (ROOT / "crates").glob("*/Cargo.toml"):
            package = tomllib.loads(manifest.read_text(encoding="utf-8"))["package"]
            own = package["license"]
            declared[package["name"]] = own if isinstance(own, str) else shared
        self.assertEqual(shared, "GPL-3.0-or-later")
        self.assertEqual(declared.pop("tessel-handlers"), "MIT OR Apache-2.0")
        self.assertEqual(set(declared.values()), {"GPL-3.0-or-later"})
        self.assertEqual(
            cfg["licenses"]["exceptions"],
            [{"crate": name, "allow": ["GPL-3.0-or-later"]} for name in sorted(declared)])
        # The exceptions go by name: no outside crate may take one of these names.
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))["package"]
        self.assertEqual(
            [(p["name"], p.get("source")) for p in lock if p["name"] in declared],
            [(name, None) for name in sorted(declared)])

    def test_license_texts_are_present(self):
        handlers = ROOT / "crates" / "tessel-handlers"
        for path, title in (
            (ROOT / "LICENSE", "GNU GENERAL PUBLIC LICENSE"),
            (handlers / "LICENSE-APACHE", "Apache License"),
            (handlers / "LICENSE-MIT", "MIT License"),
        ):
            self.assertIn(title, path.read_text(encoding="utf-8")[:200], path.name)


@unittest.skipUnless(CARGO and DENY, "cargo and cargo-deny required; set CARGO_DENY to the binary if needed")
class LicenseGate(unittest.TestCase):
    def check(self, licenses):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "Cargo.toml").write_text('[workspace]\nresolver="2"\nmembers=["crate-*"]\n', encoding="utf-8")
            for i, spdx_id in enumerate(licenses):
                name = f"crate-{i}"
                package = root / name
                (package / "src").mkdir(parents=True)
                (package / "Cargo.toml").write_text(
                    f'[package]\nname="{name}"\nversion="0.0.1"\nedition="2021"\nlicense="{spdx_id}"\n',
                    encoding="utf-8")
                (package / "src" / "lib.rs").write_text("", encoding="utf-8")
            env = dict(os.environ, CARGO_HOME=str(root / ".cargo"), CARGO_NET_OFFLINE="true",
                       CARGO_TERM_COLOR="never")
            subprocess.run([CARGO, "generate-lockfile", "--offline"], cwd=root, env=env,
                           check=True, capture_output=True)
            return subprocess.run([DENY, "--frozen", "--workspace", "--config", str(POLICY),
                                   "check", "licenses"], cwd=root, env=env,
                                  capture_output=True, text=True, timeout=60)

    def test_all_approved_crates_pass(self):
        result = self.check(sorted(EXPECTED))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_unlisted_license_refused(self):
        result = self.check(["GPL-3.0-only"])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("GPL-3.0-only", result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
