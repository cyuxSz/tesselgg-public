import pathlib
import unittest

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "security-audit.yml"


class SecurityAuditWorkflowContractTest(unittest.TestCase):
    def setUp(self) -> None:
        self.assertTrue(WORKFLOW.is_file(), f"Missing workflow: {WORKFLOW}")
        # Una línea comentada no se ejecuta: solo cuentan las activas.
        lines = WORKFLOW.read_text(encoding="utf-8").splitlines()
        self.text = "\n".join(line for line in lines if not line.lstrip().startswith("#"))

    def step(self, name: str) -> list[str]:
        marker = f"\n      - name: {name}\n"
        self.assertEqual(self.text.count(marker), 1, name)
        return self.text.split(marker, 1)[1].split("\n      - ", 1)[0].splitlines()

    def commands(self, name: str) -> list[str]:
        lines = self.step(name)
        return [line.strip() for line in lines[lines.index("        run: |") + 1:]]

    def test_runs_on_windows_without_docker_cargo_deny_action(self) -> None:
        self.assertIn("runs-on: windows-latest", self.text)
        self.assertNotIn("EmbarkStudios/cargo-deny-action", self.text)
        commands = self.commands("Ejecutar cargo-deny en Windows (nativo, sin Docker)")
        self.assertIn("cargo install cargo-deny --version '=0.22.3' --locked", commands)
        self.assertIn("cargo deny --all-features --config scripts/ci/deny-licenses.toml check", commands)
        # Sin la política el paso falla; nunca se revisa con otra configuración.
        self.assertIn("throw 'Falta scripts/ci/deny-licenses.toml.'", commands)
        self.assertEqual(sum(line.startswith("cargo deny ") for line in commands), 1)

    def test_lockfile_guard_gates_audit_and_tests_without_masking_results(self) -> None:
        self.assertIn("id: lockfile_guard", self.text)
        condition = "        if: ${{ !cancelled() && steps.lockfile_guard.outcome == 'success' }}"
        for step_name in (
            "Ejecutar cargo-audit del workspace (excepciones exactas en el script)",
            "Ejecutar pruebas unitarias del workspace",
        ):
            self.assertIn(condition, self.step(step_name), f"{step_name} must be gated by lockfile_guard.")

    def test_invokes_workspace_audit_helper_and_mswin32_perl_check(self) -> None:
        audit = self.commands("Ejecutar cargo-audit del workspace (excepciones exactas en el script)")
        self.assertIn("cargo install cargo-audit --version '=0.23.0' --locked", audit)
        self.assertIn("& ./scripts/ci/audit-workspace.ps1", audit)
        tests = self.commands("Ejecutar pruebas unitarias del workspace")
        self.assertTrue(any("MSWin32" in line for line in tests))
        self.assertIn("cargo test --workspace --locked --verbose", tests)

    def test_codeql_uses_only_the_repository_default_setup(self) -> None:
        # GitHub rechaza los resultados de un workflow propio mientras la configuración predeterminada está activa.
        for path in WORKFLOW.parent.glob("*.y*ml"):
            self.assertNotIn("github/codeql-action", path.read_text(encoding="utf-8"), path.name)


if __name__ == "__main__":
    unittest.main()
