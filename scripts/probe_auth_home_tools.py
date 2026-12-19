#!/usr/bin/env python3
"""Exercise native code-mode and shell tools using a local mock, without credentials."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


CALL_ID = "auth-home-tool-probe"
MARKER = "auth_home_shell_probe_passed"


def stream(events):
    return "".join(
        f"event: {event['type']}\ndata: {json.dumps(event)}\n\n" for event in events
    ).encode()


def completed(identifier):
    return {"type": "response.completed", "response": {"id": identifier}}


def probe(binary, missing_host=False, check_kuzylaunch=False):
    requests = []
    commands = [f"printf {MARKER}"]
    if check_kuzylaunch:
        commands.append("kuzylaunch switch-auth --help")
    source = 'store("answer", 42); text(load("answer")); ' + "".join(
        "text(JSON.stringify(await tools.exec_command("
        + json.dumps({"cmd": command, "login": False})
        + ")));"
        for command in commands
    )
    responses = [
        stream([
            {"type": "response.created", "response": {"id": "probe-tools"}},
            {"type": "response.output_item.done", "item": {
                "type": "custom_tool_call", "call_id": CALL_ID,
                "name": "exec", "input": source,
            }},
            completed("probe-tools"),
        ]),
        stream([
            {"type": "response.output_item.done", "item": {
                "type": "message", "role": "assistant", "id": "probe-done",
                "content": [{"type": "output_text", "text": "probe done"}],
            }},
            completed("probe-done"),
        ]),
    ]

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_args):
            pass

        def do_POST(self):
            body = self.rfile.read(int(self.headers.get("Content-Length", "0")))
            if self.path != "/v1/responses" or len(requests) >= len(responses):
                self.send_error(404)
                return
            requests.append(json.loads(body))
            payload = responses[len(requests) - 1]
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

    with tempfile.TemporaryDirectory(prefix="codex-tools-probe-") as temporary:
        root = Path(temporary)
        home, auth = root / "home", root / "auth"
        home.mkdir()
        auth.mkdir()
        selected = binary
        if missing_host:
            isolated_bin = root / "bin"
            isolated_bin.mkdir()
            selected = isolated_bin / "codex"
            try:
                os.link(binary, selected)
            except OSError:
                shutil.copy2(binary, selected)
        server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        port = server.server_address[1]
        (home / "config.toml").write_text(f'''
model = "mock-model"
model_provider = "mock_provider"
approval_policy = "never"
sandbox_mode = "workspace-write"
suppress_unstable_features_warning = true

[model_providers.mock_provider]
name = "Local companion probe"
base_url = "http://127.0.0.1:{port}/v1"
wire_api = "responses"
requires_openai_auth = false
supports_websockets = false
request_max_retries = 0
stream_max_retries = 0

[features]
code_mode_only = true
code_mode_host = true
memories = false
apps = false
plugins = false
recommended_plugins = false
tool_suggest = false

[analytics]
enabled = false

[otel]
exporter = "none"
trace_exporter = "none"
metrics_exporter = "none"
''')
        env = os.environ.copy()
        for key in list(env):
            if key.startswith(("OPENAI_", "CODEX_")) or key == "BASH_ENV":
                env.pop(key)
        env.update(
            CODEX_HOME=str(home), CODEX_AUTH_HOME=str(auth),
            NO_PROXY="127.0.0.1,localhost", no_proxy="127.0.0.1,localhost",
        )
        try:
            result = subprocess.run(
                [str(selected), "exec", "--ephemeral", "--skip-git-repo-check",
                 "--no-subagents", "--json", "Run the local tool probe."],
                cwd=root, env=env, capture_output=True, text=True, timeout=60,
            )
        finally:
            server.shutdown()
            server.server_close()
            worker.join(timeout=2)
        outputs = [
            item.get("output")
            for request in requests
            for item in request.get("input", [])
            if item.get("type") == "custom_tool_call_output"
            and item.get("call_id") == CALL_ID
        ]
        output = json.dumps(outputs)
        texts = []
        for value in outputs:
            if isinstance(value, str):
                texts.append(value)
            elif isinstance(value, list):
                texts.extend(
                    item["text"] for item in value
                    if isinstance(item, dict) and isinstance(item.get("text"), str)
                )
        executions = []
        for text in texts:
            try:
                value = json.loads(text)
            except json.JSONDecodeError:
                continue
            if isinstance(value, dict) and "exit_code" in value and "output" in value:
                executions.append(value)
        diagnostic = output + result.stderr
        if missing_host:
            success = (
                MARKER not in output and "codex-code-mode-host" in diagnostic
                and ("not found" in diagnostic or "unavailable" in diagnostic)
            )
        else:
            success = (
                result.returncode == 0 and "42" in texts
                and len(requests) == 2
                and any(
                    item["exit_code"] == 0 and item["output"].strip() == MARKER
                    for item in executions
                )
            )
            if check_kuzylaunch:
                success = success and any(
                    item["exit_code"] == 0 and "switch-auth" in item["output"]
                    and "--ping" in item["output"]
                    for item in executions
                )
        if not success:
            raise RuntimeError(
                f"tool probe failed (missing_host={missing_host}, "
                f"exit={result.returncode}, requests={len(requests)}): "
                f"{diagnostic[-6000:]}"
            )
        return {"case": "missing-host" if missing_host else "installed-host", "passed": True}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--check-kuzylaunch", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = [
        probe(binary, missing_host=True),
        probe(binary, check_kuzylaunch=args.check_kuzylaunch),
    ]
    print(json.dumps({
        "cases": cases, "real_credentials_used": False,
        "real_inference_started": False, "default_command_changed": False,
        "kuzylaunch_help_checked": args.check_kuzylaunch,
        "profiles_switched": False, "pings_sent": False,
    }, indent=2))
