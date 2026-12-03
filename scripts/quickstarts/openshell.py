# SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
# SPDX-License-Identifier: Apache-2.0

"""Execute both OpenShell guide alternatives against real enforcement and Phoenix."""

from __future__ import annotations

import contextlib
import hashlib
import ipaddress
import json
import os
import re
import shutil
import signal
import socket
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit
from uuid import uuid4

from quickstarts import shell
from quickstarts.assets import host_platform, sha256
from quickstarts.provider import PROTOCOL

PLATFORMS = {"linux-amd64", "linux-arm64"}
MARKER = "RELAY_OPENSHELL_RESPONSE_OK"
KEY = "quickstart-fixture"
MODELS = {"codex": "gpt-5.3-codex", "claude": "claude-sonnet-4-5"}
BLOCKS = {
    "workspace",
    "dockerfile",
    "relay-config",
    "plugins",
    "agent-runner",
    "build-image",
    "select-gateway",
    "openai-profile",
    "select-codex",
    "anthropic-profile",
    "select-claude",
    "phoenix",
    "agent-trace-relay",
    "restart-gateway",
    "create-sandbox",
    "enable-audit",
    "allow-rule",
    "allowed-call",
    "deny-rule",
    "blocked-call",
    "collect-evidence",
    "verifier",
    "verify",
    "expected",
    "cleanup",
}


def selected_dockerfile(content: str, version: str) -> str:
    """Install the resolved candidate, including source-built/unpublished candidates."""
    content, pins = re.subn(r"ARG RELAY_VERSION=[^\n]+", f"ARG RELAY_VERSION={version}", content)
    content, installers = re.subn(
        r'    && curl -fsSL "https://raw\.githubusercontent\.com/NVIDIA/NeMo-Relay/[^\n]+\n'
        r"    && NEMO_RELAY_VERSION=[^\n]+\n    && rm /tmp/install-relay\.sh \\\n",
        "",
        content,
    )
    if (pins, installers, content.count("USER sandbox\n")) != (1, 1, 1):
        raise ValueError("The OpenShell Dockerfile changed; review candidate installation")
    return content.replace(
        "USER sandbox\n", "COPY --chmod=755 selected-nemo-relay /usr/local/bin/nemo-relay\nUSER sandbox\n"
    )


class ModelFixture:
    """Serve real protocol responses; OpenShell alone emits receipts and decisions."""

    def __init__(self, host: str, certificate: Path, key: Path, log: Path):
        self.requests: list[dict[str, Any]] = []
        self.errors: list[str] = []
        fixture = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: Any) -> None:
                pass

            def send(self, status: int, content: bytes, kind: str = "application/json") -> None:
                self.send_response(status)
                self.send_header("Content-Type", kind)
                self.send_header("Content-Length", str(len(content)))
                self.end_headers()
                self.wfile.write(content)

            def do_GET(self) -> None:
                self.send(200, json.dumps({"object": "list", "data": [{"id": m} for m in MODELS.values()]}).encode())

            def do_POST(self) -> None:
                route = urlsplit(self.path).path
                try:
                    request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                    expected = KEY if route.startswith("/v1/messages") else "Bearer " + KEY
                    header = "x-api-key" if route.startswith("/v1/messages") else "Authorization"
                    rewritten = self.headers.get(header) == expected
                    record = {"path": route, "model": request.get("model"), "credential_rewritten": rewritten}
                    fixture.requests.append(record)
                    with log.open("a") as stream:
                        stream.write(json.dumps(record) + "\n")
                    if not rewritten:
                        raise ValueError("The provider did not receive the substituted fixture credential")
                    if len(fixture.requests) > 64:
                        raise ValueError("OpenShell fixture request limit exceeded")
                    if route == "/v1/messages/count_tokens":
                        self.send(200, b'{"input_tokens": 1}')
                        return
                    if route == "/v1/responses":
                        events = PROTOCOL.response_events(request)
                        if not request.get("stream"):
                            payload = json.dumps(events[-1]["response"]).replace('"pong"', json.dumps(MARKER))
                            self.send(200, payload.encode())
                            return
                        payload = "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events)
                    elif route == "/v1/messages":
                        events = PROTOCOL.anthropic_events(request)
                        if not request.get("stream"):
                            message = {
                                **events[0][1]["message"],
                                "content": [{"type": "text", "text": MARKER}],
                                "stop_reason": "end_turn",
                                "usage": {"input_tokens": 1, "output_tokens": 1},
                            }
                            self.send(200, json.dumps(message).encode())
                            return
                        payload = "".join(f"event: {name}\ndata: {json.dumps(e)}\n\n" for name, e in events)
                    else:
                        raise ValueError(f"Unexpected fixture route: {route}")
                    # Only the response text changes; the shared protocol framing stays intact.
                    self.send(200, payload.replace('"pong"', json.dumps(MARKER)).encode(), "text/event-stream")
                except (ValueError, KeyError) as error:
                    fixture.errors.append(str(error))
                    self.send(401, b'{"error":{"type":"authentication_error","message":"Fixture request rejected"}}')

        self.server = ThreadingHTTPServer(("0.0.0.0", 0), Handler)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(certificate, key)
        self.server.socket = context.wrap_socket(self.server.socket, server_side=True)
        self.url = f"https://{host}:{self.server.server_port}"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def start(self) -> None:
        self.thread.start()

    def close(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)

    def count(self, route: str) -> int:
        return sum(r["path"] == route for r in self.requests)


class Services:
    def __init__(self, stack: contextlib.ExitStack, folder: Path, environment: dict[str, str]):
        self.stack, self.folder, self.environment = stack, folder, environment

    def start(self, name: str, arguments: list[str], environment: dict[str, str] | None = None) -> subprocess.Popen:
        log = self.stack.enter_context((self.folder / f"{name}.log").open("wb"))
        process = subprocess.Popen(
            arguments,
            env=environment or self.environment,
            stdout=log,
            stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL,
            start_new_session=True,
        )

        def stop() -> None:
            with contextlib.suppress(ProcessLookupError):
                os.killpg(process.pid, signal.SIGTERM)
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                pass
            with contextlib.suppress(ProcessLookupError):
                os.killpg(process.pid, signal.SIGKILL)
            process.wait()

        self.stack.callback(stop)
        return process


def free_port() -> int:
    with socket.socket() as connection:
        connection.bind(("127.0.0.1", 0))
        return connection.getsockname()[1]


def wait_until(check: Any, process: subprocess.Popen, timeout: int = 180) -> None:
    deadline = time.monotonic() + timeout
    while process.poll() is None and time.monotonic() < deadline:
        try:
            if check():
                return
        except (OSError, ValueError):
            pass
        time.sleep(1)
    raise ValueError("OpenShell/Phoenix service did not become ready; inspect its service log")


def run(scenario: dict[str, Any], version: str, cli: Path | None, folder: Path, contracts: Any) -> dict[str, Any]:
    folder.mkdir()
    result: dict[str, Any] = {"case": "openshell", "status": "failed", "version": version, "variants": []}
    started = time.monotonic()
    if host_platform() not in PLATFORMS:
        result.update(status="skipped", reason="OpenShell guide execution requires a Linux Docker host")
        (folder / "result.json").write_text(json.dumps(result, indent=2) + "\n")
        return result
    environment = {
        k: v
        for k, v in shell.clean_environment().items()
        if not k.startswith(("OPENSHELL_", "OTEL_", "PHOENIX_", "ARIZE_"))
    }
    for tool in (
        "docker",
        "openssl",
        "uv",
        "openshell",
        "openshell-gateway",
        "openshell-driver-docker",
        "openshell-prover",
    ):
        if not shutil.which(tool, path=environment["PATH"]):
            result["error"] = f"Missing OpenShell execution prerequisite: {tool}"
            (folder / "result.json").write_text(json.dumps(result, indent=2) + "\n")
            return result
    assert cli is not None
    namespace = "relay-qs-" + uuid4().hex[:10]
    image = namespace + ":candidate"
    blocks = {b["id"]: b for b in scenario["blocks"]}
    if set(blocks) != BLOCKS:
        raise ValueError("The OpenShell guide's blocks changed; review its unattended adapter")
    original_image = re.search(r"docker build -t (\S+)", blocks["build-image"]["content"])
    if original_image is None:
        raise ValueError("The OpenShell image build block changed")
    built = False
    with tempfile.TemporaryDirectory(prefix="relay-openshell-") as temporary:
        work = Path(temporary)
        environment.update(
            XDG_CONFIG_HOME=str(work / ".config"),
            XDG_DATA_HOME=str(work / ".data"),
            XDG_STATE_HOME=str(work / ".state"),
            XDG_RUNTIME_DIR=str(work / ".run"),
            OPENSHELL_GATEWAY="openshell",
            OPENSHELL_LOCAL_TLS_DIR=str(work / "gateway-tls"),
            OPENAI_API_KEY=KEY,
            ANTHROPIC_API_KEY=KEY,
            UV_PYTHON=sys.executable,
            PYTHONUTF8="1",
            PYTHONIOENCODING="utf-8",
        )
        (work / ".run").mkdir(mode=0o700)

        def execute(label: str, content: str, cwd: Path = work, timeout: int = 180, output: Path = folder) -> None:
            print(f"OpenShell [{output.name}]: {label}", flush=True)
            shell.execute(
                content, cwd, environment, output / f"{label}.stdout.log", output / f"{label}.stderr.log", timeout
            )

        try:
            # The public verifier deliberately uses this local Phoenix endpoint.
            with socket.socket() as check:
                check.bind(("127.0.0.1", 6006))
            execute("docker-version", "docker version --format '{{.Server.Version}}'")
            for binary in ("openshell", "openshell-gateway"):
                execute(binary + "-version", binary + " --version")
                if (folder / f"{binary}-version.stdout.log").read_text().strip().split()[-1] != scenario["requires"][
                    "openshell"
                ]:
                    raise ValueError("Installed OpenShell tools differ from the guide pin")
            # Native bootstrap supplies both mTLS and launch-scoped JWT signing.
            # PKI stays in the private work directory, outside uploaded artifacts.
            execute(
                "gateway-certificates",
                shell.command("openshell-gateway", "generate-certs", "--output-dir", work / "gateway-tls"),
            )
            tool_path = shutil.which("openshell", path=environment["PATH"])
            assert tool_path is not None
            tools = Path(tool_path)
            manifest = tools.parent / "openshell-tools.json"
            dependencies = {
                "openshell": scenario["requires"]["openshell"],
                "relay_binary_sha256": sha256(cli),
                "docker": (folder / "docker-version.stdout.log").read_text().strip(),
                "tools": json.loads(manifest.read_text()) if manifest.is_file() else {"cli_sha256": sha256(tools)},
                "phoenix": "21.0.0",
            }
            (folder / "dependencies.json").write_text(json.dumps(dependencies, indent=2) + "\n")
            execute("docker-bridge", "docker network inspect bridge --format '{{(index .IPAM.Config 0).Gateway}}'")
            host = (folder / "docker-bridge.stdout.log").read_text().strip()
            ipaddress.IPv4Address(host)
            cert, key = work / "fixture.crt", work / "fixture.key"
            execute(
                "fixture-certificate",
                shell.command(
                    "openssl",
                    "req",
                    "-x509",
                    "-newkey",
                    "rsa:2048",
                    "-nodes",
                    "-days",
                    "1",
                    "-keyout",
                    key,
                    "-out",
                    cert,
                    "-subj",
                    "/CN=OpenShell Quick Start fixture",
                    "-addext",
                    "basicConstraints=critical,CA:TRUE",
                    "-addext",
                    "keyUsage=critical,keyCertSign,cRLSign,digitalSignature,keyEncipherment",
                    "-addext",
                    "subjectAltName=IP:" + host,
                ),
            )
            key.chmod(0o600)
            # Rustls rejects a CA certificate used directly as a TLS server leaf.
            # Keep the trust anchor separate from the server-auth certificate.
            leaf, leaf_key = work / "fixture-leaf.crt", work / "fixture-leaf.key"
            extensions = work / "fixture-leaf.ext"
            extensions.write_text(
                "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\n"
                "extendedKeyUsage=serverAuth\nsubjectAltName=IP:" + host + "\n"
            )
            execute(
                "fixture-leaf-request",
                shell.command(
                    "openssl",
                    "req",
                    "-newkey",
                    "rsa:2048",
                    "-nodes",
                    "-keyout",
                    leaf_key,
                    "-out",
                    work / "fixture.csr",
                    "-subj",
                    "/CN=OpenShell Quick Start fixture",
                ),
            )
            execute(
                "fixture-leaf-certificate",
                shell.command(
                    "openssl",
                    "x509",
                    "-req",
                    "-in",
                    work / "fixture.csr",
                    "-CA",
                    cert,
                    "-CAkey",
                    key,
                    "-CAcreateserial",
                    "-days",
                    "1",
                    "-extfile",
                    extensions,
                    "-out",
                    leaf,
                ),
            )
            leaf_key.chmod(0o600)
            with contextlib.ExitStack() as stack:
                fixture = ModelFixture(host, leaf, leaf_key, folder / "provider.jsonl")
                fixture.start()
                stack.callback(fixture.close)
                services = Services(stack, folder, environment)
                phoenix_env = dict(
                    environment,
                    PHOENIX_HOST="127.0.0.1",
                    PHOENIX_WORKING_DIR=str(work / "phoenix"),
                    UV_PYTHON_DOWNLOADS="automatic",
                )
                phoenix = services.start(
                    "phoenix",
                    ["uvx", "--python", "3.12", "--from", "arize-phoenix==21.0.0", "phoenix", "serve"],
                    phoenix_env,
                )

                def phoenix_ready() -> bool:
                    with urllib.request.urlopen("http://127.0.0.1:6006/", timeout=2) as response:
                        return response.status == 200

                wait_until(phoenix_ready, phoenix, 300)
                driver = shutil.which("openshell-driver-docker", path=environment["PATH"])
                assert driver is not None
                config = blocks["agent-trace-relay"]["content"].replace(
                    'compute_driver = "docker"',
                    f'compute_driver = "docker"\nname = "openshell"\nbind_address = "127.0.0.1:{free_port()}"\n'
                    f"driver_dir = {json.dumps(str(Path(driver).parent))}",
                )
                config += f"\n[openshell.supervisor.network]\nadditional_ca_bundle = {json.dumps(str(cert))}\n"
                config += (
                    f'\n[openshell.drivers.docker]\nsandbox_label = "{namespace}"\nsupervisor_network_mode = "host"\n'
                )
                gateway_config = work / "gateway.toml"
                gateway_config.write_text(config)
                port = tomllib.loads(config)["openshell"]["gateway"]["bind_address"].rsplit(":", 1)[1]
                gateway = services.start("gateway", ["openshell-gateway", "--config", str(gateway_config)])

                def listener_ready() -> bool:
                    with socket.create_connection(("127.0.0.1", int(port)), timeout=1):
                        return True

                wait_until(listener_ready, gateway)
                execute(
                    "gateway-register",
                    shell.command(
                        "openshell", "gateway", "add", f"https://127.0.0.1:{port}", "--name", "openshell", "--local"
                    ),
                )

                def gateway_ready() -> bool:
                    execute("gateway-ready", "openshell status", timeout=10)
                    return True

                wait_until(gateway_ready, gateway)
                for agent, model in MODELS.items():
                    destination = folder / agent
                    destination.mkdir()
                    agent_work = work / agent
                    agent_work.mkdir()
                    project = agent_work / scenario["cwd"]
                    name = f"rqs-{agent}-{uuid4().hex[:6]}"
                    variant: dict[str, Any] = {"agent": agent, "status": "failed", "commands": [], "samples": {}}
                    result["variants"].append(variant)
                    provider = "relay-quickstart-" + ("openai" if agent == "codex" else "anthropic")
                    route = "/v1/responses" if agent == "codex" else "/v1/messages"
                    environment.update(AGENT=agent, MODEL=model, MODEL_HOST=host, MODEL_PATH=route, PROVIDER=provider)
                    created = False
                    baseline = 0
                    try:
                        for block in scenario["blocks"]:
                            identifier, content = block["id"], block["content"]
                            variant["block"] = identifier
                            cwd = agent_work / block["cwd"]
                            if block["role"] == "file":
                                path = cwd / block["path"]
                                path.parent.mkdir(parents=True, exist_ok=True)
                                if identifier == "dockerfile":
                                    content = selected_dockerfile(content, version)
                                    shutil.copy2(cli, cwd / "selected-nemo-relay")
                                elif identifier == "relay-config":
                                    content = content.replace("https://api.openai.com/v1", fixture.url + "/v1").replace(
                                        "https://api.anthropic.com", fixture.url
                                    )
                                elif identifier in {"openai-profile", "anthropic-profile"}:
                                    content = (
                                        content.replace("api.openai.com", host)
                                        .replace("api.anthropic.com", host)
                                        .replace("port: 443", f"port: {fixture.server.server_port}")
                                    )
                                path.write_text(content)
                                variant["samples"][block["path"]] = {
                                    "original_sha256": hashlib.sha256(block["content"].encode()).hexdigest(),
                                    "executed_sha256": sha256(path),
                                }
                                continue
                            if block["role"] == "expected":
                                continue
                            reason = "verbatim"
                            if identifier in {"phoenix", "agent-trace-relay", "restart-gateway", "select-gateway"}:
                                reason = (
                                    "Dedicated private gateway, destination CA, and Phoenix provisioned by the adapter"
                                )
                                content = None
                            elif identifier == ("select-claude" if agent == "codex" else "select-codex"):
                                reason, content = "Other documented agent alternative", None
                            elif identifier.startswith("select-"):
                                content = content.replace("YOUR_OPENAI_MODEL_ID", model).replace(
                                    "YOUR_ANTHROPIC_MODEL_ID", model
                                )
                                content = content.replace("api.openai.com", host).replace("api.anthropic.com", host)
                                reason = "Fixture provider/model, retaining the documented credential profile"
                            else:
                                content = re.sub(
                                    r"(?<![\w-])relay-openshell(?![\w-])",
                                    name,
                                    content.replace(original_image[1], image),
                                )
                                # The fixture's TLS listener uses a free port, not the vendor's 443.
                                content = content.replace(
                                    "$MODEL_HOST:443:", f"$MODEL_HOST:{fixture.server.server_port}:"
                                )
                                if content != block["content"]:
                                    reason = "Unique owned resources and fixture endpoint"
                            if identifier == "build-image" and built:
                                reason, content = "Reuse the identical candidate image for the other agent", None
                            if identifier == "create-sandbox":
                                assert content is not None
                                content = content.replace(
                                    "--detach", "--env CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 --detach"
                                )
                            if identifier == "blocked-call":
                                assert content is not None
                                content = (
                                    "set +e\n" + content + '\nblocked_status=$?\nset -e\ntest "$blocked_status" -ne 0\n'
                                )
                                reason = "Expected nonzero agent exit; original receipts/decisions are verified below"
                            variant["commands"].append(
                                {
                                    "id": identifier,
                                    "original": block["content"],
                                    "executed": content,
                                    "adaptation": reason,
                                }
                            )
                            if content is None:
                                continue
                            execute(identifier, content, cwd, block.get("timeout_seconds", 180), destination)
                            if identifier == "build-image":
                                built = True
                                execute(
                                    "candidate-version",
                                    shell.command("docker", "run", "--rm", image, "nemo-relay", "--version"),
                                    output=destination,
                                )
                                if (destination / "candidate-version.stdout.log").read_text().strip().split()[
                                    -1
                                ] != version:
                                    raise ValueError("The container does not contain the selected Relay candidate")
                            if identifier == "create-sandbox":
                                created = True
                            if identifier == "allowed-call":
                                if MARKER not in (destination / "allowed-call.stdout.log").read_text():
                                    raise ValueError("The real agent did not return the expected model response")
                                if fixture.count(route) == 0 or fixture.errors:
                                    raise ValueError("The real agent did not complete an authenticated fixture request")
                            if identifier == "deny-rule":
                                baseline = fixture.count(route)
                            if identifier == "blocked-call" and fixture.count(route) != baseline:
                                raise ValueError("A policy-blocked model request reached the upstream provider")
                            if identifier == "verify":
                                contracts.verify(
                                    scenario, agent_work, (destination / "verify.stdout.log").read_text(), {}
                                )
                                with urllib.request.urlopen(
                                    "http://127.0.0.1:6006/v1/projects/relay-openshell-quickstart/spans?limit=1000",
                                    timeout=10,
                                ) as response:
                                    spans = json.load(response)["data"]
                                receipts = [
                                    {"scope_id": s.get("attributes", {}).get("nemo_relay.uuid"), **e["attributes"]}
                                    for s in spans
                                    for e in s.get("events", [])
                                    if e.get("name") == "openshell.request.receipt"
                                ]
                                (destination / "phoenix-receipts.json").write_text(
                                    json.dumps(receipts, indent=2) + "\n"
                                )
                            if identifier == "cleanup":
                                created = False
                        variant.update(status="passed", block="complete")
                    except (ValueError, OSError, KeyError, subprocess.SubprocessError) as error:
                        variant["error"] = str(error)
                    finally:
                        if created:
                            if variant["status"] == "failed":
                                try:
                                    execute(
                                        "collect-failure-evidence",
                                        blocks["collect-evidence"]["content"].replace("relay-openshell", name),
                                        cwd=project,
                                        timeout=60,
                                        output=destination,
                                    )
                                except (ValueError, OSError, subprocess.SubprocessError) as error:
                                    variant["evidence_error"] = str(error)
                            try:
                                execute(
                                    "cleanup-after-failure",
                                    shell.command("openshell", "sandbox", "delete", name),
                                    timeout=60,
                                    output=destination,
                                )
                            except (ValueError, OSError, subprocess.SubprocessError) as error:
                                variant["cleanup_error"] = str(error)
                        if project.exists():
                            evidence = destination / "workspace" / scenario["cwd"]
                            evidence.mkdir(parents=True)
                            if (project / "logs").exists():
                                shutil.copytree(project / "logs", evidence / "logs")
                        (destination / "result.json").write_text(json.dumps(variant, indent=2) + "\n")
                result["provider"] = {"requests": fixture.requests, "errors": fixture.errors}
                result["status"] = "passed" if all(v["status"] == "passed" for v in result["variants"]) else "failed"
        except (ValueError, OSError, KeyError, subprocess.SubprocessError) as error:
            result["error"] = str(error)
        finally:
            try:
                # No global prune or host-service changes: remove only this run's labels/tag.
                ids = subprocess.check_output(
                    ["docker", "ps", "-aq", "--filter", f"label=openshell.ai/sandbox-namespace={namespace}"],
                    env=environment,
                    text=True,
                    timeout=30,
                ).split()
                if ids:
                    subprocess.run(
                        ["docker", "rm", "-f", *ids], env=environment, capture_output=True, check=True, timeout=60
                    )
                if built:
                    subprocess.run(
                        ["docker", "image", "rm", image], env=environment, capture_output=True, check=True, timeout=60
                    )
            except (OSError, subprocess.SubprocessError) as error:
                result.update(status="failed", cleanup_error=str(error))
            result["seconds"] = round(time.monotonic() - started, 3)
            (folder / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    return result
