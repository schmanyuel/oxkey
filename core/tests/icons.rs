use std::{fs, sync::Arc};

use oxkey_core::{EntryDraft, EntryIcon, GroupNode, Vault, VaultError};

const PASSWORD: &str = "weakbox-test";
const BANK: &str = "00000000-0000-0000-0000-000000000012"; // custom icon, 2 history versions
const MAIL: &str = "00000000-0000-0000-0000-000000000010"; // plain entry
const VISA: &str = "00000000-0000-0000-0000-000000000013"; // plain entry
const BANK_ICON: &str = "00000000-0000-0000-0000-000000000020";

/// A valid 1x1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x64, 0x60, 0xF8, 0xFF,
    0x1F, 0x00, 0x01, 0x87, 0x01, 0x80, 0xEB, 0x47, 0xBA, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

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

fn builtin(index: u32) -> EntryIcon {
    EntryIcon::Builtin { index }
}

fn all_groups(g: &GroupNode, out: &mut Vec<GroupNode>) {
    out.push(g.clone());
    for c in &g.children {
        all_groups(c, out);
    }
}

#[test]
fn reports_icons_in_tree_and_detail() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let mut groups = vec![];
    all_groups(&v.root(), &mut groups);
    assert!(groups.iter().all(|g| g.icon == builtin(48)));
    let entries: Vec<_> = groups.iter().flat_map(|g| g.entries.clone()).collect();
    let bank = entries.iter().find(|e| e.id == BANK).unwrap();
    assert!(matches!(&bank.icon, EntryIcon::Custom { id } if id.len() == 36));
    assert!(entries
        .iter()
        .filter(|e| e.id != BANK)
        .all(|e| e.icon == builtin(0)));
    assert_eq!(v.entry(MAIL.into()).unwrap().icon, builtin(0));
    let EntryIcon::Custom { id } = v.entry(BANK.into()).unwrap().icon else {
        panic!("Bank Login has a custom icon");
    };
    assert_eq!(id, BANK_ICON);
    assert!(v.custom_icon(id).unwrap().starts_with(&PNG[..8]));
    assert!(matches!(
        v.custom_icon("00000000-0000-0000-0000-0000000000ff".into()),
        Err(VaultError::NotFound { .. })
    ));
    assert!(matches!(
        v.custom_icon("nope".into()),
        Err(VaultError::NotFound { .. })
    ));
}

#[test]
fn set_builtin_icon_tracks_history_and_is_idempotent() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    assert!(!v.is_dirty());
    v.set_entry_icon(MAIL.into(), builtin(19)).unwrap();
    assert_eq!(v.entry(MAIL.into()).unwrap().icon, builtin(19));
    assert_eq!(v.entry_history(MAIL.into()).unwrap().len(), 1);
    assert!(v.is_dirty());
    v.save().unwrap();
    assert!(!v.is_dirty());
    v.set_entry_icon(MAIL.into(), builtin(19)).unwrap();
    assert_eq!(v.entry_history(MAIL.into()).unwrap().len(), 1);
    assert!(!v.is_dirty());
}

#[test]
fn rejects_bad_icons() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    assert!(matches!(
        v.set_entry_icon(MAIL.into(), builtin(69)),
        Err(VaultError::InvalidOperation { .. })
    ));
    assert!(matches!(
        v.set_entry_icon(
            MAIL.into(),
            EntryIcon::Custom {
                id: "00000000-0000-0000-0000-0000000000ff".into()
            }
        ),
        Err(VaultError::NotFound { .. })
    ));
    assert!(matches!(
        v.set_entry_icon("00000000-0000-0000-0000-0000000000ff".into(), builtin(1)),
        Err(VaultError::NotFound { .. })
    ));
    assert!(!v.is_dirty());
    assert!(v.entry_history(MAIL.into()).unwrap().is_empty());
}

#[test]
fn set_existing_custom_icon() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let custom = EntryIcon::Custom {
        id: BANK_ICON.into(),
    };
    v.set_entry_icon(MAIL.into(), custom.clone()).unwrap();
    assert_eq!(v.entry(MAIL.into()).unwrap().icon, custom);
    // back to a built-in one
    v.set_entry_icon(BANK.into(), builtin(3)).unwrap();
    assert_eq!(v.entry(BANK.into()).unwrap().icon, builtin(3));
    assert_eq!(v.entry_history(BANK.into()).unwrap().len(), 3);
}

#[test]
fn set_icon_image_reuses_identical_png_and_survives_save() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let id = v.set_entry_icon_image(MAIL.into(), PNG.to_vec()).unwrap();
    assert_eq!(
        v.entry(MAIL.into()).unwrap().icon,
        EntryIcon::Custom { id: id.clone() }
    );
    assert_eq!(v.custom_icon(id.clone()).unwrap(), PNG);
    assert_eq!(v.entry_history(MAIL.into()).unwrap().len(), 1);
    assert!(v.is_dirty());
    let again = v.set_entry_icon_image(VISA.into(), PNG.to_vec()).unwrap();
    assert_eq!(again, id);
    v.save().unwrap();

    let v = open(&path);
    assert_eq!(
        v.entry(MAIL.into()).unwrap().icon,
        EntryIcon::Custom { id: id.clone() }
    );
    assert_eq!(v.entry(VISA.into()).unwrap().icon, EntryIcon::Custom { id });
    // the fixture's own icon plus the one new image
    let mut groups = vec![];
    all_groups(&v.root(), &mut groups);
    let custom_ids: std::collections::HashSet<_> = groups
        .iter()
        .flat_map(|g| g.entries.iter())
        .filter_map(|e| match &e.icon {
            EntryIcon::Custom { id } => Some(id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(custom_ids.len(), 2);
}

#[test]
fn same_image_twice_on_one_entry_changes_nothing() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let id = v.set_entry_icon_image(MAIL.into(), PNG.to_vec()).unwrap();
    v.save().unwrap();
    assert_eq!(
        v.set_entry_icon_image(MAIL.into(), PNG.to_vec()).unwrap(),
        id
    );
    assert_eq!(v.entry_history(MAIL.into()).unwrap().len(), 1);
    assert!(!v.is_dirty());
}

fn set_tags(v: &Vault, id: &str, tags: &[&str]) {
    let e = v.entry(id.into()).unwrap();
    v.save_entry(
        e.group_id,
        EntryDraft {
            id: Some(id.into()),
            title: e.title,
            username: e.username,
            password: e.password,
            url: e.url,
            notes: e.notes,
            custom_fields: None,
            tags: Some(tags.iter().map(|t| t.to_string()).collect()),
            extra_urls: None,
        },
    )
    .unwrap();
}

#[test]
fn restore_version_brings_back_icon_and_tags() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    set_tags(&v, MAIL, &["work", "mail"]);
    v.set_entry_icon(MAIL.into(), builtin(19)).unwrap();
    set_tags(&v, MAIL, &["other"]);
    // history: [no tags, icon 0], [work+mail, icon 0], [work+mail, icon 19]
    let h = v.entry_history(MAIL.into()).unwrap();
    assert_eq!(h.len(), 3);
    v.restore_version(MAIL.into(), 1).unwrap();
    let e = v.entry(MAIL.into()).unwrap();
    assert_eq!(e.icon, builtin(0));
    assert_eq!(e.tags, vec!["work".to_string(), "mail".to_string()]);
    v.restore_version(MAIL.into(), 2).unwrap();
    assert_eq!(v.entry(MAIL.into()).unwrap().icon, builtin(19));

    // a custom icon comes back too
    v.set_entry_icon(BANK.into(), builtin(3)).unwrap();
    let last = v.entry_history(BANK.into()).unwrap().len() as u32 - 1;
    v.restore_version(BANK.into(), last).unwrap();
    assert_eq!(
        v.entry(BANK.into()).unwrap().icon,
        EntryIcon::Custom {
            id: BANK_ICON.into()
        }
    );
}

#[test]
fn set_icon_image_reuses_the_fixture_icon() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let bytes = v.custom_icon(BANK_ICON.into()).unwrap();
    let id = v.set_entry_icon_image(MAIL.into(), bytes).unwrap();
    assert_eq!(id, BANK_ICON);
}

#[test]
fn rejects_non_png_and_oversized_images() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let mut big = PNG.to_vec();
    big.resize(256 * 1024 + 1, 0);
    for bad in [b"GIF89a....".to_vec(), vec![], big] {
        assert!(matches!(
            v.set_entry_icon_image(MAIL.into(), bad),
            Err(VaultError::InvalidOperation { .. })
        ));
    }
    assert!(!v.is_dirty());
    let mut max = PNG.to_vec();
    max.resize(256 * 1024, 0);
    v.set_entry_icon_image(MAIL.into(), max).unwrap();
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn keepassxc_reads_icons() {
    use std::{io::Write, process::Command};
    let Ok(cli) = std::env::var("KEEPASSXC_CLI") else {
        eprintln!("KEEPASSXC_CLI not set");
        return;
    };
    let (_d, path) = temp_copy();
    let v = open(&path);
    v.set_entry_icon(MAIL.into(), builtin(19)).unwrap();
    v.set_entry_icon_image(VISA.into(), PNG.to_vec()).unwrap();
    v.save().unwrap();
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
    assert!(xml.contains("<IconID>19</IconID>"));
    // the new image is stored beside the fixture's
    assert_eq!(xml.matches("<CustomIconUUID>").count(), 2);
    assert_eq!(xml.matches("<Icon>").count(), 2);
}

#[test]
fn set_group_icon_survives_save() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let group = v.root().children[0].id.clone();
    v.set_group_icon(group.clone(), builtin(62)).unwrap();
    assert!(v.is_dirty());
    v.save().unwrap();
    let v = open(&path);
    let mut groups = vec![];
    all_groups(&v.root(), &mut groups);
    assert_eq!(groups.iter().find(|g| g.id == group).unwrap().icon, builtin(62));
}

#[test]
fn set_group_icon_rejects_bad_input() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let group = v.root().children[0].id.clone();
    assert!(matches!(v.set_group_icon(group.clone(), builtin(69)), Err(VaultError::InvalidOperation { .. })));
    assert!(matches!(
        v.set_group_icon(group, EntryIcon::Custom { id: BANK_ICON.into() }),
        Err(VaultError::InvalidOperation { .. })
    ));
    assert!(matches!(
        v.set_group_icon("00000000-0000-0000-0000-0000000000ff".into(), builtin(1)),
        Err(VaultError::NotFound { .. })
    ));
}
