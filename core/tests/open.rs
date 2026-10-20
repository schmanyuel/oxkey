use weakbox_core::{EntryDetail, GroupNode, Vault, VaultError};

const PASSWORD: &str = "weakbox-test";

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn open(name: &str) -> Result<std::sync::Arc<Vault>, VaultError> {
    Vault::open(fixture(name), Some(PASSWORD.into()), None)
}

fn entry_count(g: &GroupNode) -> usize {
    g.entries.len() + g.children.iter().map(entry_count).sum::<usize>()
}

fn find_title(g: &GroupNode, title: &str) -> Option<String> {
    g.entries
        .iter()
        .find(|e| e.title == title)
        .map(|e| e.id.clone())
        .or_else(|| g.children.iter().find_map(|c| find_title(c, title)))
}

fn assert_fixture_tree(v: &Vault) {
    let root = v.root();
    let names: Vec<&str> = root.children.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Email", "Banking"]);
    assert_eq!(entry_count(&root), 5);
}

fn bank_login(v: &Vault) -> EntryDetail {
    let id = find_title(&v.root(), "Bank Login").expect("Bank Login in tree");
    v.entry(id).unwrap()
}

#[test]
fn opens_kdbx4_with_password() {
    assert_fixture_tree(&open("kdbx4-password.kdbx").unwrap());
}

#[test]
fn opens_kdbx4_with_password_and_keyfile() {
    let v = Vault::open(
        fixture("kdbx4-keyfile.kdbx"),
        Some(PASSWORD.into()),
        Some(fixture("test.keyx")),
    )
    .unwrap();
    assert_fixture_tree(&v);
}

#[test]
fn keyfile_missing_is_wrong_credentials() {
    let err = open("kdbx4-keyfile.kdbx").err().unwrap();
    assert!(matches!(err, VaultError::WrongCredentials), "{err:?}");
}

#[test]
fn opens_kdbx3() {
    assert_fixture_tree(&open("kdbx3.kdbx").unwrap());
}

#[test]
fn wrong_password_is_wrong_credentials() {
    for name in ["kdbx4-password.kdbx", "kdbx3.kdbx"] {
        let err = Vault::open(fixture(name), Some("nope".into()), None)
            .err()
            .unwrap();
        assert!(
            matches!(err, VaultError::WrongCredentials),
            "{name}: {err:?}"
        );
    }
}

#[test]
fn garbage_file_is_invalid_file() {
    let err = open("garbage.kdbx").err().unwrap();
    assert!(matches!(err, VaultError::InvalidFile { .. }), "{err:?}");
}

#[test]
fn missing_file_is_io() {
    let err = open("does-not-exist.kdbx").err().unwrap();
    assert!(matches!(err, VaultError::Io { .. }), "{err:?}");
}

#[test]
fn entry_detail_has_custom_fields() {
    let d = bank_login(&open("kdbx4-password.kdbx").unwrap());
    assert_eq!(d.password, "bank-pass-3");
    assert_eq!(d.username, "alice");
    assert_eq!(d.notes, "Primary bank account");
    let pin = d
        .custom_fields
        .iter()
        .find(|f| f.key == "PIN")
        .expect("PIN");
    assert_eq!(pin.value, "4242");
    assert!(pin.protected);
    let account = d
        .custom_fields
        .iter()
        .find(|f| f.key == "Account")
        .expect("Account");
    assert!(!account.protected);
    assert_eq!(
        d.custom_fields.len(),
        2,
        "only non-standard fields are custom"
    );
}

#[test]
fn entry_detail_group_id_is_parent() {
    let v = open("kdbx4-password.kdbx").unwrap();
    let banking = v
        .root()
        .children
        .into_iter()
        .find(|c| c.name == "Banking")
        .unwrap();
    assert_eq!(bank_login(&v).group_id, banking.id);
}

#[test]
fn unicode_title_round_trips() {
    let v = open("kdbx4-password.kdbx").unwrap();
    let email = v
        .root()
        .children
        .into_iter()
        .find(|c| c.name == "Email")
        .unwrap();
    assert!(email.entries.iter().any(|e| e.title == "Ünïcødé 🔑"));
}

#[test]
fn unknown_entry_id_is_not_found() {
    let v = open("kdbx4-password.kdbx").unwrap();
    for id in ["ffffffff-ffff-ffff-ffff-ffffffffffff", "not-a-uuid"] {
        let err = v.entry(id.into()).err().unwrap();
        assert!(matches!(err, VaultError::NotFound { .. }), "{id}: {err:?}");
    }
}
