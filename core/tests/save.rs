#[cfg(unix)]
use std::{os::unix::fs::PermissionsExt, path::Path};
use std::{fs, process::Command, sync::Arc};

use keepass::{
    config::DatabaseConfig,
    db::{fields, EntryId, EntryRef, GroupRef},
    Database, DatabaseKey,
};
use oxkey_core::{EntryDraft, GroupNode, Vault, VaultError};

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
            extra_urls: None,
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

#[cfg(unix)]
/// Restores permissions on drop so a failing assert cannot leave an undeletable temp dir.
struct RestorePerms<'a>(&'a Path);
#[cfg(unix)]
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
fn save_refuses_when_file_cannot_be_opened() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let bytes = fs::read(&path).unwrap();
    let half = &bytes[..bytes.len() / 2];
    fs::write(&path, half).unwrap();

    edit_password(&v, "Bank Login", "Bank Login", "changed");
    let err = v.save().unwrap_err();
    assert!(matches!(err, VaultError::ChangedOnDisk), "{err:?}");
    assert_eq!(fs::read(&path).unwrap(), half);
    assert!(v.is_dirty());

    // a file saved with another password
    let mut db = parse(&bytes);
    db.config.version = DatabaseConfig::default().version;
    let mut other = Vec::new();
    db.save(&mut other, DatabaseKey::new().with_password("other"))
        .unwrap();
    fs::write(&path, &other).unwrap();
    let err = v.save().unwrap_err();
    assert!(matches!(err, VaultError::ChangedOnDisk), "{err:?}");
    assert_eq!(fs::read(&path).unwrap(), other);
    assert!(v.is_dirty());
}

#[test]
fn save_refuses_unrelated_database() {
    let (d, path) = temp_copy();
    let v = open(&path);
    let fresh = d.path().join("fresh.kdbx");
    Vault::create(fresh.to_str().unwrap().into(), PASSWORD.into(), None).unwrap();
    let fresh = fs::read(fresh).unwrap();
    fs::write(&path, &fresh).unwrap();

    edit_password(&v, "Bank Login", "Bank Login", "changed");
    let err = v.save().unwrap_err();
    assert!(matches!(err, VaultError::ChangedOnDisk), "{err:?}");
    assert_eq!(fs::read(&path).unwrap(), fresh);
    assert!(v.is_dirty());
}

fn draft(title: &str) -> EntryDraft {
    EntryDraft {
        id: None,
        title: title.into(),
        username: String::new(),
        password: String::new(),
        url: String::new(),
        notes: String::new(),
        custom_fields: None,
        tags: None,
        extra_urls: None,
    }
}

#[test]
fn save_merges_changes_made_by_another_app() {
    let (_d, path) = temp_copy();
    let (a, b) = (open(&path), open(&path));
    edit_password(&a, "Bank Login", "Bank Login", "from-a");
    assert!(!a.save().unwrap());
    b.save_entry(b.root().id, draft("New")).unwrap();
    assert!(b.save().unwrap());
    assert!(!b.is_dirty());

    for v in [b, open(&path)] {
        assert!(find_title(&v.root(), "New").is_some());
        let id = find_title(&v.root(), "Bank Login").unwrap();
        assert_eq!(v.entry(id).unwrap().password, "from-a");
    }
}

#[test]
fn merge_keeps_both_versions_of_an_entry_edited_twice() {
    let (_d, path) = temp_copy();
    let (a, b) = (open(&path), open(&path));
    edit_password(&a, "Bank Login", "Bank Login", "from-a");
    // KDBX times have second resolution; b's edit must be the newer one
    std::thread::sleep(std::time::Duration::from_millis(1100));
    edit_password(&b, "Bank Login", "Bank Login", "from-b");
    assert!(!a.save().unwrap());
    assert!(b.save().unwrap());

    let db = parse(&fs::read(&path).unwrap());
    let e = bank(&db);
    assert_eq!(e.get(fields::PASSWORD), Some("from-b"));
    let history = e.history.as_ref().unwrap().get_entries();
    assert!(history
        .iter()
        .any(|h| h.get(fields::PASSWORD) == Some("from-a")));
}

#[test]
fn merge_applies_a_deletion_from_the_other_app() {
    let (_d, path) = temp_copy();
    let (a, b) = (open(&path), open(&path));
    a.delete_entry(find_title(&a.root(), "Root Note").unwrap())
        .unwrap();
    a.empty_recycle_bin().unwrap();
    assert!(!a.save().unwrap());
    edit_password(&b, "Visa", "Visa", "changed");
    assert!(b.save().unwrap());

    let again = open(&path);
    assert!(find_title(&again.root(), "Root Note").is_none());
    assert!(find_title(&b.root(), "Root Note").is_none());
    let visa = find_title(&again.root(), "Visa").unwrap();
    assert_eq!(again.entry(visa).unwrap().password, "changed");
}

/// Attachments of the Bank Login entry: every history version, oldest first, then the current one.
fn bank_versions(db: &Database) -> Vec<Vec<(String, Vec<u8>)>> {
    let e = bank(db);
    let atts = |e: &EntryRef<'_>| {
        let mut v: Vec<_> = e
            .attachments_named()
            .map(|(n, a)| (n.to_string(), a.get().clone()))
            .collect();
        v.sort();
        v
    };
    let n = e.history.as_ref().map_or(0, |h| h.get_entries().len());
    let mut versions: Vec<_> = (0..n).map(|i| atts(&e.historical(i).unwrap())).collect();
    versions.push(atts(&e));
    versions
}

#[test]
fn merge_keeps_attachments() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let bank_id = find_title(&v.root(), "Bank Login").unwrap();
    v.add_attachment(bank_id.clone(), "extra.bin".into(), b"extra".to_vec())
        .unwrap();
    // distinct timestamps: the crate pairs history versions by modification time (seconds)
    std::thread::sleep(std::time::Duration::from_millis(1100));
    v.add_attachment(bank_id, "note.txt".into(), b"new note".to_vec())
        .unwrap();
    v.save().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let before = bank_versions(&parse(&fs::read(&path).unwrap()));

    let (a, b) = (open(&path), open(&path));
    edit_password(&a, "Visa", "Visa", "changed");
    assert!(!a.save().unwrap());
    let id = find_title(&b.root(), "Bank Login").unwrap();
    let e = b.entry(id.clone()).unwrap();
    b.save_entry(
        e.group_id,
        EntryDraft {
            id: Some(id),
            title: e.title,
            username: e.username,
            password: e.password,
            url: e.url,
            notes: "edited by b".into(),
            custom_fields: None,
            tags: None,
            extra_urls: None,
        },
    )
    .unwrap();
    assert!(b.save().unwrap());

    let db = parse(&fs::read(&path).unwrap());
    let after = bank_versions(&db);
    // b's edit filed the previous current version in the history
    let mut expected = before.clone();
    expected.push(before.last().unwrap().clone());
    assert_eq!(after, expected);
    assert_eq!(bank(&db).get(fields::NOTES), Some("edited by b"));
    let again = open(&path);
    let visa = find_title(&again.root(), "Visa").unwrap();
    assert_eq!(again.entry(visa).unwrap().password, "changed");
}

#[test]
fn save_refuses_when_attachments_do_not_line_up() {
    let (_d, path) = temp_copy();
    let (a, b) = (open(&path), open(&path));
    a.add_attachment(
        find_title(&a.root(), "Visa").unwrap(),
        "x.txt".into(),
        b"a".to_vec(),
    )
    .unwrap();
    assert!(!a.save().unwrap());
    let written = fs::read(&path).unwrap();
    b.add_attachment(
        find_title(&b.root(), "Root Note").unwrap(),
        "y.txt".into(),
        b"b".to_vec(),
    )
    .unwrap();
    let err = b.save().unwrap_err();
    assert!(matches!(err, VaultError::ChangedOnDisk), "{err:?}");
    assert_eq!(fs::read(&path).unwrap(), written);
    assert!(b.is_dirty());
}

#[cfg(unix)]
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

#[cfg(unix)]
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
    let out = v.export_bytes().unwrap();
    assert!(v.is_dirty());
    v.mark_saved(out.generation);
    assert!(!v.is_dirty());

    let again = Vault::open_bytes(out.bytes, Some(PASSWORD.into()), None).unwrap();
    assert!(again.root().children.iter().any(|c| c.name == "From bytes"));
}

fn bytes_vault() -> Arc<Vault> {
    Vault::open_bytes(fs::read(fixture()).unwrap(), Some(PASSWORD.into()), None).unwrap()
}

#[test]
fn merge_bytes_brings_in_changes_from_another_copy() {
    let (ours, theirs) = (bytes_vault(), bytes_vault());
    edit_password(&theirs, "Bank Login", "Bank Login", "from-theirs");
    theirs.save_entry(theirs.root().id, draft("Theirs New")).unwrap();
    ours.save_entry(ours.root().id, draft("Ours New")).unwrap();
    let out = ours.export_bytes().unwrap();
    ours.mark_saved(out.generation);

    ours.merge_bytes(theirs.export_bytes().unwrap().bytes).unwrap();

    assert!(ours.is_dirty(), "the merged vault differs from the file until it is written");
    assert!(find_title(&ours.root(), "Theirs New").is_some());
    assert!(find_title(&ours.root(), "Ours New").is_some());
    let id = find_title(&ours.root(), "Bank Login").unwrap();
    assert_eq!(ours.entry(id).unwrap().password, "from-theirs");
}

#[test]
fn merge_bytes_refuses_a_file_under_another_key() {
    let ours = bytes_vault();
    let other = Vault::create_bytes("Other".into(), "another-password".into(), None).unwrap();
    let err = ours.merge_bytes(other.export_bytes().unwrap().bytes).unwrap_err();
    assert!(matches!(err, VaultError::ChangedOnDisk), "{err:?}");
    assert!(!ours.is_dirty());
}

#[test]
fn merge_bytes_refuses_garbage() {
    let err = bytes_vault().merge_bytes(vec![1, 2, 3]).unwrap_err();
    assert!(matches!(err, VaultError::ChangedOnDisk), "{err:?}");
}

#[test]
fn mark_saved_keeps_dirty_when_an_edit_came_after_the_export() {
    let v = Vault::open_bytes(fs::read(fixture()).unwrap(), Some(PASSWORD.into()), None).unwrap();
    v.create_group(v.root().id, "First".into()).unwrap();
    let out = v.export_bytes().unwrap();
    v.create_group(v.root().id, "Second".into()).unwrap();
    v.mark_saved(out.generation);
    assert!(v.is_dirty(), "the second edit is not in the exported bytes");

    let again = Vault::open_bytes(out.bytes, Some(PASSWORD.into()), None).unwrap();
    let names: Vec<_> = again.root().children.iter().map(|c| c.name.clone()).collect();
    assert!(names.contains(&"First".to_string()) && !names.contains(&"Second".to_string()));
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
    edit_password(&v, "Bank Login", "Upgraded By Oxkey", "changed");
    v.save().unwrap();
    if let Some(xml) = keepassxc_export(&path) {
        assert!(xml.contains("Upgraded By Oxkey"));
    }
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_reads_saved_file() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Edited By Oxkey", "changed");
    v.save().unwrap();
    if let Some(xml) = keepassxc_export(&path) {
        assert!(xml.contains("Edited By Oxkey"));
    }
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_reads_created_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("New By Oxkey.kdbx");
    let path = path.to_str().unwrap();
    Vault::create(path.into(), PASSWORD.into(), None).unwrap();
    if let Some(xml) = keepassxc_export(path) {
        assert!(xml.contains("New By Oxkey"));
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

fn keepassxc_add(path: &str, title: &str) {
    use std::io::Write;
    let cli = std::env::var("KEEPASSXC_CLI").unwrap();
    let mut child = Command::new(cli)
        .args(["add", "-u", "someone", path, title])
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
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn merges_an_entry_added_by_keepassxc() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    keepassxc_add(&path, "Added By KeePassXC");
    edit_password(&v, "Bank Login", "Edited By Oxkey", "changed");
    assert!(v.save().unwrap());
    let xml = keepassxc_export(&path).unwrap();
    assert!(xml.contains("Added By KeePassXC"));
    assert!(xml.contains("Edited By Oxkey"));
}

#[test]
fn merge_keeps_history_order_of_untouched_entries() {
    let (_d, path) = temp_copy();
    let passwords = |db: &Database| {
        let e = bank(db);
        let history = e.history.as_ref().unwrap().get_entries();
        history
            .iter()
            .map(|h| h.get(fields::PASSWORD).unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let before = passwords(&parse(&fs::read(&path).unwrap()));
    assert_eq!(before, ["old-pass-1", "old-pass-2"]); // both stamped 2026-01-01 00:00:00

    let (a, b) = (open(&path), open(&path));
    edit_password(&a, "Visa", "Visa", "from-a");
    assert!(!a.save().unwrap());
    edit_password(&b, "Root Note", "Root Note", "from-b");
    assert!(b.save().unwrap());

    assert_eq!(passwords(&parse(&fs::read(&path).unwrap())), before);
}

#[cfg(windows)]
#[test]
fn save_waits_for_a_briefly_locked_file() {
    use std::os::windows::fs::OpenOptionsExt;

    let (_d, path) = temp_copy();
    let v = open(&path);
    edit_password(&v, "Bank Login", "Bank Login", "changed");
    // share read and write but not delete: renaming over the file fails while the handle is open
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1 | 0x2)
        .open(&path)
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(lock);
    });
    v.save().unwrap();
    release.join().unwrap();
    assert!(find_title(&open(&path).root(), "Bank Login").is_some());
}
