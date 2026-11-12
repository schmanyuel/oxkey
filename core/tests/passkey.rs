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
        extra_urls: None,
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

#[test]
fn passkey_sign_in_checks_the_site_and_signs() {
    use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
    use p256::pkcs8::DecodePublicKey;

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
    let v = Vault::open(path.to_str().unwrap().into(), Some(PASSWORD.into()), None).unwrap();
    let table = read_import(BITWARDEN_JSON.into()).unwrap();
    let r = v
        .import_csv(v.root().id, "Bitwarden".into(), table)
        .unwrap();
    let group = v
        .root()
        .children
        .into_iter()
        .find(|g| g.id == r.group_id)
        .unwrap();
    let id = group.entries[0].id.clone();

    let origin = "https://login.example.com".to_string();
    let found = v
        .passkeys_for_rp(origin.clone(), "example.com".into(), vec![])
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].entry_id, id);
    assert_eq!(found[0].credential_id, "ABEiM0RVZneImaq7zN3u_w");
    let allow = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        v.passkeys_for_rp(
            origin.clone(),
            "example.com".into(),
            allow(&["ABEiM0RVZneImaq7zN3u_w"])
        )
        .unwrap()
        .len(),
        1
    );
    assert!(v
        .passkeys_for_rp(origin.clone(), "example.com".into(), allow(&["other"]))
        .unwrap()
        .is_empty());
    // fits the page, but no entry has a passkey for it
    assert!(v
        .passkeys_for_rp(origin.clone(), "login.example.com".into(), vec![])
        .unwrap()
        .is_empty());

    // the relying party must fit the page: sibling and unrelated domains, http, IPs
    for (o, rp) in [
        ("https://evil.com", "example.com"),
        ("https://example.com", "login.example.com"),
        ("https://notexample.com", "example.com"),
        ("http://example.com", "example.com"),
        ("https://example.com", "com"),
        ("https://127.0.0.1", "127.0.0.1"),
        ("example.com", "example.com"),
    ] {
        assert!(
            v.passkeys_for_rp(o.into(), rp.into(), vec![]).is_err(),
            "{o} {rp}"
        );
    }

    let hash = vec![9u8; 32];
    let a = v
        .passkey_assert(
            id.clone(),
            origin.clone(),
            "example.com".into(),
            hash.clone(),
            true,
        )
        .unwrap();
    assert_eq!(a.credential_id, "ABEiM0RVZneImaq7zN3u_w");
    assert_eq!(a.user_handle, "dXNlcg");
    let key = VerifyingKey::from_public_key_pem(PUBLIC).unwrap();
    let signed = [a.authenticator_data.as_slice(), &hash].concat();
    key.verify(&signed, &Signature::from_der(&a.signature).unwrap())
        .unwrap();

    // wrong relying party for this entry, wrong site, unknown entry
    assert!(v
        .passkey_assert(
            id.clone(),
            "https://other.com".into(),
            "other.com".into(),
            hash.clone(),
            true
        )
        .is_err());
    assert!(v
        .passkey_assert(
            id,
            "https://evil.com".into(),
            "example.com".into(),
            hash.clone(),
            true
        )
        .is_err());
    assert!(v
        .passkey_assert("0".into(), origin, "example.com".into(), hash, true)
        .is_err());
}

#[test]
fn created_passkey_is_saved_and_signs_in() {
    use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
    use p256::pkcs8::DecodePublicKey;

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
    let v = Vault::open(path.clone(), Some(PASSWORD.into()), None).unwrap();

    let origin = "https://login.example.org/register".to_string();
    assert!(v
        .passkey_create(
            "https://evil.com".into(),
            "example.org".into(),
            "".into(),
            "me".into(),
            "dXNlcg".into(),
            true
        )
        .is_err());
    let made = v
        .passkey_create(
            origin.clone(),
            "example.org".into(),
            "Example Org".into(),
            "me@example.org".into(),
            "dXNlcg".into(),
            true,
        )
        .unwrap();
    // authenticator data: rpIdHash, flags UP|UV|AT, count, AAGUID, id length, id, COSE key
    let data = &made.authenticator_data;
    assert_eq!(data.len(), 148);
    assert_eq!(data[32], 0x45);
    assert_eq!(&data[53..55], &[0, 16]);
    assert!(made.attestation_object.ends_with(data));
    assert_eq!(&made.attestation_object[..4], &[0xa3, 0x63, b'f', b'm']);
    assert_eq!(made.credential_id.len(), 22);

    let flags = |v: &Vault| v.root().entries.iter().filter(|e| e.has_passkey).count();
    assert_eq!(flags(&v), 1);

    // saved as an entry, found again after a save and reopen, and it signs in
    v.save().unwrap();
    let v = Vault::open(path, Some(PASSWORD.into()), None).unwrap();
    let entry = v.entry(made.entry_id.clone()).unwrap();
    assert_eq!(entry.title, "Example Org");
    assert_eq!(entry.url, "https://example.org");
    let p = entry.passkey.expect("passkey saved");
    assert_eq!(p.credential_id, made.credential_id);
    assert_eq!(p.user_handle, "dXNlcg");
    assert_eq!(p.username, "me@example.org");
    let found = v
        .passkeys_for_rp(origin.clone(), "example.org".into(), vec![])
        .unwrap();
    assert_eq!(found.len(), 1);
    let hash = vec![3u8; 32];
    let a = v
        .passkey_assert(made.entry_id, origin, "example.org".into(), hash.clone(), true)
        .unwrap();
    let key = VerifyingKey::from_public_key_der(&made.public_key).unwrap();
    let signed = [a.authenticator_data.as_slice(), &hash].concat();
    key.verify(&signed, &Signature::from_der(&a.signature).unwrap())
        .unwrap();
}
