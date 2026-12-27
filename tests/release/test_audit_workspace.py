"""Exercise the isolated audit invocation with a fixture, not a real advisory scan."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "ci" / "audit-workspace.ps1"
# Exact list: a new exception must be a deliberate change here too.
IGNORED = [
    argument
    for number in (
        "2026-0543", "2026-0370", "2026-0371", "2026-0372",
        "2024-0384", "2024-0436", "2025-0134", "2026-0192",
        "2026-0724",
    )
    for argument in ("--ignore", f"RUSTSEC-{number}")
]
PWSH = os.environ.get("PWSH") or shutil.which("pwsh") or shutil.which("powershell")


@unittest.skipUnless(PWSH and os.name == "posix", "PowerShell with a POSIX fixture is required")
class AuditInvocation(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.runner = self.root / "runner with spaces"
        self.runner.mkdir()
        self.trace = self.root / "trace.jsonl"
        self.lock = self.root / "Cargo.lock"
        self.lock.write_text("# synthetic lock; not audited\n", encoding="utf-8")
        fixture = self.root / "cargo"
        fixture.write_text(
            f"#!{sys.executable}\n"
            "import json, os, sys\n"
            "args = sys.argv[1:]\n"
            "with open(os.environ['FIXTURE_TRACE'], 'a', encoding='utf-8') as trace:\n"
            "    print(json.dumps(args), file=trace)\n"
            "if args == ['audit', '--version']:\n"
            "    print(os.environ['FIXTURE_AUDIT_VERSION'])\n"
            "    sys.exit(int(os.environ.get('FIXTURE_VERSION_EXIT', '0')))\n"
            "sys.exit(int(os.environ.get('FIXTURE_AUDIT_EXIT', '0')))\n",
            encoding="utf-8")
        fixture.chmod(0o700)
        self.env = dict(
            os.environ,
            PATH=str(self.root) + os.pathsep + os.environ["PATH"],
            RUNNER_TEMP=str(self.runner),
            GITHUB_RUN_ID="381",
            GITHUB_RUN_ATTEMPT="2",
            FIXTURE_TRACE=str(self.trace),
            FIXTURE_AUDIT_VERSION="cargo-audit-audit 0.23.0",
            CARGO_NET_OFFLINE="true",
            POWERSHELL_TELEMETRY_OPTOUT="1",
            POWERSHELL_UPDATECHECK="Off",
        )

    def run_helper(self, **overrides):
        return subprocess.run(
            [PWSH, "-NoLogo", "-NoProfile", "-NonInteractive", "-File", str(SCRIPT)],
            cwd=self.root, env=self.env | overrides, capture_output=True, text=True, timeout=30,
        )

    def calls(self):
        if not self.trace.exists():
            return []
        return [json.loads(line) for line in self.trace.read_text(encoding="utf-8").splitlines()]

    def test_run_attempts_have_separate_database_paths_and_strict_warnings(self):
        for attempt in ("2", "3"):
            result = self.run_helper(GITHUB_RUN_ATTEMPT=attempt)
            self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls(), [
            ["audit", "--version"],
            ["audit", "--db", str(self.runner / "cargo-audit-advisory-db-381-2"), "--deny", "warnings", *IGNORED],
            ["audit", "--version"],
            ["audit", "--db", str(self.runner / "cargo-audit-advisory-db-381-3"), "--deny", "warnings", *IGNORED],
        ])

    def test_missing_lock_never_reports_success_or_invokes_audit(self):
        self.lock.unlink()
        self.assertNotEqual(self.run_helper().returncode, 0)
        self.assertEqual(self.calls(), [])

    def test_unusable_runner_identity_never_invokes_audit(self):
        for overrides in (
            {"RUNNER_TEMP": ""},
            {"RUNNER_TEMP": "runner with spaces"},
            {"RUNNER_TEMP": str(self.root / "absent")},
            {"RUNNER_TEMP": str(self.lock)},
            {"GITHUB_RUN_ID": ""},
            {"GITHUB_RUN_ID": "38x"},
            {"GITHUB_RUN_ATTEMPT": ""},
            {"GITHUB_RUN_ATTEMPT": "two"},
        ):
            with self.subTest(overrides):
                self.assertNotEqual(self.run_helper(**overrides).returncode, 0)
        self.assertEqual(self.calls(), [])

    def test_wrong_version_never_checks_lock(self):
        self.assertNotEqual(self.run_helper(FIXTURE_AUDIT_VERSION="cargo-audit 0.22.0").returncode, 0)
        self.assertEqual(self.calls(), [["audit", "--version"]])

    def test_version_probe_failure_never_checks_lock(self):
        self.assertNotEqual(self.run_helper(FIXTURE_VERSION_EXIT="25").returncode, 0)
        self.assertEqual(self.calls(), [["audit", "--version"]])

    def test_audit_failure_is_not_relabelled_success(self):
        result = self.run_helper(FIXTURE_AUDIT_EXIT="41")
        self.assertEqual(result.returncode, 41)


if __name__ == "__main__":
    unittest.main()
