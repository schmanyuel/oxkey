use std::{fs, os::unix::fs::PermissionsExt, time::Instant};

use keepass::{config::KdfConfig, Database, DatabaseKey};
use weakbox_core::{EntryDraft, Vault, VaultError};

const PASSWORD: &str = "weakbox-test";

fn keyfile() -> String {
    format!("{}/tests/fixtures/test.keyx", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn create_writes_empty_kdbx4_that_reopens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Family.kdbx");
    let p = path.to_str().unwrap().to_string();

    let start = Instant::now();
    let v = Vault::create(p.clone(), PASSWORD.into(), None).unwrap();
    eprintln!("create took {:?}", start.elapsed());
    assert!(!v.is_dirty());
    assert!(!v.needs_format_upgrade());
    let root = v.root();
    assert_eq!(root.name, "Family");
    assert!(root.children.is_empty() && root.entries.is_empty());

    // owner-only, and the KDF is Argon2id, not the crate's weak default
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let db = Database::open(
        &mut fs::File::open(&path).unwrap(),
        DatabaseKey::new().with_password(PASSWORD),
    )
    .unwrap();
    assert!(matches!(
        db.config.kdf_config,
        KdfConfig::Argon2id { memory, .. } if memory == 64 * 1024 * 1024
    ));

    // the new vault saves like an opened one
    v.save_entry(
        root.id,
        EntryDraft {
            id: None,
            title: "Mail".into(),
            username: "me".into(),
            password: "pw".into(),
            url: String::new(),
            notes: String::new(),
        },
    )
    .unwrap();
    v.save().unwrap();
    let reopened = Vault::open(p, Some(PASSWORD.into()), None).unwrap();
    assert_eq!(reopened.root().entries[0].title, "Mail");
}

#[test]
fn create_with_keyfile_needs_it_to_open() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("k.kdbx").to_str().unwrap().to_string();
    Vault::create(p.clone(), PASSWORD.into(), Some(keyfile())).unwrap();
    assert!(matches!(
        Vault::open(p.clone(), Some(PASSWORD.into()), None),
        Err(VaultError::WrongCredentials)
    ));
    Vault::open(p, Some(PASSWORD.into()), Some(keyfile())).unwrap();
}

#[test]
fn create_replaces_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.kdbx");
    fs::write(&path, b"not a database").unwrap();
    Vault::create(path.to_str().unwrap().into(), PASSWORD.into(), None).unwrap();
    Vault::open(path.to_str().unwrap().into(), Some(PASSWORD.into()), None).unwrap();
}

#[test]
fn create_refuses_empty_password_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.kdbx");
    assert!(matches!(
        Vault::create(path.to_str().unwrap().into(), String::new(), None),
        Err(VaultError::InvalidOperation { .. })
    ));
    assert!(!path.exists());
}
