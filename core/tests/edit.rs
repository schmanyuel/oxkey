use oxkey_core::{EntryDraft, GroupNode, Vault, VaultError};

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
        custom_fields: None,
        tags: None,
        extra_urls: None,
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

fn bin(v: &Vault) -> GroupNode {
    let id = v.recycle_bin_id().unwrap();
    v.root().children.into_iter().find(|g| g.id == id).unwrap()
}

#[test]
fn delete_entry_moves_it_to_the_bin_then_removes_it() {
    let v = open();
    assert_eq!(v.recycle_bin_id(), None);
    let id = find_title(&v.root(), "Bank Login").unwrap();
    let banking = v.entry(id.clone()).unwrap().group_id;
    assert!(!v.deletes_permanently(id.clone()));

    v.delete_entry(id.clone()).unwrap();
    let b = bin(&v);
    assert_eq!(b.name, "Recycle Bin");
    assert_eq!(v.entry(id.clone()).unwrap().group_id, b.id);
    assert!(v.search("bank login".into()).is_empty());
    assert!(v.deletes_permanently(id.clone()));

    // the bin is a real KeePass recycle bin in the saved file
    let db = reparsed(&v);
    let saved = db.recycle_bin().unwrap();
    assert_eq!(saved.id().uuid().to_string(), b.id);
    assert_eq!(saved.enable_searching, Some(false));

    // restore puts it back where it was
    assert_eq!(v.restore(id.clone()).unwrap(), banking);
    assert_eq!(v.entry(id.clone()).unwrap().group_id, banking);

    v.delete_entry(id.clone()).unwrap();
    v.delete_entry(id.clone()).unwrap();
    assert!(matches!(v.entry(id), Err(VaultError::NotFound { .. })));
    assert!(find_title(&v.root(), "Bank Login").is_none());
}

#[test]
fn deleted_groups_go_to_the_bin_and_empty_bin_removes_all() {
    let v = open();
    let banking = find_group(&v.root(), "Banking").unwrap();
    let mail = find_title(&v.root(), "Work Mail").unwrap();
    v.delete_group(banking.id.clone()).unwrap();
    v.delete_entry(mail.clone()).unwrap();
    let b = bin(&v);
    assert_eq!(b.children.len(), 1);
    assert_eq!(b.children[0].children[0].name, "Cards"); // subgroups go along
    assert_eq!(b.entries.len(), 1);
    // groups in the bin, and the bin itself, are deleted for good
    assert!(v.deletes_permanently(banking.id.clone()));
    assert!(v.deletes_permanently(b.id.clone()));
    assert!(!v.deletes_permanently(v.root().children[0].id.clone()));

    // a restored group comes back under the root, its old parent
    assert_eq!(v.restore(banking.id.clone()).unwrap(), v.root().id);
    assert!(find_group(&v.root(), "Banking").is_some());
    assert!(v.restore(b.id.clone()).is_err());
    v.delete_group(banking.id.clone()).unwrap();

    v.empty_recycle_bin().unwrap();
    let b = bin(&v);
    assert!(b.children.is_empty() && b.entries.is_empty());
    assert!(find_title(&v.root(), "Visa").is_none());
    assert!(matches!(v.entry(mail), Err(VaultError::NotFound { .. })));
}

#[test]
fn delete_is_permanent_when_the_bin_is_off_or_inside() {
    // bin turned off in another client
    let mut db = reparsed(&open());
    db.meta.recyclebin_enabled = Some(false);
    let key = || keepass::DatabaseKey::new().with_password("weakbox-test");
    let mut bytes = Vec::new();
    db.save(&mut bytes, key()).unwrap();
    let v = Vault::open_bytes(bytes, Some("weakbox-test".into()), None).unwrap();
    let id = find_title(&v.root(), "Visa").unwrap();
    assert!(v.deletes_permanently(id.clone()));
    v.delete_entry(id.clone()).unwrap();
    assert!(v.entry(id).is_err());
    assert_eq!(v.recycle_bin_id(), None);

    // a group that contains the bin cannot move into it
    let v = open();
    let banking = find_group(&v.root(), "Banking").unwrap();
    let cards = find_group(&v.root(), "Cards").unwrap();
    let mut db = reparsed(&v);
    db.meta.recyclebin_uuid = Some(cards.id.parse().unwrap());
    let mut bytes = Vec::new();
    db.save(&mut bytes, key()).unwrap();
    let v = Vault::open_bytes(bytes, Some("weakbox-test".into()), None).unwrap();
    assert!(v.deletes_permanently(banking.id.clone()));
    v.delete_group(banking.id).unwrap();
    assert!(find_group(&v.root(), "Banking").is_none());
    assert_eq!(v.recycle_bin_id(), None);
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
fn move_to_group_moves_entries_and_groups() {
    let v = open();
    let id = find_title(&v.root(), "Bank Login").unwrap();
    let email = find_group(&v.root(), "Email").unwrap();
    let banking = find_group(&v.root(), "Banking").unwrap();
    v.move_to_group(id.clone(), email.id.clone()).unwrap();
    assert_eq!(v.entry(id).unwrap().group_id, email.id);
    assert!(v.is_dirty());
    // a group goes under another one, but never into itself or below itself
    v.move_to_group(banking.id.clone(), email.id.clone()).unwrap();
    let email = find_group(&v.root(), "Email").unwrap();
    assert!(email.children.iter().any(|g| g.id == banking.id));
    assert!(matches!(
        v.move_to_group(email.id.clone(), banking.id.clone()),
        Err(VaultError::InvalidOperation { .. })
    ));
    assert!(matches!(
        v.move_to_group(v.root().id, email.id.clone()),
        Err(VaultError::InvalidOperation { .. })
    ));
    // the bin is no target
    let bin_id = {
        v.delete_entry(find_title(&v.root(), "Bank Login").unwrap()).unwrap();
        bin(&v).id
    };
    assert!(matches!(
        v.move_to_group(email.id, bin_id),
        Err(VaultError::InvalidOperation { .. })
    ));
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
    // deleting a group for good takes its entries with it
    let eid = v
        .save_entry(gid.clone(), draft(None, "In office", "p"))
        .unwrap();
    v.delete_group(gid.clone()).unwrap();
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

fn reparsed(v: &Vault) -> keepass::Database {
    keepass::Database::parse(
        &v.to_bytes().unwrap(),
        keepass::DatabaseKey::new().with_password("weakbox-test"),
    )
    .unwrap()
}

#[test]
fn edit_keeps_protection_flag_of_standard_fields() {
    use keepass::db::fields;
    // another client protected Notes
    let mut db = keepass::Database::parse(
        &std::fs::read(format!(
            "{}/tests/fixtures/kdbx4-password.kdbx",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
        keepass::DatabaseKey::new().with_password("weakbox-test"),
    )
    .unwrap();
    let eid =
        keepass::db::EntryId::from_uuid("00000000-0000-0000-0000-000000000012".parse().unwrap());
    db.entry_mut(eid)
        .unwrap()
        .set_protected(fields::NOTES, "secret note");
    let mut bytes = Vec::new();
    db.save(
        &mut bytes,
        keepass::DatabaseKey::new().with_password("weakbox-test"),
    )
    .unwrap();

    let v = Vault::open_bytes(bytes, Some("weakbox-test".into()), None).unwrap();
    let id = find_title(&v.root(), "Bank Login").unwrap();
    let before = v.entry(id.clone()).unwrap();
    assert_eq!(before.notes, "secret note");
    v.save_entry(
        before.group_id,
        EntryDraft {
            id: Some(id.clone()),
            title: "Bank Login".into(),
            username: before.username,
            password: before.password,
            url: before.url,
            notes: "still secret".into(),
            custom_fields: None,
            tags: None,
            extra_urls: None,
        },
    )
    .unwrap();

    let after = reparsed(&v);
    let e = after
        .entry(keepass::db::EntryId::from_uuid(
            "00000000-0000-0000-0000-000000000012".parse().unwrap(),
        ))
        .unwrap();
    assert_eq!(e.get(fields::NOTES), Some("still secret"));
    assert!(e.fields[fields::NOTES].is_protected());
    assert!(!e.fields[fields::TITLE].is_protected());
}

#[test]
fn identical_draft_adds_no_history_and_is_not_dirty() {
    let v = open();
    let id = find_title(&v.root(), "Bank Login").unwrap();
    let d = v.entry(id.clone()).unwrap();
    let history_len = |v: &Vault| {
        reparsed(v)
            .entry(keepass::db::EntryId::from_uuid(
                "00000000-0000-0000-0000-000000000012".parse().unwrap(),
            ))
            .unwrap()
            .history
            .as_ref()
            .unwrap()
            .get_entries()
            .len()
    };
    let before = history_len(&v);
    let same = EntryDraft {
        id: Some(id.clone()),
        title: d.title.clone(),
        username: d.username.clone(),
        password: d.password.clone(),
        url: d.url.clone(),
        notes: d.notes.clone(),
        custom_fields: None,
        tags: None,
        extra_urls: None,
    };
    assert_eq!(v.save_entry(d.group_id.clone(), same).unwrap(), id);
    assert!(!v.is_dirty());
    assert_eq!(history_len(&v), before);
}

#[test]
fn custom_fields_are_replaced_when_given() {
    use oxkey_core::CustomField;
    let field = |key: &str, value: &str, protected: bool| CustomField {
        key: key.into(),
        value: value.into(),
        protected,
    };
    let v = open();
    let id = find_title(&v.root(), "Bank Login").unwrap();
    let d = v.entry(id.clone()).unwrap();
    let keys = |v: &Vault| {
        v.entry(id.clone())
            .unwrap()
            .custom_fields
            .into_iter()
            .map(|f| (f.key, f.value, f.protected))
            .collect::<Vec<_>>()
    };
    let with = |custom: Vec<CustomField>| EntryDraft {
        id: Some(id.clone()),
        title: d.title.clone(),
        username: d.username.clone(),
        password: d.password.clone(),
        url: d.url.clone(),
        notes: d.notes.clone(),
        custom_fields: Some(custom),
        tags: None,
        extra_urls: None,
    };

    // the same list in another order changes nothing
    let mut same = d.custom_fields.clone();
    same.reverse();
    v.save_entry(d.group_id.clone(), with(same)).unwrap();
    assert!(!v.is_dirty());

    // PIN changed and protected, Account removed, otp added
    v.save_entry(
        d.group_id.clone(),
        with(vec![
            field("PIN", "1111", true),
            field("otp", "otpauth://totp/x?secret=GEZA", true),
        ]),
    )
    .unwrap();
    assert!(v.is_dirty());
    assert_eq!(
        keys(&v),
        [
            ("PIN".into(), "1111".into(), true),
            ("otp".into(), "otpauth://totp/x?secret=GEZA".into(), true)
        ]
    );
    let e = v.entry(id.clone()).unwrap();
    assert_eq!(
        (e.title.as_str(), e.password.as_str()),
        ("Bank Login", "bank-pass-3")
    );

    // invalid lists are refused and change nothing
    for bad in [
        vec![field(" ", "x", false)],
        vec![field("Password", "x", false)],
        vec![field("PIN", "1", false), field("PIN", "2", false)],
    ] {
        assert!(matches!(
            v.save_entry(d.group_id.clone(), with(bad)),
            Err(VaultError::InvalidOperation { .. })
        ));
    }
    assert_eq!(keys(&v).len(), 2);

    // an empty list removes all custom fields
    v.save_entry(d.group_id.clone(), with(vec![])).unwrap();
    assert!(keys(&v).is_empty());
}

#[test]
fn summaries_say_whether_an_entry_has_totp() {
    let v = open();
    let group = v.root().id;
    for (title, otp) in [
        ("With", Some("otpauth://totp/x?secret=JBSWY3DPEHPK3PXP")),
        ("Without", None),
        ("Garbage", Some("garbage")),
    ] {
        let mut d = draft(None, title, "pw");
        d.custom_fields = otp.map(|o| {
            vec![oxkey_core::CustomField {
                key: "otp".into(),
                value: o.into(),
                protected: true,
            }]
        });
        v.save_entry(group.clone(), d).unwrap();
    }
    let has = |t: &str| {
        v.root()
            .entries
            .iter()
            .find(|e| e.title == t)
            .unwrap()
            .has_totp
    };
    assert_eq!(
        (has("With"), has("Without"), has("Garbage")),
        (true, false, false)
    );
}
