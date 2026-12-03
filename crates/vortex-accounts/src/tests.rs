use super::*;

fn account(id: &str, email: &str) -> Account {
    Account {
        id: id.into(),
        email: email.into(),
        plan: "Claude Pro".into(),
        agent: "claude".into(),
    }
}

#[test]
fn an_added_account_has_a_credential_store_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let (id, env) = accounts.reserve("claude").unwrap();
    assert!(id.starts_with("account-"), "{id}");
    let store = dir.path().join("accounts").join(&id);
    assert_eq!(
        env,
        [(
            CREDENTIALS_VAR.to_owned(),
            store.to_string_lossy().into_owned()
        )]
    );
    assert!(store.is_dir());
    accounts.add(account(&id, "a@example.com")).unwrap();
    assert_ne!(accounts.reserve("claude").unwrap().0, id);
}

#[test]
fn added_accounts_are_kept_across_loads() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let (id, _) = accounts.reserve("claude").unwrap();
    accounts.add(account(&id, "a@example.com")).unwrap();
    let again = Accounts::load(dir.path().to_owned()).unwrap();
    assert_eq!(again.added(), [account(&id, "a@example.com")]);
    assert_eq!(again.find(&id), Some(&account(&id, "a@example.com")));
    assert_eq!(
        again
            .find_email("claude", "A@example.com")
            .map(|a| a.id.as_str()),
        Some(id.as_str())
    );
}

#[test]
fn an_unfinished_sign_in_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let (id, _) = accounts.reserve("claude").unwrap();
    accounts.release(&id);
    assert!(!dir.path().join("accounts").join(&id).exists());
    assert_eq!(accounts.added(), Vec::new());
}

#[test]
fn a_damaged_list_is_an_error_not_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(LIST_FILE), "{").unwrap();
    assert!(Accounts::load(dir.path().to_owned()).is_err());
}

#[test]
fn reported_usage_is_kept_across_loads_for_added_accounts_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let (id, _) = accounts.reserve("claude").unwrap();
    accounts.add(account(&id, "a@example.com")).unwrap();
    let known = KnownUsage {
        usage: vortex_agent::Usage {
            session: Some(vortex_agent::UsageWindow {
                percent: 42,
                resets_at: Some(UNIX_EPOCH + std::time::Duration::from_hours(1)),
            }),
            ..vortex_agent::Usage::default()
        },
        reported_at: UNIX_EPOCH,
    };
    accounts.set_usage(&id, known).unwrap();
    accounts.set_usage("account-unknown", known).unwrap();
    let again = Accounts::load(dir.path().to_owned()).unwrap();
    assert_eq!(again.usage(&id), Some(known));
    assert_eq!(again.usage("account-unknown"), None);
}

#[test]
fn damaged_usage_is_forgotten_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(USAGE_FILE), "{").unwrap();
    let accounts = Accounts::load(dir.path().to_owned()).unwrap();
    assert_eq!(accounts.usage("account-1"), None);
}

#[test]
fn accounts_kept_before_codex_are_claudes() {
    let dir = tempfile::tempdir().unwrap();
    let kept = r#"[{"id": "account-1", "email": "a@example.com", "plan": "Claude Pro"}]"#;
    std::fs::write(dir.path().join(LIST_FILE), kept).unwrap();
    let accounts = Accounts::load(dir.path().to_owned()).unwrap();
    assert_eq!(accounts.added_for("claude").count(), 1);
    assert_eq!(accounts.added_for("codex").count(), 0);
    assert_eq!(accounts.find_email("codex", "a@example.com"), None);
}

#[test]
fn a_codex_account_has_a_codex_home_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let (id, env) = accounts.reserve("codex").unwrap();
    let home = dir.path().join("accounts").join(&id);
    assert_eq!(
        env[0],
        ("CODEX_HOME".to_owned(), home.to_string_lossy().into_owned())
    );
}

const FRESH: std::time::Duration = std::time::Duration::from_secs(30);

#[test]
fn an_added_claude_account_is_asked_for_usage_apart_and_once_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    accounts.add(account("a", "a@example.com")).unwrap();
    accounts.add(account("b", "b@example.com")).unwrap();
    let codex = Account {
        agent: "codex".into(),
        ..account("c", "c@example.com")
    };
    accounts.add(codex).unwrap();
    let now = SystemTime::now();
    let UsageAsk::Apart(env) = accounts.ask_usage("a", now, FRESH) else {
        panic!("a Claude account is asked apart");
    };
    let store = dir.path().join("accounts").join("a");
    let var = |name: &str| {
        env.iter()
            .find(|(var, _)| var == name)
            .map(|(_, value)| PathBuf::from(value))
    };
    assert_eq!(var("CLAUDE_SECURESTORAGE_CONFIG_DIR"), Some(store.clone()));
    assert_eq!(var("CLAUDE_CONFIG_DIR"), Some(store.join("usage-config")));
    assert!(
        matches!(accounts.ask_usage("b", now, FRESH), UsageAsk::Apart(_)),
        "no wait for another account"
    );
    let soon = now + std::time::Duration::from_secs(5);
    assert_eq!(
        accounts.ask_usage("a", soon, FRESH),
        UsageAsk::Fresh,
        "its ask is under way"
    );
    assert_eq!(accounts.ask_usage("c", soon, FRESH), UsageAsk::Session);
}

#[test]
fn the_usual_claude_sign_in_is_asked_apart_only_once_an_account_is_added() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let now = SystemTime::now();
    let id = usual_id("claude");
    assert_eq!(
        accounts.ask_usage(&id, now, FRESH),
        UsageAsk::Session,
        "the shared configuration is its own while no account is added"
    );
    accounts.add(account("a", "a@example.com")).unwrap();
    let UsageAsk::Apart(env) = accounts.ask_usage(&id, now, FRESH) else {
        panic!("asked apart beside an added account");
    };
    let names: Vec<_> = env.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        ["CLAUDE_CONFIG_DIR"],
        "its sign-in stays where the CLI looks by default"
    );
    assert!(env[0].1.starts_with(dir.path().to_str().unwrap()));
    assert_eq!(accounts.ask_usage(&id, now, FRESH), UsageAsk::Fresh);
    assert_eq!(
        accounts.ask_usage(&usual_id("codex"), now, FRESH),
        UsageAsk::Session,
        "Codex answers in its sessions"
    );
}

#[test]
fn a_refused_usage_ask_is_not_repeated_for_a_while() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    accounts.add(account("a", "a@example.com")).unwrap();
    let now = SystemTime::now();
    let mins = |n| now + std::time::Duration::from_mins(n);
    assert!(matches!(
        accounts.ask_usage("a", now, FRESH),
        UsageAsk::Apart(_)
    ));
    accounts.usage_refused("a", now);
    assert_eq!(accounts.usage_refused_until("a", mins(1)), Some(mins(10)));
    assert_eq!(accounts.ask_usage("a", mins(5), FRESH), UsageAsk::Fresh);
    assert!(matches!(
        accounts.ask_usage("a", mins(11), FRESH),
        UsageAsk::Apart(_)
    ));
    assert_eq!(accounts.usage_refused_until("a", mins(11)), None);
}

#[test]
fn a_removed_account_leaves_no_list_entry_usage_or_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let (id, _) = accounts.reserve("claude").unwrap();
    accounts.add(account(&id, "a@example.com")).unwrap();
    let (other, _) = accounts.reserve("claude").unwrap();
    accounts.add(account(&other, "b@example.com")).unwrap();
    let known = KnownUsage {
        usage: vortex_agent::Usage::default(),
        reported_at: UNIX_EPOCH,
    };
    accounts.set_usage(&id, known).unwrap();

    assert!(accounts.remove(&id).unwrap());
    assert!(!accounts.remove(&id).unwrap(), "already gone");

    let again = Accounts::load(dir.path().to_owned()).unwrap();
    assert_eq!(again.added(), [account(&other, "b@example.com")]);
    assert_eq!(again.usage(&id), None);
    assert!(!dir.path().join("accounts").join(&id).exists());
    assert!(dir.path().join("accounts").join(&other).exists());
}

#[test]
fn a_sign_in_is_kept_in_a_keychain_item_named_after_its_store() {
    assert_eq!(
        keychain::service("/tmp/example/accounts/account-1"),
        "Claude Code-credentials-19508c71"
    );
}

#[cfg(unix)]
#[test]
fn removing_an_account_leaves_what_its_store_links_to() {
    let dir = tempfile::tempdir().unwrap();
    let shared = tempfile::tempdir().unwrap();
    std::fs::write(shared.path().join("history"), "kept").unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let (id, _) = accounts.reserve("codex").unwrap();
    accounts.add(account(&id, "a@example.com")).unwrap();
    let store = dir.path().join("accounts").join(&id);
    std::os::unix::fs::symlink(shared.path(), store.join("linked-elsewhere")).unwrap();

    assert!(accounts.remove(&id).unwrap());

    assert!(!store.exists());
    assert_eq!(
        std::fs::read_to_string(shared.path().join("history")).unwrap(),
        "kept"
    );
}

#[test]
fn a_usual_sign_in_keeps_its_usage_and_who_it_is_across_loads() {
    let dir = tempfile::tempdir().unwrap();
    let mut accounts = Accounts::load(dir.path().to_owned()).unwrap();
    let known = KnownUsage {
        usage: vortex_agent::Usage::default(),
        reported_at: UNIX_EPOCH + Duration::from_secs(5),
    };
    let id = usual_id("claude");
    assert_eq!(id, "usual-claude");
    accounts.set_usage(&id, known).unwrap();
    let me = UsualSignIn {
        email: "me@example.com".into(),
        plan: "Claude Max".into(),
    };
    accounts.set_usual("claude", me.clone()).unwrap();
    accounts.set_usage("account-unknown", known).unwrap();
    let again = Accounts::load(dir.path().to_owned()).unwrap();
    assert_eq!(again.usage(&id), Some(known));
    assert_eq!(again.usual("claude"), Some(&me));
    assert_eq!(again.usual("codex"), None);
    assert_eq!(again.usage("account-unknown"), None, "not an account");
}
