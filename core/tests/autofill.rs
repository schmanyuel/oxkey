use std::sync::Arc;

use oxkey_core::{CredentialIdentity, EntryDraft, Vault};

fn open() -> Arc<Vault> {
    let path = format!(
        "{}/tests/fixtures/kdbx4-password.kdbx",
        env!("CARGO_MANIFEST_DIR")
    );
    Vault::open(path, Some("weakbox-test".into()), None).unwrap()
}

fn add(v: &Vault, title: &str, username: &str, url: &str) -> String {
    let root = v.root().id;
    v.save_entry(
        root,
        EntryDraft {
            id: None,
            title: title.into(),
            username: username.into(),
            password: "pw".into(),
            url: url.into(),
            notes: String::new(),
            custom_fields: None,
            tags: None,
        },
    )
    .unwrap()
}

fn titles(v: &Vault, url: &str) -> Vec<String> {
    v.entries_for_url(url.into())
        .into_iter()
        .map(|e| e.title)
        .collect()
}

#[test]
fn entries_for_url_matches_host_and_parent_domains() {
    let v = open();
    add(&v, "Example", "me", "https://www.example.com/login");
    add(&v, "Login only", "me", "login.example.com");
    add(&v, "Other", "me", "https://badexample.com");
    add(&v, "Command", "me", "cmd://example.com");

    assert_eq!(titles(&v, "https://example.com/"), ["Example"]);
    assert_eq!(
        titles(&v, "https://login.example.com/x"),
        ["Login only", "Example"]
    );
    assert_eq!(titles(&v, "example.com"), ["Example"]);
    assert!(titles(&v, "ftp://example.com").is_empty());
    assert!(titles(&v, "").is_empty());
}

#[test]
fn deleted_entries_are_not_offered() {
    let v = open();
    let id = add(&v, "Gone", "me", "https://gone.example");
    v.delete_entry(id).unwrap();
    assert!(titles(&v, "https://gone.example").is_empty());
    assert!(v
        .credential_identities()
        .iter()
        .all(|i| i.host != "gone.example"));
}

#[test]
fn credential_identities_list_web_entries_without_passwords() {
    let v = open();
    let id = add(
        &v,
        "Example",
        "me@example.com",
        "https://www.Example.com/login",
    );
    add(&v, "No URL", "me", "");

    let identities = v.credential_identities();
    assert!(identities.contains(&CredentialIdentity {
        entry_id: id,
        host: "example.com".into(),
        username: "me@example.com".into(),
    }));
    assert!(identities.iter().all(|i| !i.host.is_empty()));
}

#[test]
fn entries_for_url_tell_ports_apart() {
    let v = open();
    add(&v, "Jellyfin", "me", "https://host.ts.net:5005");
    add(&v, "Grafana", "me", "https://host.ts.net:4005/login");
    add(&v, "Plain", "me", "host.ts.net");
    assert_eq!(titles(&v, "https://host.ts.net:5005/web"), ["Jellyfin"]);
    assert_eq!(titles(&v, "https://host.ts.net:4005/"), ["Grafana"]);
    assert_eq!(titles(&v, "https://host.ts.net/"), ["Plain"]);
    assert_eq!(titles(&v, "https://host.ts.net:443/"), ["Plain"]);
}

#[test]
fn credential_identities_carry_non_default_ports() {
    let v = open();
    let id = add(&v, "Jellyfin", "me", "https://host.ts.net:5005");
    assert!(v.credential_identities().contains(&CredentialIdentity {
        entry_id: id, host: "host.ts.net:5005".into(), username: "me".into(),
    }));
}
