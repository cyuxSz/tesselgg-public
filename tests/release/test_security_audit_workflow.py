import pathlib
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "security-audit.yml"


class SecurityAuditWorkflowContractTest(unittest.TestCase):
    def setUp(self) -> None:
        self.assertTrue(WORKFLOW.is_file(), f"Missing workflow: {WORKFLOW}")
        self.text = WORKFLOW.read_text(encoding="utf-8")

    def test_runs_on_windows_without_docker_cargo_deny_action(self) -> None:
        self.assertIn("runs-on: windows-latest", self.text)
        self.assertNotIn("EmbarkStudios/cargo-deny-action", self.text)
        self.assertIn("cargo install cargo-deny --version '=0.22.3' --locked", self.text)
        self.assertIn("cargo deny --all-features --config scripts/ci/deny-licenses.toml check", self.text)

    def test_lockfile_guard_gates_audit_and_tests_without_masking_results(self) -> None:
        self.assertIn("id: lockfile_guard", self.text)
        condition = "if: ${{ !cancelled() && steps.lockfile_guard.outcome == 'success' }}"
        for step_name in (
            "Ejecutar cargo-audit del workspace (excepciones exactas en el script)",
            "Ejecutar pruebas unitarias del workspace",
        ):
            step = self.text.split(f"- name: {step_name}", 1)[1].split("\n      - name:", 1)[0]
            self.assertIn(condition, step, f"{step_name} must be gated by lockfile_guard.")

    def test_invokes_workspace_audit_helper_and_mswin32_perl_check(self) -> None:
        self.assertIn("cargo install cargo-audit --version '=0.23.0' --locked", self.text)
        self.assertIn("./scripts/ci/audit-workspace.ps1", self.text)
        self.assertIn("scripts/ci/deny-licenses.toml", self.text)
        self.assertIn('MSWin32', self.text)
        self.assertIn("cargo test --workspace --locked --verbose", self.text)

    def test_codeql_uses_only_the_repository_default_setup(self) -> None:
        # GitHub rechaza los resultados de un workflow propio mientras la configuración predeterminada está activa.
        for path in WORKFLOW.parent.glob("*.y*ml"):
            self.assertNotIn("github/codeql-action", path.read_text(encoding="utf-8"), path.name)


if __name__ == "__main__":
    unittest.main()
