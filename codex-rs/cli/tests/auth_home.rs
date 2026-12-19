use std::path::Path;

use anyhow::Result;
use predicates::str::contains;

fn command(codex_home: &Path, auth_home: &Path) -> Result<assert_cmd::Command> {
    let mut command = assert_cmd::Command::new(codex_utils_cargo_bin::cargo_bin("codex")?);
    command
        .env("CODEX_HOME", codex_home)
        .env("CODEX_AUTH_HOME", auth_home)
        .env_remove("CODEX_ACCESS_TOKEN")
        .env_remove("CODEX_API_KEY")
        .env_remove("OPENAI_API_KEY");
    Ok(command)
}

#[test]
fn auth_home_release_keeps_the_upstream_catalog_version() -> Result<()> {
    assert_eq!(env!("CARGO_PKG_VERSION"), "0.179.0+auth-home.1");
    assert_eq!(codex_models_manager::client_version_to_whole(), "0.179.0");
    let home = tempfile::tempdir()?;
    let auth = tempfile::tempdir()?;
    command(home.path(), auth.path())?
        .arg("--version")
        .assert()
        .success()
        .stdout(contains("codex-cli 0.179.0+auth-home.1"));
    Ok(())
}

#[test]
fn auth_home_login_status_and_logout_preserve_existing_state() -> Result<()> {
    let home = tempfile::tempdir()?;
    let first = tempfile::tempdir()?;
    let second = tempfile::tempdir()?;
    std::fs::create_dir(home.path().join("sessions"))?;
    let transcript = home.path().join("sessions/existing.jsonl");
    std::fs::write(&transcript, "existing transcript")?;
    let default_auth = br#"{"OPENAI_API_KEY":"sk-default-account"}"#;
    std::fs::write(home.path().join("auth.json"), default_auth)?;

    for (selected, key) in [
        (first.path(), "sk-first-account"),
        (second.path(), "sk-second-account"),
    ] {
        command(home.path(), selected)?
            .args([
                "-c",
                "cli_auth_credentials_store=\"file\"",
                "login",
                "--with-api-key",
            ])
            .write_stdin(key)
            .assert()
            .success();
        let auth: serde_json::Value =
            serde_json::from_slice(&std::fs::read(selected.join("auth.json"))?)?;
        assert_eq!(auth["OPENAI_API_KEY"], key);
        command(home.path(), selected)?
            .args([
                "-c",
                "cli_auth_credentials_store=\"file\"",
                "login",
                "status",
            ])
            .assert()
            .success()
            .stderr(contains("API key configured"));
    }
    let second_before = std::fs::read(second.path().join("auth.json"))?;
    command(home.path(), first.path())?
        .args(["-c", "cli_auth_credentials_store=\"file\"", "logout"])
        .assert()
        .success();
    assert!(!first.path().join("auth.json").exists());
    assert_eq!(
        std::fs::read(second.path().join("auth.json"))?,
        second_before
    );
    assert_eq!(std::fs::read(home.path().join("auth.json"))?, default_auth);
    assert_eq!(std::fs::read_to_string(transcript)?, "existing transcript");
    Ok(())
}

#[test]
fn auth_home_missing_directory_fails_without_overwriting_the_default() -> Result<()> {
    let home = tempfile::tempdir()?;
    let default_auth = br#"{"OPENAI_API_KEY":"sk-default-account"}"#;
    std::fs::write(home.path().join("auth.json"), default_auth)?;
    command(home.path(), &home.path().join("missing"))?
        .args(["login", "--with-api-key"])
        .write_stdin("sk-new-account")
        .assert()
        .failure()
        .stderr(contains("CODEX_AUTH_HOME"));
    assert_eq!(std::fs::read(home.path().join("auth.json"))?, default_auth);
    assert!(!home.path().join("missing").exists());
    Ok(())
}
