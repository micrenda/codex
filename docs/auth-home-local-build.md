# Auth-home local build

This downstream build is based on the official `rust-v0.179.0` tag, peeled
commit `def35dcf1e9d26e96d542cbe87d9db15d088cb6b`, plus the independent
credential-home patch. It is not an official OpenAI release.

The Cargo workspace version is `0.179.0+auth-home.1`. The local suffix identifies
the patch, while model catalog requests use the upstream compatibility version
`0.179.0`. Do not build this branch with the development placeholder `0.0.0`:
that version is also sent to the catalog endpoint, not merely printed by the CLI.

The earlier auth-home build used upstream main at
`8aedba0c4f5e0f52abb8e49388d9cc8b1f84ec1e` and advertised `0.0.0`.
That build fetched a legacy catalog on the test host. The versioned branch
instead uses the exact release base and retains the standard account/plan
identity checks and cache invalidation; it does not override account access,
inject model names, or bypass the server's entitlement decisions.

Credential selection still uses `CODEX_AUTH_HOME` without moving `CODEX_HOME`
or transcripts. The auth-home CLI integration tests verify both reported and
catalog versions as well as independent login stores and transcript preservation.

## Validation

The regression tests cover independent credential stores and a shared state home
switching between synthetic Free and Plus accounts. The catalog fixture requires
the selected account header and `client_version=0.179.0`, including after a
legacy `0.0.0` cache has been left in that state home.

On 2026-12-19, native `model/list` requests with each of the same two existing
logins returned two visible models from the old `0.0.0` binary and nine from
this build. The new catalog included `gpt-6.1-sol` and `gpt-6.3-astra`. This is a
catalog check, not evidence that inference succeeds for every listed model.
Catalog availability remains a server-side decision and can change.

To repeat the bounded check without changing the normal state home:

```sh
python3 scripts/probe_auth_home_catalog.py \
  --binary /absolute/path/to/codex \
  --auth-home /absolute/path/to/selected-auth-home \
  --label selected-profile
```

The probe uses native authentication, temporary state, and metadata requests only.
It prints model names and version numbers, not credentials or account identifiers.
It does not log in, log out, change the default command, or restart an agent.

## Runtime Companion And Tool Smoke Test

Do not install only `bin/codex`: code-mode tools also need an executable
`bin/codex-code-mode-host` beside it. The CLI does not fall back to another
installation's host on PATH. Version and catalog checks do not exercise this
dependency. Missing it prevents shell tools from starting, including commands
that would switch the agent's authentication profile.

The local 2026-12-19 installation retains the source-built GNU CLI and the
unchanged x86-64 musl host from the locally installed official 0.179.0 package.
They communicate over the same release's gRPC protocol. Companion provenance and
checksums are recorded separately from the source-built CLI; the host was not
rebuilt with the authentication patch. It does not select authentication stores.

Before enabling the custom command, exercise its tools rather than relying on
`--version` or a model-list request:

```sh
python3 scripts/probe_auth_home_tools.py \
  --binary /absolute/path/to/custom/bin/codex \
  --check-kuzylaunch
```

This probe first reproduces the failure with an isolated CLI lacking its host,
then verifies native code-mode JavaScript and a nested shell command with the
installed host. The optional launcher check executes only
`kuzylaunch switch-auth --help`; it never switches profiles or schedules a ping.
Model responses come from a loopback mock, using temporary state and no real
credentials or model inference.

This remains a local build, not a fully assembled official package. It relies
on existing system resources for tools such as ripgrep and bubblewrap. For a
redistributable installation, use `scripts/build_codex_package.py` and its full
package smoke tests; do not copy bundled sandbox binaries without matching the
digest embedded in the CLI.
