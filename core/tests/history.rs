use std::{fs, sync::Arc};

use keepass::{
    db::{fields, EntryId},
    Database, DatabaseKey,
};
use oxkey_core::{EntryDraft, Vault, VaultError};

const PASSWORD: &str = "weakbox-test";
const BANK: &str = "00000000-0000-0000-0000-000000000012"; // history: old-pass-1, old-pass-2
const NOTE: &[u8] = b"synthetic attachment for weakbox tests\n";

/// Copy of the fixture in a fresh temp dir; the dir lives as long as the returned guard.
fn temp_copy() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.kdbx");
    fs::copy(
        format!(
            "{}/tests/fixtures/kdbx4-password.kdbx",
            env!("CARGO_MANIFEST_DIR")
        ),
        &path,
    )
    .unwrap();
    (dir, path.to_str().unwrap().to_string())
}

fn open(path: &str) -> Arc<Vault> {
    Vault::open(path.into(), Some(PASSWORD.into()), None).unwrap()
}

fn set_password(v: &Vault, password: &str) {
    let e = v.entry(BANK.into()).unwrap();
    v.save_entry(
        e.group_id,
        EntryDraft {
            id: Some(BANK.into()),
            title: e.title,
            username: e.username,
            password: password.into(),
            url: e.url,
            notes: e.notes,
            custom_fields: None,
            tags: None,
            extra_urls: None,
        },
    )
    .unwrap();
}

fn history_passwords(v: &Vault) -> Vec<String> {
    v.entry_history(BANK.into())
        .unwrap()
        .into_iter()
        .map(|h| h.entry.password)
        .collect()
}

/// History passwords in the saved file, in file order.
fn file_history_passwords(path: &str) -> Vec<String> {
    let db = Database::parse(
        &fs::read(path).unwrap(),
        DatabaseKey::new().with_password(PASSWORD),
    )
    .unwrap();
    let e = db.entry(EntryId::from_uuid(BANK.parse().unwrap())).unwrap();
    e.history
        .as_ref()
        .unwrap()
        .get_entries()
        .iter()
        .map(|h| h.get(fields::PASSWORD).unwrap().to_string())
        .collect()
}

#[test]
fn history_is_oldest_first_and_edits_append_like_keepass() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let h = v.entry_history(BANK.into()).unwrap();
    assert_eq!(h.iter().map(|h| h.index).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(history_passwords(&v), ["old-pass-1", "old-pass-2"]);
    assert_eq!(h[0].modified, Some(1_767_225_600)); // 2026-01-01T00:00:00Z

    set_password(&v, "new-1");
    set_password(&v, "new-2");
    let expected = ["old-pass-1", "old-pass-2", "bank-pass-3", "new-1"];
    assert_eq!(history_passwords(&v), expected);
    v.save().unwrap();
    assert_eq!(file_history_passwords(&path), expected);
}

#[test]
fn restore_version_brings_back_fields_and_attachments_and_keeps_current() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    v.remove_attachment(BANK.into(), "note.txt".into()).unwrap();
    set_password(&v, "later");
    // old-pass-1, old-pass-2, bank-pass-3 (with note.txt), bank-pass-3 (without)
    assert_eq!(v.entry_history(BANK.into()).unwrap().len(), 4);

    v.restore_version(BANK.into(), 2).unwrap();
    assert!(v.is_dirty());
    let e = v.entry(BANK.into()).unwrap();
    assert_eq!(e.password, "bank-pass-3");
    assert!(e
        .custom_fields
        .iter()
        .any(|f| f.key == "PIN" && f.protected));
    assert_eq!(e.attachments.len(), 1);
    assert_eq!(v.attachment(BANK.into(), "note.txt".into()).unwrap(), NOTE);
    // the version that was current is now the newest in the history
    assert_eq!(history_passwords(&v).last().unwrap(), "later");

    v.save().unwrap();
    let again = open(&path);
    assert_eq!(again.entry(BANK.into()).unwrap().password, "bank-pass-3");
    assert_eq!(
        again.attachment(BANK.into(), "note.txt".into()).unwrap(),
        NOTE
    );
    assert_eq!(
        file_history_passwords(&path),
        [
            "old-pass-1",
            "old-pass-2",
            "bank-pass-3",
            "bank-pass-3",
            "later"
        ]
    );
}

#[test]
fn restoring_the_oldest_version_drops_later_fields_and_files() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    v.restore_version(BANK.into(), 0).unwrap();
    let e = v.entry(BANK.into()).unwrap();
    assert_eq!((e.password.as_str(), e.notes.as_str()), ("old-pass-1", ""));
    assert!(e.custom_fields.is_empty());
    assert!(e.attachments.is_empty());
    // and back: the newest history version is the one before the restore
    let newest = v.entry_history(BANK.into()).unwrap().last().unwrap().index;
    v.restore_version(BANK.into(), newest).unwrap();
    let e = v.entry(BANK.into()).unwrap();
    assert_eq!(e.password, "bank-pass-3");
    assert_eq!(e.attachments.len(), 1);
    v.save().unwrap();
    assert_eq!(
        open(&path)
            .attachment(BANK.into(), "note.txt".into())
            .unwrap(),
        NOTE
    );
}

#[test]
fn history_errors() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let unknown = "00000000-0000-0000-0000-0000000000ff".to_string();
    assert!(matches!(
        v.entry_history(unknown.clone()),
        Err(VaultError::NotFound { .. })
    ));
    assert!(matches!(
        v.restore_version(unknown, 0),
        Err(VaultError::NotFound { .. })
    ));
    assert!(matches!(
        v.restore_version(BANK.into(), 2),
        Err(VaultError::NotFound { .. })
    ));
    assert!(!v.is_dirty());
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_sees_history_oldest_first() {
    use std::{io::Write, process::Command};
    let (_d, path) = temp_copy();
    let v = open(&path);
    set_password(&v, "oxkey-newest");
    v.save().unwrap();
    let Ok(cli) = std::env::var("KEEPASSXC_CLI") else {
        eprintln!("KEEPASSXC_CLI not set");
        return;
    };
    let mut child = Command::new(cli)
        .args(["export", "-q", "--format", "xml", &path])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{PASSWORD}\n").as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let xml = String::from_utf8(out.stdout).unwrap();
    let pos = |s: &str| xml.find(s).unwrap_or_else(|| panic!("{s} missing"));
    assert!(pos("old-pass-1") < pos("old-pass-2"));
    assert!(pos("old-pass-2") < pos(">bank-pass-3<"));
}

/// Opens a copy of the fixture whose metadata carries the given history limits.
fn open_with_limits(path: &str, items: Option<isize>, size: Option<isize>) -> Arc<Vault> {
    let key = || DatabaseKey::new().with_password(PASSWORD);
    let mut db = Database::parse(&fs::read(path).unwrap(), key()).unwrap();
    db.meta.history_max_items = items;
    db.meta.history_max_size = size;
    let mut out = Vec::new();
    db.save(&mut out, key()).unwrap();
    fs::write(path, out).unwrap();
    open(path)
}

#[test]
fn max_items_drops_the_oldest_versions_first() {
    let (_d, path) = temp_copy();
    let v = open_with_limits(&path, Some(3), None);
    set_password(&v, "new-1");
    assert_eq!(
        history_passwords(&v),
        ["old-pass-1", "old-pass-2", "bank-pass-3"]
    );
    set_password(&v, "new-2");
    set_password(&v, "new-3");
    let expected = ["bank-pass-3", "new-1", "new-2"];
    assert_eq!(history_passwords(&v), expected);
    v.save().unwrap();
    assert_eq!(file_history_passwords(&path), expected);
}

#[test]
fn without_limits_in_the_database_the_keepass_defaults_apply() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    for i in 0..15 {
        set_password(&v, &format!("pw-{i}"));
    }
    let h = history_passwords(&v);
    assert_eq!(h.len(), 10);
    assert_eq!(h.last().unwrap(), "pw-13");
}

#[test]
fn a_negative_limit_means_unlimited() {
    let (_d, path) = temp_copy();
    let v = open_with_limits(&path, Some(-1), Some(-1));
    for i in 0..15 {
        set_password(&v, &format!("pw-{i}"));
    }
    assert_eq!(history_passwords(&v).len(), 2 + 15);
}

#[test]
fn max_size_drops_versions_until_the_rest_fits() {
    let (_d, path) = temp_copy();
    let v = open_with_limits(&path, Some(-1), Some(400));
    let big = "x".repeat(150);
    for i in 0..6 {
        set_password(&v, &format!("{big}{i}"));
    }
    let h = history_passwords(&v);
    // versions of this entry are a few hundred bytes at most: only the newest ones are left
    assert!(!h.is_empty() && h.len() < 4, "kept {}", h.len());
    assert_eq!(h.last().unwrap(), &format!("{big}4"));
}
