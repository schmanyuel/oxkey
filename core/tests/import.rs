use std::{fs, sync::Arc};

use oxkey_core::{
    read_csv, read_import, read_import_data, read_import_file, totp, GroupNode, ImportField, Vault,
    VaultError,
};

const PASSWORD: &str = "weakbox-test";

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

fn find_group(g: &GroupNode, name: &str) -> Option<GroupNode> {
    if g.name == name {
        return Some(g.clone());
    }
    g.children.iter().find_map(|c| find_group(c, name))
}

/// Synthetic Bitwarden-style export with an extra column the user maps to a custom field.
const BITWARDEN: &str = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp,PIN
Work/Mail,,login,Mail,\"multi
line\",,0,https://mail.example,alice,mail-secret,JBSWY3DPEHPK3PXP,1234
,,login,,,,0,https://www.shop.example/login,bob,shop-secret,steam://JBSWY3DPEHPK3PXP,
Work,,login,Broken OTP,,,0,,carol,pw,not a secret!,
,,,,,,,,,,,
";

#[test]
fn imports_rows_into_a_new_group_and_survives_save() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let mut table = read_csv(BITWARDEN.into()).unwrap();
    assert_eq!(table.rows.len(), 4);
    let pin = table.headers.iter().position(|h| h == "PIN").unwrap();
    assert_eq!(table.mapping[pin], ImportField::Ignore);
    table.mapping[pin] = ImportField::Custom;

    let result = v
        .import_csv(v.root().id, "Bitwarden".into(), table)
        .unwrap();
    assert_eq!(result.entries, 3); // the empty row is skipped
    assert!(v.is_dirty());
    v.save().unwrap();

    let v = open(&path);
    let top = find_group(&v.root(), "Bitwarden").unwrap();
    assert_eq!(top.id, result.group_id);
    let work = top.children.iter().find(|g| g.name == "Work").unwrap();
    let mail_group = work.children.iter().find(|g| g.name == "Mail").unwrap();

    let mail = v.entry(mail_group.entries[0].id.clone()).unwrap();
    assert_eq!(
        (
            mail.title.as_str(),
            mail.username.as_str(),
            mail.password.as_str()
        ),
        ("Mail", "alice", "mail-secret")
    );
    assert_eq!(mail.notes, "multi\nline");
    assert!(mail
        .custom_fields
        .iter()
        .any(|f| f.key == "PIN" && f.value == "1234"));
    assert_eq!(totp(mail.custom_fields, 59).unwrap().unwrap().code.len(), 6);

    // no name: the title comes from the URL; steam:// becomes a Steam code
    let shop = v.entry(top.entries[0].id.clone()).unwrap();
    assert_eq!(shop.title, "shop.example");
    assert_eq!(totp(shop.custom_fields, 59).unwrap().unwrap().code.len(), 5);

    // an unusable one-time code is kept as a plain field instead of being dropped
    let broken = v.entry(work.entries[0].id.clone()).unwrap();
    assert!(broken
        .custom_fields
        .iter()
        .any(|f| f.key == "login_totp" && f.value == "not a secret!"));
}

#[test]
fn keepassxc_root_level_is_dropped_and_tags_split() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let csv = "Group,Title,Username,Password,URL,Notes,Tags
Root,Top,u,p,,,a; b
Root/Email,Deep,u,p,,,
";
    let table = read_csv(csv.into()).unwrap();
    assert_eq!(table.mapping[6], ImportField::Tags);
    let r = v
        .import_csv(v.root().id, "KeePassXC".into(), table)
        .unwrap();
    assert_eq!(r.entries, 2);
    let top = find_group(&v.root(), "KeePassXC").unwrap();
    assert_eq!(top.entries[0].title, "Top");
    assert_eq!(top.children.len(), 1);
    assert_eq!(top.children[0].name, "Email");
    assert_eq!(top.children[0].entries[0].title, "Deep");
    // tags are searchable
    let hits = v.search("b".into());
    assert!(hits.iter().any(|e| e.title == "Top"));
}

#[test]
fn import_errors_change_nothing() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let mut table = read_csv("name,password\nA,B\n".into()).unwrap();
    let root = v.root().id;
    assert!(matches!(
        v.import_csv(root.clone(), " ".into(), table.clone()),
        Err(VaultError::InvalidOperation { .. })
    ));
    assert!(matches!(
        v.import_csv(
            "00000000-0000-0000-0000-0000000000ff".into(),
            "X".into(),
            table.clone()
        ),
        Err(VaultError::NotFound { .. })
    ));
    table.mapping.pop();
    assert!(matches!(
        v.import_csv(root, "X".into(), table),
        Err(VaultError::InvalidOperation { .. })
    ));
    assert!(!v.is_dirty());
}

/// Synthetic export in the shape of Bitwarden's unencrypted `.json`.
const BITWARDEN_JSON: &str = r#"{
  "encrypted": false,
  "folders": [{"id": "f1", "name": "Work/Mail"}],
  "items": [
    {"id": "1", "folderId": "f1", "type": 1, "name": "Mail", "notes": "n", "favorite": false,
     "fields": [{"name": "PIN", "value": "1234", "type": 1}, {"name": "Plan", "value": "pro", "type": 0}],
     "login": {"uris": [{"match": null, "uri": "https://mail.example"}, {"match": null, "uri": "https://webmail.example"}],
               "username": "alice", "password": "mail-secret", "totp": "JBSWY3DPEHPK3PXP"}},
    {"id": "2", "folderId": null, "type": 3, "name": "Visa", "notes": null,
     "card": {"cardholderName": "Alice Example", "brand": "Visa", "number": "4111111111111111",
              "expMonth": "12", "expYear": "2030", "code": "123"}},
    {"id": "3", "folderId": null, "type": 4, "name": "Me",
     "identity": {"firstName": "Alice", "lastName": "Example", "email": "alice@example.org", "ssn": "000-00-0000"}},
    {"id": "4", "folderId": null, "type": 2, "name": "Note", "notes": "just text", "secureNote": {"type": 0}}
  ]
}"#;

#[test]
fn imports_bitwarden_json_with_cards_identities_and_hidden_fields() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let table = read_import(format!("\u{feff}{BITWARDEN_JSON}")).unwrap();
    let mapping = |h: &str| table.mapping[table.headers.iter().position(|x| x == h).unwrap()];
    assert_eq!(mapping("Folder"), ImportField::Group);
    assert_eq!(mapping("Card Number"), ImportField::ProtectedCustom);
    assert_eq!(mapping("Card Brand"), ImportField::Custom);
    assert_eq!(mapping("PIN"), ImportField::ProtectedCustom);
    assert_eq!(mapping("Ssn"), ImportField::ProtectedCustom);

    let r = v
        .import_csv(v.root().id, "Bitwarden".into(), table)
        .unwrap();
    assert_eq!(r.entries, 4);
    v.save().unwrap();

    let v = open(&path);
    let top = find_group(&v.root(), "Bitwarden").unwrap();
    let mail_id = find_group(&top, "Mail").unwrap().entries[0].id.clone();
    let mail = v.entry(mail_id).unwrap();
    assert_eq!(
        (mail.url.as_str(), mail.password.as_str()),
        ("https://mail.example", "mail-secret")
    );
    let field = |e: &oxkey_core::EntryDetail, k: &str| {
        e.custom_fields
            .iter()
            .find(|f| f.key == k)
            .cloned()
            .unwrap()
    };
    assert!(field(&mail, "PIN").protected);
    assert!(!field(&mail, "Plan").protected);
    assert_eq!(field(&mail, "Other URLs").value, "https://webmail.example");
    assert!(totp(mail.custom_fields.clone(), 59).unwrap().is_some());

    let title = |t: &str| {
        top.entries
            .iter()
            .find(|e| e.title == t)
            .unwrap()
            .id
            .clone()
    };
    let visa = v.entry(title("Visa")).unwrap();
    assert_eq!(field(&visa, "Card Number").value, "4111111111111111");
    assert!(field(&visa, "Card Code").protected);
    let me = v.entry(title("Me")).unwrap();
    assert_eq!(field(&me, "First Name").value, "Alice");
    assert!(field(&me, "Ssn").protected);
    assert_eq!(v.entry(title("Note")).unwrap().notes, "just text");
}

#[test]
fn imports_1pux() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let sample = format!("{}/tests/fixtures/sample.1pux", env!("CARGO_MANIFEST_DIR"));
    let table = read_import_file(sample.clone()).unwrap();
    let in_memory = read_import_data(fs::read(&sample).unwrap()).unwrap();
    assert_eq!(in_memory.headers, table.headers);
    assert_eq!(in_memory.rows, table.rows);
    let mapping = |h: &str| table.mapping[table.headers.iter().position(|x| x == h).unwrap()];
    for (header, field) in [
        ("Vault", ImportField::Group),
        ("Title", ImportField::Title),
        ("Username", ImportField::Username),
        ("Password", ImportField::Password),
        ("URL", ImportField::Url),
        ("Notes", ImportField::Notes),
        ("Tags", ImportField::Tags),
        ("TOTP", ImportField::Otp),
        ("PIN", ImportField::ProtectedCustom),
        ("number", ImportField::ProtectedCustom),
    ] {
        assert_eq!(mapping(header), field, "{header}");
    }
    assert_eq!(
        table.warnings,
        [
            "The 1Password password history of 1 item is not imported.",
            "1 attachment is not imported."
        ]
    );

    let r = v
        .import_csv(v.root().id, "1Password".into(), table)
        .unwrap();
    assert_eq!(r.entries, 5);
    let top = find_group(&v.root(), "1Password").unwrap();
    let personal = find_group(&top, "Personal").unwrap();
    let mut titles: Vec<_> = personal.entries.iter().map(|e| e.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["DB", "Mail", "Me", "Visa"]);
    let archived = find_group(&find_group(&top, "Archive").unwrap(), "Personal").unwrap();
    assert_eq!(archived.entries.len(), 1);
    assert_eq!(archived.entries[0].title, "Old");
    assert_eq!(
        v.entry(archived.entries[0].id.clone()).unwrap().notes,
        "gone"
    );

    let entry = |t: &str| {
        let id = personal.entries.iter().find(|e| e.title == t).unwrap();
        v.entry(id.id.clone()).unwrap()
    };
    let field = |e: &oxkey_core::EntryDetail, k: &str| {
        e.custom_fields
            .iter()
            .find(|f| f.key == k)
            .cloned()
            .unwrap()
    };
    let mail = entry("Mail");
    assert_eq!(
        (
            mail.username.as_str(),
            mail.password.as_str(),
            mail.url.as_str(),
            mail.notes.as_str()
        ),
        (
            "alice",
            "mail-secret",
            "https://mail.example",
            "multi\nline"
        )
    );
    assert_eq!(field(&mail, "Other URLs").value, "https://webmail.example");
    assert!(mail
        .custom_fields
        .iter()
        .any(|f| f.value == "not-the-password"));
    assert!(field(&mail, "PIN").protected);
    assert_eq!(mail.tags, ["Work", "Mail"]);
    assert!(totp(mail.custom_fields.clone(), 59).unwrap().is_some());

    let visa = entry("Visa");
    assert_eq!(field(&visa, "expiry").value, "12/2025");
    assert_eq!(field(&visa, "valid from").value, "2020-01-01");
    assert!(field(&visa, "number").protected);
    let me = entry("Me");
    assert_eq!(
        field(&me, "address").value,
        "1 Main St\nSpringfield IL 62701\nus"
    );
    assert_eq!(field(&me, "email").value, "a@example.org");
    let db = entry("DB");
    assert_eq!(db.password, "db-secret");
    assert!(!db.custom_fields.iter().any(|f| f.value == "db-secret"));
    assert_eq!(field(&db, "server").value, "db.example");
}

#[test]
fn read_import_tells_csv_from_json_and_refuses_encrypted_exports() {
    assert_eq!(
        read_import("name,password\nA,B\n".into()).unwrap().mapping,
        [ImportField::Title, ImportField::Password]
    );
    assert!(matches!(
        read_import(
            r#"{"encrypted": true, "encKeyValidation_DO_NOT_EDIT": "x", "items": "x"}"#.into()
        ),
        Err(VaultError::InvalidOperation { .. })
    ));
}

fn import_xml_and_check(v: &Vault, xml: String) {
    let table = read_import(xml).unwrap();
    let r = v.import_csv(v.root().id, "XML".into(), table).unwrap();
    assert_eq!(r.entries, 5);
    let top = find_group(&v.root(), "XML").unwrap();
    let banking = top.children.iter().find(|g| g.name == "Banking").unwrap();
    let bank = v.entry(banking.entries[0].id.clone()).unwrap();
    assert_eq!(
        (bank.title.as_str(), bank.password.as_str()),
        ("Bank Login", "bank-pass-3")
    );
    assert!(bank
        .custom_fields
        .iter()
        .any(|f| f.key == "PIN" && f.value == "4242"));
    assert_eq!(banking.children[0].entries[0].title, "Visa");
}

#[test]
fn imports_keepass_xml() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let xml = fs::read_to_string(format!(
        "{}/tests/fixtures/fixture.xml",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    import_xml_and_check(&v, xml);
}

#[test]
#[ignore = "needs KEEPASSXC_CLI"]
fn imports_keepassxc_xml_export() {
    use std::{io::Write, process::Command};
    let Ok(cli) = std::env::var("KEEPASSXC_CLI") else {
        eprintln!("KEEPASSXC_CLI not set");
        return;
    };
    let (_d, path) = temp_copy();
    let mut child = Command::new(cli)
        .args(["export", "-q", "--format", "xml", &path])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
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
    import_xml_and_check(&open(&path), String::from_utf8(out.stdout).unwrap());
}

#[test]
fn read_import_file_decodes_latin1_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("export.csv");
    fs::write(&path, b"name,password\nCaf\xE9,p\n").unwrap();
    let table = read_import_file(path.to_str().unwrap().into()).unwrap();
    assert_eq!(table.rows, [vec!["Café", "p"]]);
}

#[test]
fn read_import_file_rejects_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing.1pux");
    assert!(matches!(
        read_import_file(path.to_str().unwrap().into()),
        Err(VaultError::Io { .. })
    ));
}

/// Synthetic Psono CSV export, cut down to the columns the rows use.
const PSONO: &str = "path,type,urlfilter,website_password_title,website_password_url,website_password_username,website_password_password,website_password_notes,website_password_auto_submit,website_password_url_filter,website_password_totp_period,website_password_totp_algorithm,website_password_totp_digits,website_password_totp_code,application_password_title,application_password_username,application_password_password,passkey_title,passkey_private_key,credit_card_title,credit_card_number,custom_fields,tags
\\,website_password,mail.example,Mail,https://mail.example,alice,mail-secret,,true,mail.example,30,SHA1,6,JBSWY3DPEHPK3PXP,,,,,,,,\"[{\"\"name\"\":\"\"PIN\"\",\"\"type\"\":\"\"password\"\",\"\"value\"\":\"\"1234\"\"}]\",\"[\"\"work\"\",\"\"mail\"\"]\"
\\Work\\Dev\\,website_password,git.example,Git,https://git.example,bob,git-secret,,,git.example,30,SHA1,6,,,,,,,,,[],[]
\\Work\\,application_password,,,,,,,,,,,,,App,carol,app-secret,,,,,[],[]
\\,passkey,,,,,,,,,,,,,,,,Key,secret-key,,,[],[]
\\,credit_card,,,,,,,,,,,,,,,,,,Visa,4111111111111111,[],[]
";

#[test]
fn imports_psono_csv() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let table = read_import(PSONO.into()).unwrap();
    assert_eq!(table.rows.len(), 4); // the passkey is left out and reported
    assert_eq!(table.warnings.len(), 1);
    assert!(!table.mapping.contains(&ImportField::Ignore));
    let r = v.import_csv(v.root().id, "Psono".into(), table).unwrap();
    assert_eq!(r.entries, 4);

    let top = find_group(&v.root(), "Psono").unwrap();
    let mail = v.entry(top.entries[0].id.clone()).unwrap();
    assert_eq!(
        (mail.title.as_str(), mail.username.as_str(), mail.password.as_str(), mail.url.as_str()),
        ("Mail", "alice", "mail-secret", "https://mail.example")
    );
    assert_eq!(mail.tags, ["work", "mail"]);
    assert!(mail
        .custom_fields
        .iter()
        .any(|f| f.key == "PIN" && f.value == "1234" && f.protected));
    assert_eq!(totp(mail.custom_fields, 59).unwrap().unwrap().code.len(), 6);

    let card = v.entry(top.entries[1].id.clone()).unwrap();
    assert_eq!(card.title, "Visa");
    assert!(card
        .custom_fields
        .iter()
        .any(|f| f.key == "Number" && f.value == "4111111111111111" && f.protected));

    // `\Work\Dev\` becomes Work > Dev
    let work = top.children.iter().find(|g| g.name == "Work").unwrap();
    let app = v.entry(work.entries[0].id.clone()).unwrap();
    assert_eq!((app.title.as_str(), app.password.as_str()), ("App", "app-secret"));
    assert_eq!(work.children[0].name, "Dev");
    assert_eq!(work.children[0].entries[0].title, "Git");
}
