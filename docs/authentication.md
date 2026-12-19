# Authentication

For information about Codex CLI authentication, see [this documentation](https://developers.openai.com/codex/auth).

## Separate CLI credential storage

Set `CODEX_AUTH_HOME` to select a persistent CLI credential namespace independently
of `CODEX_HOME`. This is useful when separate Codex processes need different
ChatGPT accounts while keeping their existing configuration and transcripts.

```sh
mkdir -p "$HOME/.codex-accounts/work"
CODEX_AUTH_HOME="$HOME/.codex-accounts/work" codex login
CODEX_AUTH_HOME="$HOME/.codex-accounts/work" codex
```

The override must be an absolute path to an existing directory. Codex resolves
symlinks through the filesystem and rejects empty, relative, missing, or non-directory
overrides rather than falling back to the default credentials. Create the directory
before signing in. The selected storage instance keeps its resolved namespace.

For `cli_auth_credentials_store = "file"`, credentials and their locks live in
that directory. The `keyring` and `auto` modes also use it to identify their
keyring namespace and any fallback file. Login, token refresh, and logout all
operate on the selected namespace. `ephemeral` remains in-memory and ignores
`CODEX_AUTH_HOME`.

The local TUI uses an embedded backend instead of automatically attaching to or
starting a shared background daemon when this variable is present. Package updates
also leave the shared daemon alone. For a foreground `codex app-server`, set the
variable in that server's environment. With an explicit remote connection, the
server's environment and credentials are authoritative; setting the variable only
on a remote client does not select the server's account.

When the variable is unset, credential storage behaves as before. Other Codex
state, including configuration, session transcripts, history, skills, SQLite
databases, and MCP credentials, continues to use its existing locations. This is
credential selection, not filesystem or user isolation. Existing environment-based
authentication precedence and managed login/workspace restrictions still apply.

Use the same credential directory for processes assigned to the same account;
do not make independent copies of OAuth refresh tokens. Switching a process to
another directory requires restarting it with the new environment. The override
does not create accounts, change subscription entitlements, or migrate credentials.
