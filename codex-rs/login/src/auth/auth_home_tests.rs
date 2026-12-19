use super::*;
use base64::Engine;
use codex_keyring_store::tests::MockKeyringStore;
use serde_json::json;

const ROOT: &str = "CODEX_AUTH_HOME_TEST_ROOT";
const CASE: &str = "CODEX_AUTH_HOME_TEST_CASE";
const CHILD: &str = "auth::storage::auth_home_tests::auth_home_subprocess";

fn credentials(name: &str) -> anyhow::Result<AuthDotJson> {
    let claims = json!({
        "email": format!("{name}@example.com"),
        "https://api.openai.com/auth": {
            "chatgpt_account_id": name,
            "chatgpt_user_id": name,
        },
    });
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims.to_string());
    Ok(AuthDotJson {
        auth_mode: Some(AuthMode::Chatgpt),
        openai_api_key: None,
        tokens: Some(TokenData {
            id_token: crate::token_data::parse_chatgpt_jwt_claims(&format!("e30.{encoded}.sig"))?,
            access_token: format!("{name}-access"),
            refresh_token: format!("{name}-refresh"),
            oauth_provenance: None,
            login_owner_id: Some(name.into()),
            account_id: Some(name.into()),
        }),
        last_refresh: None,
        agent_identity: None,
        personal_access_token: None,
        bedrock_api_key: None,
        bedrock_access_keys: None,
    })
}

fn run_case(case: &str) -> anyhow::Result<()> {
    let root = tempfile::tempdir()?;
    let home = root.path().join("codex");
    let selected = root.path().join("selected");
    std::fs::create_dir_all(home.join("sessions"))?;
    std::fs::create_dir(&selected)?;
    let original = serde_json::to_vec(&credentials("default")?)?;
    std::fs::write(home.join("auth.json"), &original)?;
    std::fs::write(home.join("sessions/unchanged.jsonl"), "existing transcript")?;
    let output = codex_utils_process::background_command(std::env::current_exe()?)
        .args(["--exact", CHILD, "--nocapture", "--test-threads=1"])
        .env(ROOT, root.path())
        .env(CASE, case)
        .env(
            crate::CODEX_AUTH_HOME_ENV_VAR,
            if case == "invalid" {
                selected.join("missing")
            } else {
                selected.clone()
            },
        )
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    anyhow::ensure!(
        String::from_utf8_lossy(&output.stdout).contains("test result: ok. 1 passed"),
        "the isolated auth-home test did not run"
    );
    assert_eq!(std::fs::read(home.join("auth.json"))?, original);
    assert_eq!(
        std::fs::read_to_string(home.join("sessions/unchanged.jsonl"))?,
        "existing transcript"
    );
    assert!(!home.join("auth.lock").exists());
    assert!(!home.join("auth.json.lock").exists());
    Ok(())
}

#[test]
fn auth_home_file_login_refresh_logout_and_locks() -> anyhow::Result<()> {
    run_case("file")
}

#[test]
fn auth_home_keyring_namespace_and_logout_are_isolated() -> anyhow::Result<()> {
    run_case("keyring")
}

#[test]
fn auth_home_auto_namespace_is_isolated() -> anyhow::Result<()> {
    run_case("auto")
}

#[test]
fn auth_home_auto_fallback_uses_only_the_selected_file() -> anyhow::Result<()> {
    run_case("auto-file")
}

#[test]
fn auth_home_ephemeral_ignores_the_persistent_override() -> anyhow::Result<()> {
    run_case("ephemeral")
}

#[test]
fn auth_home_missing_codex_home_does_not_skip_logout() -> anyhow::Result<()> {
    run_case("missing-codex-home")
}

#[test]
fn auth_home_invalid_override_never_uses_default_credentials() -> anyhow::Result<()> {
    run_case("invalid")
}

// Each environment override is confined to a child process, not the test runner.
#[test]
fn auth_home_subprocess() -> anyhow::Result<()> {
    let Some(root) = std::env::var_os(ROOT) else {
        return Ok(());
    };
    let root = PathBuf::from(root);
    let home = root.join("codex");
    let selected = root.join("selected").canonicalize()?;
    let case = std::env::var(CASE)?;
    if case == "auto-file" {
        for kind in [
            AuthKeyringBackendKind::Direct,
            AuthKeyringBackendKind::Secrets,
        ] {
            let auth = credentials("fallback")?;
            FileAuthStorage::new(selected.clone()).save(&auth)?;
            let storage = create_auth_storage_from_env(
                home.clone(),
                AuthCredentialsStoreMode::Auto,
                Arc::new(MockKeyringStore::default()),
                kind,
            )?;
            assert_eq!(storage.load()?, Some(auth));
            assert!(storage.delete()?);
            assert!(!selected.join("auth.json").exists());
        }
        return Ok(());
    }
    if case == "invalid" {
        for mode in [
            AuthCredentialsStoreMode::File,
            AuthCredentialsStoreMode::Keyring,
            AuthCredentialsStoreMode::Auto,
        ] {
            let result = create_auth_storage_from_env(
                home.clone(),
                mode,
                Arc::new(MockKeyringStore::default()),
                AuthKeyringBackendKind::Direct,
            );
            assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::NotFound);
        }
        assert!(
            super::super::save_auth(
                &home,
                &credentials("selected")?,
                AuthCredentialsStoreMode::File,
                AuthKeyringBackendKind::Direct
            )
            .is_err()
        );
        let memory = create_auth_storage(
            home,
            AuthCredentialsStoreMode::Ephemeral,
            AuthKeyringBackendKind::Direct,
        )?;
        assert!(memory.load()?.is_none());
        assert!(!selected.join("missing").exists());
        return Ok(());
    }
    if case == "missing-codex-home" {
        let missing_home = root.join("missing");
        super::super::save_auth(
            &missing_home,
            &credentials("selected")?,
            AuthCredentialsStoreMode::File,
            AuthKeyringBackendKind::Direct,
        )?;
        assert!(super::super::logout(
            &missing_home,
            AuthCredentialsStoreMode::File,
            AuthKeyringBackendKind::Direct
        )?);
        assert!(!missing_home.exists());
        assert!(!selected.join("auth.json").exists());
        return Ok(());
    }
    let mode = match case.as_str() {
        "file" => AuthCredentialsStoreMode::File,
        "keyring" => AuthCredentialsStoreMode::Keyring,
        "auto" => AuthCredentialsStoreMode::Auto,
        "ephemeral" => AuthCredentialsStoreMode::Ephemeral,
        _ => anyhow::bail!("unknown case"),
    };
    for kind in [
        AuthKeyringBackendKind::Direct,
        AuthKeyringBackendKind::Secrets,
    ] {
        let keyring: Arc<dyn KeyringStore> = Arc::new(MockKeyringStore::default());
        let storage = create_auth_storage_from_env(home.clone(), mode, keyring.clone(), kind)?;
        if mode == AuthCredentialsStoreMode::Ephemeral {
            assert_eq!(storage.home(), home);
            storage.save(&credentials("memory")?)?;
            assert!(!selected.join("auth.json").exists());
            assert!(!selected.join("auth.lock").exists());
            assert!(!selected.join("auth.json.lock").exists());
            assert!(storage.delete()?);
            continue;
        }
        assert_eq!(storage.home(), selected);
        {
            let _guard = storage.lock_for_write()?;
            let lock = OpenOptions::new()
                .read(true)
                .write(true)
                .open(selected.join("auth.lock"))?;
            assert!(matches!(
                lock.try_lock(),
                Err(std::fs::TryLockError::WouldBlock)
            ));
        }
        storage.saved_accounts.set_enabled(true);
        let first = credentials("selected")?;
        let other = credentials("saved")?;
        storage.save(&first)?;
        storage.edit_sessions(&mut |doc| doc.as_mut().unwrap().add(other.clone(), vec![]))?;
        let mut refreshed = first.clone();
        refreshed.tokens.as_mut().unwrap().access_token = "refreshed-access".into();
        storage.compare_and_save(&first, &refreshed)?;
        assert_eq!(storage.load()?, Some(refreshed.clone()));
        assert_eq!(storage.sessions()?.unwrap().other_sessions.len(), 1);
        assert!(storage.compare_and_save(&first, &first).is_err());
        let same_account = create_auth_storage_from_env(
            root.join("another-codex-home"),
            mode,
            keyring.clone(),
            kind,
        )?;
        assert_eq!(same_account.load()?, Some(refreshed));
        let default_account = create_auth_storage_with_store(home.clone(), mode, keyring, kind);
        assert_ne!(default_account.load()?, storage.load()?);
        assert!(selected.join("auth.json.lock").exists());
        assert!(storage.delete()?);
        assert_eq!(storage.load()?, None);
        assert!(!selected.join("auth.json").exists());
    }
    Ok(())
}
