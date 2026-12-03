# SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
# SPDX-License-Identifier: Apache-2.0

"""Guard OpenShell execution coverage, candidate identity, and fixture boundaries."""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import os
import shutil
import ssl
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
SPEC = importlib.util.spec_from_file_location("openshell_quickstart_execution", ROOT / "scripts/run-quickstarts.py")
assert SPEC and SPEC.loader
RUNNER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RUNNER)
from quickstarts import openshell, openshell_tools  # noqa: E402


class OpenShellExecutionTests(unittest.TestCase):
    def test_all_includes_openshell_and_windows_can_inventory_the_bash_only_guide(self):
        with patch.object(RUNNER.shell, "NAME", "powershell"):
            cases = RUNNER.inventory()
        self.assertIn("openshell", RUNNER.select_cases("all", cases))
        self.assertEqual({b["id"] for b in cases["openshell"]["blocks"]}, openshell.BLOCKS)
        self.assertEqual(cases["openshell"]["shells"], ["bash"])

    def test_candidate_is_copied_instead_of_downloading_the_guide_release(self):
        source = (ROOT / "docs/getting-started/quick-start/_code/openshell/Dockerfile").read_text()
        actual = openshell.selected_dockerfile(source, "1.1.0-alpha.4")
        self.assertIn("ARG RELAY_VERSION=1.1.0-alpha.4", actual)
        self.assertIn("COPY --chmod=755 selected-nemo-relay /usr/local/bin/nemo-relay", actual)
        self.assertNotIn("install-relay.sh", actual)
        self.assertNotIn("raw.githubusercontent.com", actual)
        self.assertIn('"@openai/codex@${CODEX_VERSION}"', actual)
        with self.assertRaisesRegex(ValueError, "Dockerfile changed"):
            openshell.selected_dockerfile(source.replace("USER sandbox", "USER changed"), "1.0.0")

    def test_non_linux_is_an_explicit_skip_without_provisioning_or_asset_downloads(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "results"
            with (
                patch.object(RUNNER, "host_platform", return_value="macos-arm64"),
                patch.object(openshell, "host_platform", return_value="macos-arm64"),
                patch.object(RUNNER, "Assets") as assets,
                patch.object(openshell.shutil, "which") as which,
                patch.object(
                    sys, "argv", ["run", "--cases", "openshell", "--version", "1.0.0", "--output", str(output)]
                ),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                self.assertEqual(RUNNER.main(), 0)
                assets.assert_not_called()
                which.assert_not_called()
            report = json.loads((output / "results.json").read_text())
            self.assertEqual(report["status"], "skipped")
            self.assertEqual(report["results"][0]["status"], "skipped")
            self.assertIn("Linux Docker", report["results"][0]["reason"])

    def test_missing_linux_tools_fail_without_starting_services(self):
        with tempfile.TemporaryDirectory() as temporary:
            with (
                patch.object(openshell, "host_platform", return_value="linux-amd64"),
                patch.object(openshell.shutil, "which", return_value=None),
                patch.object(openshell.Services, "start") as start,
            ):
                result = openshell.run({}, "1.0.0", None, Path(temporary) / "case", None)
                start.assert_not_called()
            self.assertEqual(result["status"], "failed")
            self.assertIn("Missing OpenShell execution prerequisite", result["error"])

    def test_open_shell_tool_checksum_failure_cannot_install_an_executable(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            with (
                patch.object(openshell_tools.platform, "system", return_value="Linux"),
                patch.object(openshell_tools.platform, "machine", return_value="x86_64"),
                patch.object(openshell_tools.urllib.request, "urlopen", return_value=io.BytesIO(b"tampered")),
                self.assertRaisesRegex(ValueError, "checksum mismatch"),
            ):
                openshell_tools.install(directory)
            self.assertFalse((directory / "openshell").exists())

    def test_occupied_phoenix_port_preserves_existing_services_and_scopes_docker_cleanup(self):
        scenario = RUNNER.inventory()["openshell"]
        with tempfile.TemporaryDirectory() as temporary:
            with (
                patch.object(openshell, "host_platform", return_value="linux-amd64"),
                patch.object(openshell.shutil, "which", return_value="/usr/bin/fixture"),
                patch.object(openshell.socket, "socket") as connection,
                patch.object(openshell.subprocess, "check_output", return_value="owned-a owned-b") as inventory,
                patch.object(openshell.subprocess, "run") as command,
                patch.object(openshell.Services, "start") as start,
            ):
                connection.return_value.__enter__.return_value.bind.side_effect = OSError("Phoenix port occupied")
                result = openshell.run(scenario, "1.0.0", Path("candidate"), Path(temporary) / "case", RUNNER.CONTRACTS)
                start.assert_not_called()
                arguments = inventory.call_args.args[0]
                self.assertEqual(arguments[:4], ["docker", "ps", "-aq", "--filter"])
                self.assertTrue(arguments[4].startswith("label=openshell.ai/sandbox-namespace=relay-qs-"))
                command.assert_called_once()
                self.assertEqual(command.call_args.args[0], ["docker", "rm", "-f", "owned-a", "owned-b"])
            self.assertEqual(result["status"], "failed")
            self.assertIn("Phoenix port occupied", result["error"])

    @unittest.skipUnless(shutil.which("openssl"), "OpenSSL required for the TLS protocol fixture")
    def test_fixture_requires_substituted_credentials_and_does_not_fabricate_receipts(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            cert, key = root / "certificate.pem", root / "private.key"
            subprocess.run(
                [
                    "openssl",
                    "req",
                    "-x509",
                    "-newkey",
                    "rsa:2048",
                    "-nodes",
                    "-days",
                    "1",
                    "-keyout",
                    str(key),
                    "-out",
                    str(cert),
                    "-subj",
                    "/CN=Quick Start fixture",
                    "-addext",
                    "basicConstraints=critical,CA:TRUE",
                    "-addext",
                    "keyUsage=critical,keyCertSign,cRLSign,digitalSignature,keyEncipherment",
                    "-addext",
                    "subjectAltName=IP:127.0.0.1",
                ],
                capture_output=True,
                check=True,
                timeout=30,
            )
            fixture = openshell.ModelFixture("127.0.0.1", cert, key, root / "requests.jsonl")
            fixture.start()
            try:
                context = ssl.create_default_context(cafile=str(cert))
                for path, headers in [
                    ("/v1/responses", {"Authorization": "Bearer " + openshell.KEY}),
                    ("/v1/messages", {"x-api-key": openshell.KEY}),
                ]:
                    request = urllib.request.Request(
                        fixture.url + path, json.dumps({"model": "fixture", "stream": True}).encode(), headers
                    )
                    with urllib.request.urlopen(request, context=context, timeout=5) as response:
                        self.assertIn(openshell.MARKER, response.read().decode())
                        self.assertNotIn("x-openshell-request-id", response.headers)
                    request = urllib.request.Request(
                        fixture.url + path, json.dumps({"model": "fixture", "stream": False}).encode(), headers
                    )
                    with urllib.request.urlopen(request, context=context, timeout=5) as response:
                        self.assertEqual(response.headers["Content-Type"], "application/json")
                        self.assertIn(openshell.MARKER, json.dumps(json.load(response)))
                request = urllib.request.Request(
                    fixture.url + "/v1/responses", b"{}", {"Authorization": "Bearer opaque-placeholder"}
                )
                with self.assertRaises(urllib.error.HTTPError) as error:
                    urllib.request.urlopen(request, context=context, timeout=5)
                self.assertEqual(error.exception.code, 401)
                error.exception.close()
                self.assertEqual(len(fixture.errors), 1)
                self.assertNotIn(openshell.KEY, (root / "requests.jsonl").read_text())
            finally:
                fixture.close()

    @unittest.skipIf(os.name == "nt", "Unix OpenShell process-group ownership")
    def test_owned_services_cannot_leave_detached_children_running(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            child = f"import time; from pathlib import Path; time.sleep(2); Path({str(root / 'leaked')!r}).touch()"
            parent = (
                f"import subprocess,time; subprocess.Popen([{sys.executable!r}, '-c', {child!r}]); "
                "print('ready',flush=True); time.sleep(30)"
            )
            with contextlib.ExitStack() as stack:
                service = openshell.Services(stack, root, dict(os.environ))
                process = service.start("owned", [sys.executable, "-c", parent])
                for _ in range(100):
                    if (root / "owned.log").read_text():
                        break
                    time.sleep(0.01)
                self.assertIsNone(process.poll())
            time.sleep(2.1)
            self.assertFalse((root / "leaked").exists())


if __name__ == "__main__":
    unittest.main()
