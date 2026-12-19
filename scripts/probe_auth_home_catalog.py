#!/usr/bin/env python3
"""Read a native model catalog in temporary state; never starts an inference turn."""

import argparse
import json
import os
from pathlib import Path
import queue
import subprocess
import tempfile
import threading
import time


def catalog(binary: Path, auth_home: Path, label: str) -> dict:
    with tempfile.TemporaryDirectory(prefix="codex-auth-catalog-") as temporary:
        root = Path(temporary)
        env = os.environ.copy()
        for key in (
            "OPENAI_API_KEY", "CODEX_API_KEY", "CODEX_ACCESS_TOKEN",
            "OPENAI_FEDERATION_RULE_ID", "OPENAI_IDENTITY_TOKEN_FILE",
            "OPENAI_IDENTITY_TOKEN_SOURCE", "OPENAI_SPIFFE_AUDIENCE",
            "OPENAI_SPIFFE_ID", "OPENAI_WORKLOAD_IDENTITY_CONTEXT",
            "CODEX_HOME", "CODEX_SQLITE_HOME", "CODEX_AUTH_HOME",
        ):
            env.pop(key, None)
        env.update(CODEX_HOME=str(root), CODEX_AUTH_HOME=str(auth_home))
        version = subprocess.run(
            [str(binary), "--version"], env=env, cwd=root,
            capture_output=True, text=True, timeout=10, check=True,
        ).stdout.strip()
        messages = queue.Queue()
        with (root / "stderr.log").open("w") as errors:
            process = subprocess.Popen(
                [str(binary), "-c", 'cli_auth_credentials_store="file"',
                 "-c", "features.recommended_plugins=false",
                 "-c", "features.tool_suggest=false", "app-server", "--listen", "stdio://"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errors,
                text=True, bufsize=1, cwd=root, env=env,
            )

            def receive():
                for line in process.stdout:
                    try:
                        messages.put(json.loads(line))
                    except json.JSONDecodeError:
                        continue
                messages.put(None)

            threading.Thread(target=receive, daemon=True).start()

            def request(request_id, method, params):
                process.stdin.write(json.dumps({
                    "id": request_id, "method": method, "params": params,
                }) + "\n")
                process.stdin.flush()
                deadline = time.monotonic() + 90
                while True:
                    item = messages.get(timeout=max(0.01, deadline - time.monotonic()))
                    if item is None:
                        raise RuntimeError("app-server exited before the response")
                    if item.get("id") != request_id:
                        continue
                    if "error" in item:
                        raise RuntimeError(f"{method} failed with RPC code {item['error'].get('code')}")
                    return item["result"]

            try:
                request(1, "initialize", {"clientInfo": {
                    "name": "auth-home-catalog-check", "title": "Auth-home catalog check", "version": "1.0",
                }})
                process.stdin.write(json.dumps({"method": "initialized"}) + "\n")
                process.stdin.flush()
                result = request(2, "model/list", {"limit": 100, "includeHidden": False})
                models = [item["model"] for item in result["data"]]
                cache_path = root / "models_cache.json"
                cached = json.loads(cache_path.read_text()) if cache_path.exists() else {}
                return {
                    "profile": label, "binary_version": version,
                    "catalog_client_version": cached.get("client_version"),
                    "models": models, "state_was_temporary": True,
                    "inference_started": False,
                }
            finally:
                if process.stdin and not process.stdin.closed:
                    process.stdin.close()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.terminate()
                    try:
                        process.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--auth-home", type=Path, required=True)
    parser.add_argument("--label", required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(catalog(args.binary.resolve(strict=True), args.auth_home.resolve(strict=True), args.label), indent=2))
    except Exception as error:
        print(json.dumps({"profile": args.label, "error": type(error).__name__, "inference_started": False}))
        raise SystemExit(1)
