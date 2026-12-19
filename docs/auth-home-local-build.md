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
