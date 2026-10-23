use std::fs;

use oxkey_core::{read_import, CustomField, EntryDraft, Vault};

const PASSWORD: &str = "weakbox-test";

/// Synthetic Bitwarden `.json` login with a passkey (test key, generated with openssl).
const BITWARDEN_JSON: &str = r#"{"encrypted": false, "items": [
  {"type": 1, "name": "Example", "login": {"username": "me", "uris": [{"uri": "https://example.com"}],
   "fido2Credentials": [{
     "credentialId": "00112233-4455-6677-8899-aabbccddeeff",
     "keyType": "public-key", "keyAlgorithm": "ECDSA", "keyCurve": "P-256",
     "keyValue": "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgzSN9gY-P1aSAnVdBl5gm1X5G3NTQWOXcJS-x8mL-EtyhRANCAAT140js3buZu0cFAXzF_WfLG_jA5-iliq6ytoTpgRU5yuUME46d3i4edGbfi2ZX_djWPAd1_z8_CyynI-VjYF6j",
     "rpId": "example.com", "userHandle": "dXNlcg", "userName": "me@example.com"}]}}
]}"#;

const PUBLIC: &str = "-----BEGIN PUBLIC KEY-----
MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE9eNI7N27mbtHBQF8xf1nyxv4wOfo
pYqusraE6YEVOcrlDBOOnd4uHnRm34tmV/3Y1jwHdf8/PwsspyPlY2Beow==
-----END PUBLIC KEY-----
";

#[test]
fn imported_passkey_is_saved_shown_and_kept_by_edits() {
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
    let path = path.to_str().unwrap().to_string();
    let open = || Vault::open(path.clone(), Some(PASSWORD.into()), None).unwrap();

    let v = open();
    let table = read_import(BITWARDEN_JSON.into()).unwrap();
    let r = v
        .import_csv(v.root().id, "Bitwarden".into(), table)
        .unwrap();
    v.save().unwrap();

    let v = open();
    let group = v
        .root()
        .children
        .into_iter()
        .find(|g| g.id == r.group_id)
        .unwrap();
    let id = group.entries[0].id.clone();
    let entry = v.entry(id.clone()).unwrap();
    let passkey = entry.passkey.clone().expect("passkey survives the save");
    assert_eq!(passkey.relying_party, "example.com");
    assert_eq!(passkey.username, "me@example.com");
    assert_eq!(passkey.credential_id, "ABEiM0RVZneImaq7zN3u_w");
    assert_eq!(passkey.public_key.as_deref(), Some(PUBLIC));
    assert!(passkey
        .private_key
        .starts_with("-----BEGIN PRIVATE KEY-----"));
    assert!(
        entry
            .custom_fields
            .iter()
            .all(|f| !f.key.starts_with("KPEX_")),
        "{:?}",
        entry.custom_fields
    );

    // the editor sends the visible custom fields only: unchanged means no new history version
    let draft = |custom_fields: Vec<CustomField>| EntryDraft {
        id: Some(id.clone()),
        title: entry.title.clone(),
        username: entry.username.clone(),
        password: entry.password.clone(),
        url: entry.url.clone(),
        notes: entry.notes.clone(),
        custom_fields: Some(custom_fields),
        tags: None,
    };
    v.save_entry(entry.group_id.clone(), draft(entry.custom_fields.clone()))
        .unwrap();
    assert!(v.entry_history(id.clone()).unwrap().is_empty());

    // replacing the custom fields keeps the passkey
    let extra = CustomField {
        key: "Note".into(),
        value: "x".into(),
        protected: false,
    };
    v.save_entry(entry.group_id.clone(), draft(vec![extra]))
        .unwrap();
    assert_eq!(v.entry(id).unwrap().passkey, Some(passkey));
}
