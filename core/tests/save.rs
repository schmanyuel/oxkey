use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command, sync::Arc};

use keepass::{
    db::{fields, EntryId, EntryRef, GroupRef},
    Database, DatabaseKey,
};
use weakbox_core::{EntryDraft, GroupNode, Vault, VaultError};

const PASSWORD: &str = "weakbox-test";

fn fixture() -> String {
    format!(
        "{}/tests/fixtures/kdbx4-password.kdbx",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// Copy of the fixture in a fresh temp dir; the dir lives as long as the returned guard.
fn temp_copy() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.kdbx");
    fs::copy(fixture(), &path).unwrap();
    (dir, path.to_str().unwrap().to_string())
}

fn open(path: &str) -> Arc<Vault> {
    Vault::open(path.into(), Some(PASSWORD.into()), None).unwrap()
}

fn find_title(g: &GroupNode, title: &str) -> Option<String> {
    g.entries
        .iter()
        .find(|e| e.title == title)
        .map(|e| e.id.clone())
        .or_else(|| g.children.iter().find_map(|c| find_title(c, title)))
}

fn edit_password(v: &Vault, title: &str, new_title: &str, password: &str) {
    let id = find_title(&v.root(), title).unwrap();
    let e = v.entry(id.clone()).unwrap();
    v.save_entry(
        e.group_id,
        EntryDraft {
            id: Some(id),
            title: new_title.into(),
            username: e.username,
            password: password.into(),
            url: e.url,
            notes: e.notes,
            custom_fields: None,
            tags: None,
        },
    )
    .unwrap();
}

fn parse(bytes: &[u8]) -> Database {
    Database::parse(bytes, DatabaseKey::new().with_password(PASSWORD)).unwrap()
}

fn bank(db: &Database) -> EntryRef<'_> {
    db.entry(EntryId::from_uuid(
        "00000000-0000-0000-0000-000000000012".parse().unwrap(),
    ))
    .unwrap()
}

fn group_count(g: GroupRef<'_>) -> usize {
    1 + g.groups().map(group_count).sum::<usize>()
}

/// Restores permissions on drop so a failing assert cannot leave an undeletable temp dir.
struct RestorePerms<'a>(&'a Path);
impl Drop for RestorePerms<'_> {
    fn drop(&mut self) {
        let _ = fs::set_permissions(self.0, fs::Permissions::from_mode(0o755));
    }
}

#[test]
fn save_then_reopen_has_edits() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Bank Renamed", "new-pw");
    v.save().unwrap();

    let again = open(&path);
    let id = find_title(&again.root(), "Bank Renamed").unwrap();
    assert_eq!(again.entry(id).unwrap().password, "new-pw");
    assert!(find_title(&again.root(), "Bank Login").is_none());
}

#[test]
fn save_preserves_unseen_data() {
    let before = parse(&fs::read(fixture()).unwrap());
    let (_d, path) = temp_copy();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Bank Login", "changed");
    v.save().unwrap();

    let after = parse(&fs::read(&path).unwrap());
    let b = bank(&before);
    let a = bank(&after);

    assert_eq!(b.history.as_ref().unwrap().get_entries().len(), 2);
    assert_eq!(a.history.as_ref().unwrap().get_entries().len(), 3);
    // the newest history item, at the end like in KeePass, is the pre-edit version
    assert_eq!(
        a.history
            .as_ref()
            .unwrap()
            .get_entries()
            .last()
            .unwrap()
            .get(fields::PASSWORD),
        Some("bank-pass-3")
    );

    let atts = |e: &EntryRef<'_>| {
        e.attachments_named()
            .map(|(n, att)| (n.to_string(), att.data.get().clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(atts(&a), atts(&b));
    assert_eq!(atts(&a)[0].0, "note.txt");

    assert!(a.fields["PIN"].is_protected());
    assert_eq!(a.get("PIN"), Some("4242"));
    assert_eq!(a.get("Account"), b.get("Account"));

    let icon = |e: &EntryRef<'_>| e.custom_icon().map(|i| i.data.clone());
    assert!(icon(&b).is_some());
    assert_eq!(icon(&a), icon(&b));

    assert_eq!(group_count(after.root()), 4);
    assert_eq!(group_count(after.root()), group_count(before.root()));
    assert_eq!(after.meta.history_max_items, before.meta.history_max_items);
    assert_eq!(after.meta.history_max_size, before.meta.history_max_size);
}

#[test]
fn save_refuses_when_file_changed() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let mut bytes = fs::read(&path).unwrap();
    bytes.push(0);
    fs::write(&path, &bytes).unwrap();

    edit_password(&v, "Bank Login", "Bank Login", "changed");
    let err = v.save().unwrap_err();
    assert!(matches!(err, VaultError::ChangedOnDisk), "{err:?}");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(v.is_dirty());
}

#[test]
fn failed_save_leaves_original_intact() {
    let (d, path) = temp_copy();
    let original = fs::read(&path).unwrap();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Bank Login", "changed");

    let _restore = RestorePerms(d.path());
    fs::set_permissions(d.path(), fs::Permissions::from_mode(0o555)).unwrap();
    let err = v.save().unwrap_err();
    assert!(matches!(err, VaultError::Io { .. }), "{err:?}");
    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(v.is_dirty());
    // no stray temp file either
    drop(_restore);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
fn save_clears_dirty_and_allows_second_save() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    edit_password(&v, "Bank Login", "One", "p1");
    assert!(v.is_dirty());
    v.save().unwrap();
    assert!(!v.is_dirty());
    // the stored hash was updated, so a second save is not "changed on disk"
    edit_password(&v, "One", "Two", "p2");
    v.save().unwrap();
    let again = open(&path);
    assert!(find_title(&again.root(), "Two").is_some());
}

#[test]
fn save_keeps_file_permissions() {
    let (_d, path) = temp_copy();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Bank Login", "changed");
    v.save().unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640);
}

#[test]
fn bytes_round_trip() {
    let v = Vault::open_bytes(fs::read(fixture()).unwrap(), Some(PASSWORD.into()), None).unwrap();
    v.create_group(v.root().id, "From bytes".into()).unwrap();
    let out = v.to_bytes().unwrap();
    assert!(v.is_dirty());
    v.mark_saved();
    assert!(!v.is_dirty());

    let again = Vault::open_bytes(out, Some(PASSWORD.into()), None).unwrap();
    assert!(again.root().children.iter().any(|c| c.name == "From bytes"));
}

#[test]
fn open_bytes_with_keyfile_bytes() {
    let dir = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let v = Vault::open_bytes(
        fs::read(format!("{dir}/kdbx4-keyfile.kdbx")).unwrap(),
        Some(PASSWORD.into()),
        Some(fs::read(format!("{dir}/test.keyx")).unwrap()),
    )
    .unwrap();
    assert_eq!(v.root().children.len(), 2);
    let err = Vault::open_bytes(
        fs::read(format!("{dir}/kdbx4-keyfile.kdbx")).unwrap(),
        Some(PASSWORD.into()),
        None,
    );
    assert!(matches!(err, Err(VaultError::WrongCredentials)));
}

#[test]
fn save_on_bytes_vault_is_invalid_operation() {
    let v = Vault::open_bytes(fs::read(fixture()).unwrap(), Some(PASSWORD.into()), None).unwrap();
    v.create_group(v.root().id, "G".into()).unwrap();
    let err = v.save().unwrap_err();
    assert!(
        matches!(err, VaultError::InvalidOperation { .. }),
        "{err:?}"
    );
}

#[test]
fn save_refuses_kdbx3() {
    let (_d, path) = temp_copy();
    let p3 = format!("{}/tests/fixtures/kdbx3.kdbx", env!("CARGO_MANIFEST_DIR"));
    fs::copy(p3, &path).unwrap();
    let v = open(&path);
    let before = fs::read(&path).unwrap();
    v.create_group(v.root().id, "G".into()).unwrap();
    let err = v.save().unwrap_err();
    assert!(
        matches!(err, VaultError::InvalidOperation { .. }),
        "{err:?}"
    );
    assert_eq!(fs::read(&path).unwrap(), before);
}

fn kdbx3_copy() -> (tempfile::TempDir, String) {
    let (d, path) = temp_copy();
    let p3 = format!("{}/tests/fixtures/kdbx3.kdbx", env!("CARGO_MANIFEST_DIR"));
    fs::copy(p3, &path).unwrap();
    (d, path)
}

#[test]
fn kdbx3_needs_upgrade() {
    let (_d, path) = kdbx3_copy();
    assert!(open(&path).needs_format_upgrade());
    let (_d4, path4) = temp_copy();
    assert!(!open(&path4).needs_format_upgrade());
}

#[test]
fn kdbx3_upgrade_then_save_round_trips() {
    let (_d, path) = kdbx3_copy();
    let before = parse(&fs::read(&path).unwrap());
    let v = open(&path);
    assert!(!v.is_dirty());
    v.upgrade_format();
    assert!(v.is_dirty());
    assert!(!v.needs_format_upgrade());
    v.save().unwrap();

    let again = open(&path);
    assert!(!again.needs_format_upgrade());
    let after = parse(&fs::read(&path).unwrap());
    assert_eq!(group_count(after.root()), group_count(before.root()));
    let (b, a) = (bank(&before), bank(&after));
    assert_eq!(
        a.history.as_ref().unwrap().get_entries().len(),
        b.history.as_ref().unwrap().get_entries().len()
    );
    let atts = |e: &EntryRef<'_>| {
        e.attachments_named()
            .map(|(n, att)| (n.to_string(), att.data.get().clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(atts(&a), atts(&b));
    assert_eq!(atts(&a)[0].0, "note.txt");
    assert_eq!(a.get("PIN"), Some("4242"));
    assert_eq!(a.get(fields::PASSWORD), b.get(fields::PASSWORD));
}

#[test]
fn upgrade_is_noop_on_kdbx4() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    v.upgrade_format();
    assert!(!v.is_dirty());
}

fn keepassxc_export(path: &str) -> Option<String> {
    use std::io::Write;
    let Ok(cli) = std::env::var("KEEPASSXC_CLI") else {
        eprintln!("KEEPASSXC_CLI not set");
        return None;
    };
    let mut child = Command::new(cli)
        .args(["export", "--format", "xml", path])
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
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_reads_upgraded_file() {
    let (_d, path) = kdbx3_copy();
    let v = open(&path);
    v.upgrade_format();
    edit_password(&v, "Bank Login", "Upgraded By Weakbox", "changed");
    v.save().unwrap();
    if let Some(xml) = keepassxc_export(&path) {
        assert!(xml.contains("Upgraded By Weakbox"));
    }
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_reads_saved_file() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Edited By Weakbox", "changed");
    v.save().unwrap();
    if let Some(xml) = keepassxc_export(&path) {
        assert!(xml.contains("Edited By Weakbox"));
    }
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_reads_created_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("New By Weakbox.kdbx");
    let path = path.to_str().unwrap();
    Vault::create(path.into(), PASSWORD.into(), None).unwrap();
    if let Some(xml) = keepassxc_export(path) {
        assert!(xml.contains("New By Weakbox"));
    }
}

fn fixture40() -> String {
    format!(
        "{}/tests/fixtures/kdbx40-keepassxc.kdbx",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn kdbx40_copy() -> (tempfile::TempDir, String) {
    let (d, path) = temp_copy();
    fs::copy(fixture40(), &path).unwrap();
    (d, path)
}

#[test]
fn kdbx40_needs_no_upgrade() {
    let (_d, path) = kdbx40_copy();
    // fixture really is KDBX 4.0: header bytes 8..12 = minor 0, major 4
    assert_eq!(fs::read(&path).unwrap()[8..12], [0, 0, 4, 0]);
    let v = open(&path);
    assert!(!v.needs_format_upgrade());
    assert!(!v.is_dirty());
}

#[test]
fn kdbx40_edit_save_reopen() {
    let (_d, path) = kdbx40_copy();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Bank 40", "pw-40");
    v.save().unwrap();

    // written as 4.1 now, readable again, custom data survived
    assert_eq!(fs::read(&path).unwrap()[8..12], [1, 0, 4, 0]);
    let again = open(&path);
    let id = find_title(&again.root(), "Bank 40").unwrap();
    let e = again.entry(id).unwrap();
    assert_eq!(e.password, "pw-40");
    assert!(e.custom_fields.iter().any(|f| f.key == "PIN"));

    // CustomData on entry and group is carried over unchanged
    let orig = parse(&fs::read(fixture40()).unwrap());
    let db = parse(&fs::read(&path).unwrap());
    assert!(bank(&orig).custom_data.contains_key("EntryKey"));
    assert_eq!(bank(&db).custom_data, bank(&orig).custom_data);
    let group_data = |d: &Database| {
        let root = d.root();
        let g = root.groups().find(|g| g.name == "Banking").unwrap();
        g.custom_data.clone()
    };
    assert!(group_data(&orig).contains_key("GroupKey"));
    assert_eq!(group_data(&db), group_data(&orig));
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_reads_saved_kdbx40_file() {
    let (_d, path) = kdbx40_copy();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Edited 40", "changed");
    v.save().unwrap();
    if let Some(xml) = keepassxc_export(&path) {
        assert!(xml.contains("Edited 40"));
        assert!(xml.contains("EntryVal"));
    }
}
