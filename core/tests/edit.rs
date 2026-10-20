use weakbox_core::{EntryDraft, GroupNode, Vault, VaultError};

fn open() -> std::sync::Arc<Vault> {
    Vault::open(
        format!(
            "{}/tests/fixtures/kdbx4-password.kdbx",
            env!("CARGO_MANIFEST_DIR")
        ),
        Some("weakbox-test".into()),
        None,
    )
    .unwrap()
}

fn find_group(g: &GroupNode, name: &str) -> Option<GroupNode> {
    if g.name == name {
        return Some(g.clone());
    }
    g.children.iter().find_map(|c| find_group(c, name))
}

fn find_title(g: &GroupNode, title: &str) -> Option<String> {
    g.entries
        .iter()
        .find(|e| e.title == title)
        .map(|e| e.id.clone())
        .or_else(|| g.children.iter().find_map(|c| find_title(c, title)))
}

fn draft(id: Option<String>, title: &str, password: &str) -> EntryDraft {
    EntryDraft {
        id,
        title: title.into(),
        username: "user".into(),
        password: password.into(),
        url: "https://example.org".into(),
        notes: "note".into(),
    }
}

#[test]
fn create_entry_appears_in_group() {
    let v = open();
    let email = find_group(&v.root(), "Email").unwrap();
    let id = v
        .save_entry(email.id.clone(), draft(None, "New", "pw-1"))
        .unwrap();
    let e = v.entry(id.clone()).unwrap();
    assert_eq!((e.title.as_str(), e.password.as_str()), ("New", "pw-1"));
    assert_eq!(e.group_id, email.id);
    assert!(e.custom_fields.is_empty());
    let after = find_group(&v.root(), "Email").unwrap();
    assert_eq!(after.entries.len(), email.entries.len() + 1);
    assert!(after.entries.iter().any(|s| s.id == id));
}

#[test]
fn edit_entry_updates_fields_and_keeps_custom_fields() {
    let v = open();
    let id = find_title(&v.root(), "Bank Login").unwrap();
    let before = v.entry(id.clone()).unwrap();
    let saved = v
        .save_entry(
            before.group_id.clone(),
            draft(Some(id.clone()), "Bank 2", "new-pw"),
        )
        .unwrap();
    assert_eq!(saved, id);
    let after = v.entry(id).unwrap();
    assert_eq!(
        (after.title.as_str(), after.password.as_str()),
        ("Bank 2", "new-pw")
    );
    assert_eq!(after.group_id, before.group_id);
    assert_eq!(after.custom_fields.len(), before.custom_fields.len());
    let pin = after.custom_fields.iter().find(|f| f.key == "PIN").unwrap();
    assert_eq!(pin.value, "4242");
    assert!(pin.protected);
}

#[test]
fn move_entry_between_groups() {
    let v = open();
    let id = find_title(&v.root(), "Bank Login").unwrap();
    let email = find_group(&v.root(), "Email").unwrap();
    v.save_entry(
        email.id.clone(),
        draft(Some(id.clone()), "Bank Login", "bank-pass-3"),
    )
    .unwrap();
    assert_eq!(v.entry(id.clone()).unwrap().group_id, email.id);
    let banking = find_group(&v.root(), "Banking").unwrap();
    assert!(!banking.entries.iter().any(|e| e.id == id));
}

#[test]
fn save_entry_into_unknown_group_is_not_found() {
    let v = open();
    let err = v
        .save_entry(
            "00000000-0000-0000-0000-00000000ffff".into(),
            draft(None, "x", "y"),
        )
        .unwrap_err();
    assert!(matches!(err, VaultError::NotFound { .. }), "{err:?}");
    assert!(!v.is_dirty());
}

#[test]
fn delete_entry_removes_it() {
    let v = open();
    let id = find_title(&v.root(), "Bank Login").unwrap();
    v.delete_entry(id.clone()).unwrap();
    assert!(matches!(v.entry(id), Err(VaultError::NotFound { .. })));
    assert!(find_title(&v.root(), "Bank Login").is_none());
}

#[test]
fn delete_unknown_entry_is_not_found() {
    let v = open();
    let err = v
        .delete_entry("00000000-0000-0000-0000-00000000ffff".into())
        .unwrap_err();
    assert!(matches!(err, VaultError::NotFound { .. }), "{err:?}");
}

#[test]
fn create_rename_delete_group() {
    let v = open();
    let root = v.root();
    let gid = v.create_group(root.id.clone(), "Work".into()).unwrap();
    assert!(find_group(&v.root(), "Work").is_some());
    v.rename_group(gid.clone(), "Office".into()).unwrap();
    assert!(find_group(&v.root(), "Work").is_none());
    let office = find_group(&v.root(), "Office").unwrap();
    assert_eq!(office.id, gid);
    // deleting a group takes its entries with it
    let eid = v
        .save_entry(gid.clone(), draft(None, "In office", "p"))
        .unwrap();
    v.delete_group(gid).unwrap();
    assert!(find_group(&v.root(), "Office").is_none());
    assert!(matches!(v.entry(eid), Err(VaultError::NotFound { .. })));
}

#[test]
fn delete_root_group_is_invalid_operation() {
    let v = open();
    let err = v.delete_group(v.root().id).unwrap_err();
    assert!(
        matches!(err, VaultError::InvalidOperation { .. }),
        "{err:?}"
    );
    assert!(!v.is_dirty());
}

#[test]
fn edits_set_dirty() {
    let v = open();
    assert!(!v.is_dirty());
    v.create_group(v.root().id, "G".into()).unwrap();
    assert!(v.is_dirty());
}
