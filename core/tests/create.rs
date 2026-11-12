use std::{fs, time::Instant};

use keepass::{config::KdfConfig, Database, DatabaseKey};
use oxkey_core::{EntryDraft, Vault, VaultError};

const PASSWORD: &str = "weakbox-test";

fn keyfile() -> String {
    format!("{}/tests/fixtures/test.keyx", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn customer_template_adds_starter_groups_that_survive_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("Acme.kdbx").to_str().unwrap().to_string();
    let v = Vault::create(p.clone(), PASSWORD.into(), None).unwrap();
    v.add_customer_template().unwrap();
    v.save().unwrap();
    assert!(!v.is_dirty());

    let names: Vec<String> = Vault::open(p, Some(PASSWORD.into()), None)
        .unwrap()
        .root()
        .children
        .into_iter()
        .map(|g| g.name)
        .collect();
    assert_eq!(
        names,
        [
            "Servers",
            "Network & Wi-Fi",
            "Microsoft 365",
            "Mail",
            "Admin access",
            "Licenses"
        ]
    );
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

    // owner-only (Unix mode bits; Windows ACLs inherit from the folder), and the KDF is
    // Argon2id, not the crate's weak default
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let db = Database::open(
        &mut fs::File::open(&path).unwrap(),
        DatabaseKey::new().with_password(PASSWORD),
    )
    .unwrap();
    assert!(matches!(
        db.config.kdf_config,
        KdfConfig::Argon2id { memory, iterations, parallelism, .. }
            if memory == 64 * 1024 * 1024 && parallelism == 4 && (10..=200).contains(&iterations)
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
            custom_fields: None,
            tags: None,
            extra_urls: None,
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

/// Edits during a save neither wait for its KDF nor get lost: the save writes its snapshot,
/// the vault stays dirty, and the next save writes the edit.
#[test]
fn edits_during_save_do_not_block_and_stay_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("busy.kdbx").to_str().unwrap().to_string();
    let v = Vault::create(p.clone(), PASSWORD.into(), None).unwrap();
    let root = v.root().id;
    let draft = |title: &str| EntryDraft {
        id: None,
        title: title.into(),
        username: String::new(),
        password: String::new(),
        url: String::new(),
        notes: String::new(),
        custom_fields: None,
        tags: None,
        extra_urls: None,
    };
    v.save_entry(root.clone(), draft("before")).unwrap();

    let saving = {
        let v = v.clone();
        std::thread::spawn(move || v.save())
    };
    std::thread::sleep(std::time::Duration::from_millis(50)); // let the save take its snapshot
    let start = Instant::now();
    v.save_entry(root, draft("during")).unwrap();
    let waited = start.elapsed();
    saving.join().unwrap().unwrap();

    assert!(
        waited.as_millis() < 50,
        "edit waited {waited:?} for the save"
    );
    assert!(v.is_dirty());
    let titles = |p: &str| {
        let r = Vault::open(p.into(), Some(PASSWORD.into()), None)
            .unwrap()
            .root();
        r.entries.into_iter().map(|e| e.title).collect::<Vec<_>>()
    };
    assert_eq!(titles(&p), ["before"]);
    v.save().unwrap();
    assert!(!v.is_dirty());
    assert_eq!(titles(&p), ["before", "during"]);
}

#[test]
fn generated_keyfile_works_and_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let k = dir.path().join("new.keyx").to_str().unwrap().to_string();
    oxkey_core::generate_keyfile(k.clone()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&k).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert!(oxkey_core::generate_keyfile(k.clone()).is_err());

    let p = dir.path().join("g.kdbx").to_str().unwrap().to_string();
    Vault::create(p.clone(), PASSWORD.into(), Some(k.clone())).unwrap();
    Vault::open(p, Some(PASSWORD.into()), Some(k)).unwrap();
}

#[test]
fn change_credentials_adds_and_removes_keyfile() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("c.kdbx").to_str().unwrap().to_string();
    let v = Vault::create(p.clone(), PASSWORD.into(), None).unwrap();

    v.change_credentials(Some("new-pw".into()), Some(keyfile()))
        .unwrap();
    assert!(!v.is_dirty());
    assert!(Vault::open(p.clone(), Some(PASSWORD.into()), None).is_err());
    assert!(Vault::open(p.clone(), Some("new-pw".into()), None).is_err());
    Vault::open(p.clone(), Some("new-pw".into()), Some(keyfile())).unwrap();

    // later saves keep the new key
    v.save().unwrap();
    v.change_credentials(Some("new-pw".into()), None).unwrap();
    Vault::open(p.clone(), Some("new-pw".into()), None).unwrap();

    // nothing to unlock with, or a missing key file: refused, old credentials stay
    assert!(v.change_credentials(Some(String::new()), None).is_err());
    assert!(v
        .change_credentials(Some("x".into()), Some("/nonexistent.keyx".into()))
        .is_err());
    v.save().unwrap();
    Vault::open(p, Some("new-pw".into()), None).unwrap();
}

#[test]
fn set_encryption_rewrites_the_file_and_checks_limits() {
    use oxkey_core::{Cipher, EncryptionSettings, Kdf};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Enc.kdbx");
    let p = path.to_str().unwrap().to_string();
    let v = Vault::create(p.clone(), PASSWORD.into(), None).unwrap();
    let before = v.encryption_settings();
    assert_eq!((before.cipher, before.kdf, before.memory_mib), (Cipher::Aes256, Kdf::Argon2id, 64));

    let wanted = EncryptionSettings {
        cipher: Cipher::ChaCha20,
        kdf: Kdf::Argon2id,
        iterations: 3,
        memory_mib: 16,
        parallelism: 2,
    };
    v.set_encryption(wanted).unwrap();
    assert_eq!(v.encryption_settings(), wanted);
    assert!(!v.is_dirty());

    // what is on disk is what was asked for, and it still opens with the same password
    let reopened = Vault::open(p, Some(PASSWORD.into()), None).unwrap();
    assert_eq!(reopened.encryption_settings(), wanted);

    // out of range or unsupported: refused, old settings stay
    for bad in [
        EncryptionSettings { memory_mib: 4, ..wanted },
        EncryptionSettings { memory_mib: 2048, ..wanted },
        EncryptionSettings { iterations: 0, ..wanted },
        EncryptionSettings { parallelism: 0, ..wanted },
        EncryptionSettings { cipher: Cipher::Twofish, ..wanted },
    ] {
        assert!(matches!(v.set_encryption(bad), Err(VaultError::InvalidOperation { .. })));
    }
    assert_eq!(v.encryption_settings(), wanted);
}

#[test]
fn set_encryption_unsaved_changes_the_exported_bytes_only() {
    use oxkey_core::{Cipher, EncryptionSettings, Kdf};

    let v = Vault::create_bytes("Mem".into(), PASSWORD.into(), None).unwrap();
    let before = v.encryption_settings();
    let wanted = EncryptionSettings {
        cipher: Cipher::ChaCha20,
        kdf: Kdf::Argon2id,
        iterations: 2,
        memory_mib: 8,
        parallelism: 1,
    };
    assert_eq!(v.set_encryption_unsaved(wanted).unwrap(), before);
    assert!(v.is_dirty());
    let exported = v.export_bytes().unwrap();
    let reopened = Vault::open_bytes(exported.bytes, Some(PASSWORD.into()), None).unwrap();
    assert_eq!(reopened.encryption_settings(), wanted);
    assert!(v.set_encryption_unsaved(EncryptionSettings { memory_mib: 1, ..wanted }).is_err());
}

#[test]
fn measure_iterations_stays_in_range_and_shrinks_with_the_target() {
    let slow = oxkey_core::measure_iterations(16, 2, 400);
    let fast = oxkey_core::measure_iterations(16, 2, 100);
    assert!((10..=200).contains(&slow) && (10..=200).contains(&fast));
    assert!(fast <= slow);
}

#[test]
fn create_bytes_makes_a_pathless_dirty_vault_that_round_trips() {
    let v = Vault::create_bytes("Family".into(), PASSWORD.into(), None).unwrap();
    assert_eq!(v.root().name, "Family");
    assert!(v.is_dirty(), "nothing is persisted yet");
    assert!(matches!(v.save(), Err(VaultError::InvalidOperation { .. })), "no file to save to");

    let out = v.export_bytes().unwrap();
    v.mark_saved(out.generation);
    assert!(!v.is_dirty());

    let again = Vault::open_bytes(out.bytes, Some(PASSWORD.into()), None).unwrap();
    assert_eq!(again.root().name, "Family");
    assert!(!again.needs_format_upgrade());
}

#[test]
fn create_bytes_needs_a_password() {
    let err = Vault::create_bytes("Family".into(), String::new(), None).err().unwrap();
    assert!(matches!(err, VaultError::InvalidOperation { .. }));
}

#[test]
fn save_only_vault_offers_nothing_for_filling_and_keeps_the_flag() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("Acme.kdbx").to_str().unwrap().to_string();
    let v = Vault::create(p.clone(), PASSWORD.into(), None).unwrap();
    assert!(!v.save_only());
    v.add_customer_template().unwrap();
    assert!(v.save_only());

    let root = v.root().id;
    for url in ["https://example.com", "androidapp://com.example.app"] {
        v.save_entry(
            root.clone(),
            EntryDraft {
                id: None,
                title: "Router".into(),
                username: "admin".into(),
                password: "pw".into(),
                url: url.into(),
                notes: String::new(),
                custom_fields: None,
                tags: None,
                extra_urls: None,
            },
        )
        .unwrap();
    }
    v.save().unwrap();

    // reopened: flag persisted, nothing offered for filling, entries still searchable
    let v = Vault::open(p, Some(PASSWORD.into()), None).unwrap();
    assert!(v.save_only());
    assert!(v.entries_for_url("https://example.com".into()).is_empty());
    assert!(v.entries_for_android_app("com.example.app".into()).is_empty());
    assert!(v.credential_identities().is_empty());
    assert!(v
        .passkeys_for_rp("https://example.com".into(), "example.com".into(), vec![])
        .unwrap()
        .is_empty());
    assert_eq!(v.search("Router".into()).len(), 2);

    // flag off: filling works again
    v.set_save_only(false);
    assert!(!v.save_only());
    assert_eq!(v.entries_for_url("https://example.com".into()).len(), 1);
    assert_eq!(v.entries_for_android_app("com.example.app".into()).len(), 1);
    assert_eq!(v.credential_identities().len(), 1);
}
