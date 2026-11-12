use std::{fs, sync::Arc};

use oxkey_core::{EntryDraft, Vault};

const PASSWORD: &str = "weakbox-test";
const BANK: &str = "00000000-0000-0000-0000-000000000012";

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

fn tags(items: &[&str]) -> Option<Vec<String>> {
    Some(items.iter().map(|s| s.to_string()).collect())
}

/// Saves the bank entry unchanged apart from `tags`.
fn set_tags(v: &Vault, tags: Option<Vec<String>>) {
    let e = v.entry(BANK.into()).unwrap();
    v.save_entry(
        e.group_id,
        EntryDraft {
            id: Some(BANK.into()),
            title: e.title,
            username: e.username,
            password: e.password,
            url: e.url,
            notes: e.notes,
            custom_fields: None,
            tags,
            extra_urls: None,
        },
    )
    .unwrap();
}

#[test]
fn create_normalizes_tags() {
    let (_dir, path) = temp_copy();
    let v = open(&path);
    let group = v.entry(BANK.into()).unwrap().group_id;
    let id = v
        .save_entry(
            group,
            EntryDraft {
                id: None,
                title: "Tagged".into(),
                username: String::new(),
                password: String::new(),
                url: String::new(),
                notes: String::new(),
                custom_fields: None,
                tags: tags(&["Work", " finance ; Bank", "work", ""]),
                extra_urls: None,
            },
        )
        .unwrap();
    assert_eq!(v.entry(id).unwrap().tags, ["Work", "finance", "Bank"]);
}

#[test]
fn update_none_keeps_and_some_empty_clears() {
    let (_dir, path) = temp_copy();
    let v = open(&path);
    set_tags(&v, tags(&["a", "b"]));
    set_tags(&v, None);
    assert_eq!(v.entry(BANK.into()).unwrap().tags, ["a", "b"]);
    set_tags(&v, Some(vec![]));
    assert!(v.entry(BANK.into()).unwrap().tags.is_empty());
}

#[test]
fn same_tags_add_no_history() {
    let (_dir, path) = temp_copy();
    let v = open(&path);
    set_tags(&v, tags(&["a", "b"]));
    let before = v.entry_history(BANK.into()).unwrap().len();
    set_tags(&v, tags(&["a", "b", "A"]));
    assert_eq!(v.entry_history(BANK.into()).unwrap().len(), before);
    set_tags(&v, tags(&["a", "c"]));
    assert_eq!(v.entry_history(BANK.into()).unwrap().len(), before + 1);
}

#[test]
fn tags_survive_save_and_search_finds_them() {
    let (_dir, path) = temp_copy();
    let v = open(&path);
    set_tags(&v, tags(&["zebra", "Quokka"]));
    v.save().unwrap();
    let v = open(&path);
    assert_eq!(v.entry(BANK.into()).unwrap().tags, ["zebra", "Quokka"]);
    let hits = v.search("quokka".into());
    assert!(hits.iter().any(|h| h.id == BANK));
}
