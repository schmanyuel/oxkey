use std::{fs, sync::Arc};

use keepass::{
    db::{EntryId, EntryRef},
    Database, DatabaseKey,
};
use weakbox_core::{Vault, VaultError};

const PASSWORD: &str = "weakbox-test";
const BANK: &str = "00000000-0000-0000-0000-000000000012"; // Banking / Bank Login, has note.txt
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

/// The saved file, read back with the keepass crate to look at history versions.
fn reparse(path: &str) -> Database {
    Database::parse(
        &fs::read(path).unwrap(),
        DatabaseKey::new().with_password(PASSWORD),
    )
    .unwrap()
}

fn atts(e: &EntryRef<'_>) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = e
        .attachments_named()
        .map(|(n, a)| (n.to_string(), a.get().clone()))
        .collect();
    v.sort();
    v
}

fn bank(db: &Database) -> EntryRef<'_> {
    db.entry(EntryId::from_uuid(BANK.parse().unwrap())).unwrap()
}

#[test]
fn entry_lists_attachments_and_returns_their_data() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let e = v.entry(BANK.into()).unwrap();
    assert_eq!(e.attachments.len(), 1);
    assert_eq!(
        (e.attachments[0].name.as_str(), e.attachments[0].size),
        ("note.txt", NOTE.len() as u64)
    );
    assert_eq!(v.attachment(BANK.into(), "note.txt".into()).unwrap(), NOTE);
}

#[test]
fn add_attachment_saves_and_keeps_old_version_in_history() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    v.add_attachment(BANK.into(), "b.bin".into(), vec![0, 1, 2, 255])
        .unwrap();
    assert!(v.is_dirty());
    let names: Vec<_> = v
        .entry(BANK.into())
        .unwrap()
        .attachments
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(names, ["b.bin", "note.txt"]);
    v.save().unwrap();

    let db = reparse(&path);
    let b = bank(&db);
    assert_eq!(
        atts(&b),
        [
            ("b.bin".into(), vec![0, 1, 2, 255]),
            ("note.txt".into(), NOTE.to_vec())
        ]
    );
    // history: the version before the add, with only note.txt, newest last
    assert_eq!(b.history.as_ref().unwrap().get_entries().len(), 3);
    assert_eq!(
        atts(&b.historical(2).unwrap()),
        [("note.txt".into(), NOTE.to_vec())]
    );
}

#[test]
fn remove_attachment_keeps_it_in_history_after_save() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    v.remove_attachment(BANK.into(), "note.txt".into()).unwrap();
    assert!(v.entry(BANK.into()).unwrap().attachments.is_empty());
    v.save().unwrap();

    let db = reparse(&path);
    let b = bank(&db);
    assert!(atts(&b).is_empty());
    assert_eq!(
        atts(&b.historical(2).unwrap()),
        [("note.txt".into(), NOTE.to_vec())]
    );
    // the file still opens with Weakbox, and nothing else changed
    let again = open(&path);
    assert!(again.entry(BANK.into()).unwrap().attachments.is_empty());
}

#[test]
fn adding_an_existing_name_replaces_it_and_history_keeps_the_old_data() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    v.add_attachment(BANK.into(), "note.txt".into(), b"new".to_vec())
        .unwrap();
    assert_eq!(
        v.attachment(BANK.into(), "note.txt".into()).unwrap(),
        b"new"
    );
    // a second edit shifts the history again; both old versions must stay intact
    v.remove_attachment(BANK.into(), "note.txt".into()).unwrap();
    v.save().unwrap();

    let db = reparse(&path);
    let b = bank(&db);
    assert!(atts(&b).is_empty());
    assert_eq!(
        atts(&b.historical(3).unwrap()),
        [("note.txt".into(), b"new".to_vec())]
    );
    assert_eq!(
        atts(&b.historical(2).unwrap()),
        [("note.txt".into(), NOTE.to_vec())]
    );
    assert_eq!(db.num_attachments(), 2);
}

#[test]
fn attachment_errors() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let unknown = "00000000-0000-0000-0000-0000000000ff".to_string();
    assert!(matches!(
        v.attachment(BANK.into(), "nope".into()),
        Err(VaultError::NotFound { .. })
    ));
    assert!(matches!(
        v.attachment(unknown.clone(), "note.txt".into()),
        Err(VaultError::NotFound { .. })
    ));
    assert!(matches!(
        v.remove_attachment(BANK.into(), "nope".into()),
        Err(VaultError::NotFound { .. })
    ));
    assert!(matches!(
        v.add_attachment(unknown, "a".into(), vec![]),
        Err(VaultError::NotFound { .. })
    ));
    assert!(matches!(
        v.add_attachment(BANK.into(), " ".into(), vec![]),
        Err(VaultError::InvalidOperation { .. })
    ));
    // failed calls change nothing
    assert!(!v.is_dirty());
}

/// Runs `keepassxc-cli` with the password on stdin and returns stdout; `None` without
/// `KEEPASSXC_CLI`.
fn keepassxc(args: &[&str]) -> Option<Vec<u8>> {
    use std::{io::Write, process::Command};
    let Ok(cli) = std::env::var("KEEPASSXC_CLI") else {
        eprintln!("KEEPASSXC_CLI not set");
        return None;
    };
    let mut child = Command::new(cli)
        .args(args)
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
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(out.stdout)
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_reads_added_attachment_and_history() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    v.add_attachment(BANK.into(), "added.txt".into(), b"hello weakbox".to_vec())
        .unwrap();
    v.remove_attachment(BANK.into(), "note.txt".into()).unwrap();
    v.save().unwrap();
    let entry = "Banking/Bank Login";
    let Some(data) = keepassxc(&[
        "attachment-export",
        "-q",
        "--stdout",
        &path,
        entry,
        "added.txt",
        "-",
    ]) else {
        return;
    };
    assert_eq!(data, b"hello weakbox");
    // the whole file, history included, parses in KeePassXC
    let xml =
        String::from_utf8(keepassxc(&["export", "-q", "--format", "xml", &path]).unwrap()).unwrap();
    assert!(xml.contains("<Key>note.txt</Key>"));
}
