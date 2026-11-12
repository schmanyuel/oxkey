use std::{fs, sync::Arc};

use oxkey_core::{ssh_agent_failure, SshAgentReply, Vault};

const PASSWORD: &str = "weakbox-test";
const BANK: &str = "00000000-0000-0000-0000-000000000012"; // Banking / Bank Login
const KEY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ssh/ed25519");

fn open_with_key(confirm: bool) -> (tempfile::TempDir, String, Arc<Vault>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.kdbx");
    fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/kdbx4-password.kdbx"),
        &path,
    )
    .unwrap();
    let path = path.to_str().unwrap().to_string();
    let vault = Vault::open(path.clone(), Some(PASSWORD.into()), None).unwrap();
    let settings = format!(
        "<?xml version=\"1.0\"?><EntrySettings><AllowUseOfSshKey>true</AllowUseOfSshKey>\
         <UseConfirmConstraint>{confirm}</UseConfirmConstraint><Location>\
         <SelectedType>attachment</SelectedType><AttachmentName>id_ed25519</AttachmentName>\
         </Location></EntrySettings>"
    );
    vault.add_attachment(BANK.into(), "id_ed25519".into(), fs::read(KEY).unwrap()).unwrap();
    vault
        .add_attachment(BANK.into(), "KeeAgent.settings".into(), settings.into_bytes())
        .unwrap();
    (dir, path, vault)
}

fn response(r: SshAgentReply) -> Vec<u8> {
    match r {
        SshAgentReply::Response { message } => message,
        other => panic!("expected a response, got {other:?}"),
    }
}

fn identity_count(vault: &Vault) -> u32 {
    let m = response(vault.ssh_agent_handle(vec![11], false));
    assert_eq!(m[0], 12);
    u32::from_be_bytes(m[1..5].try_into().unwrap())
}

#[test]
fn offers_the_key_of_an_entry_until_it_is_deleted() {
    let (_dir, _path, vault) = open_with_key(false);
    assert_eq!(identity_count(&vault), 1);
    vault.delete_entry(BANK.into()).unwrap(); // recycle bin
    assert_eq!(identity_count(&vault), 0);
}

#[test]
fn key_survives_save_and_reopen() {
    let (_dir, path, vault) = open_with_key(false);
    vault.save().unwrap();
    let reopened = Vault::open(path, Some(PASSWORD.into()), None).unwrap();
    assert_eq!(identity_count(&reopened), 1);
}

#[test]
fn confirm_constraint_comes_through_the_vault() {
    let (_dir, _path, vault) = open_with_key(true);
    let list = response(vault.ssh_agent_handle(vec![11], false));
    // 13, string blob, string data, flags: reuse the blob from the identities answer
    let blob_len = u32::from_be_bytes(list[5..9].try_into().unwrap()) as usize;
    let blob = &list[9..9 + blob_len];
    let mut sign = vec![13];
    sign.extend((blob.len() as u32).to_be_bytes());
    sign.extend(blob);
    sign.extend(1u32.to_be_bytes());
    sign.push(b'x');
    sign.extend(0u32.to_be_bytes());
    assert!(matches!(
        vault.ssh_agent_handle(sign.clone(), false),
        SshAgentReply::Confirm { .. }
    ));
    assert_eq!(response(vault.ssh_agent_handle(sign, true))[0], 14);
    assert_eq!(ssh_agent_failure(), vec![5]);
}

// --- adding keys from the app ---

use oxkey_core::{EntryDraft, VaultError};

fn fixture_key(name: &str) -> Vec<u8> {
    fs::read(format!("{}/tests/fixtures/ssh/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn plain_vault() -> (tempfile::TempDir, String, Arc<Vault>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.kdbx");
    fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/kdbx4-password.kdbx"),
        &path,
    )
    .unwrap();
    let path = path.to_str().unwrap().to_string();
    let vault = Vault::open(path.clone(), Some(PASSWORD.into()), None).unwrap();
    (dir, path, vault)
}

fn attachment_names(vault: &Vault) -> Vec<String> {
    let mut names: Vec<_> =
        vault.entry(BANK.into()).unwrap().attachments.into_iter().map(|a| a.name).collect();
    names.sort();
    names
}

fn invalid(r: Result<oxkey_core::SshKeyInfo, VaultError>) -> String {
    match r {
        Err(VaultError::InvalidOperation { message }) => message,
        other => panic!("expected InvalidOperation, got {other:?}"),
    }
}

#[test]
fn adding_a_key_lists_it_and_the_agent_offers_it() {
    let (_dir, path, vault) = plain_vault();
    let info = vault.add_ssh_key(BANK.into(), fixture_key("ed25519"), false).unwrap();
    assert_eq!(info.entry_id, BANK);
    assert_eq!(info.algorithm, "ssh-ed25519");
    assert!(info.fingerprint.starts_with("SHA256:"));
    assert!(info.public_key.starts_with("ssh-ed25519 "));
    assert!(info.allow_use && !info.confirm && !info.encrypted);
    assert_eq!(vault.ssh_keys(), vec![info]);
    assert_eq!(identity_count(&vault), 1);
    assert!(attachment_names(&vault).contains(&"KeeAgent.settings".to_string()));
    vault.save().unwrap();
    let reopened = Vault::open(path, Some(PASSWORD.into()), None).unwrap();
    assert_eq!(reopened.ssh_keys().len(), 1);
}

#[test]
fn adding_another_key_replaces_the_first() {
    let (_dir, _path, vault) = plain_vault();
    vault.add_ssh_key(BANK.into(), fixture_key("ed25519"), false).unwrap();
    let info = vault.add_ssh_key(BANK.into(), fixture_key("rsa"), true).unwrap();
    assert_eq!(info.algorithm, "ssh-rsa");
    assert!(info.confirm);
    assert_eq!(vault.ssh_keys().len(), 1);
    let names = attachment_names(&vault);
    assert!(names.contains(&"id_rsa".to_string()) && !names.contains(&"id_ed25519".to_string()), "{names:?}");
}

#[test]
fn unusable_files_are_refused_with_a_reason() {
    let (_dir, _path, vault) = plain_vault();
    for data in [fixture_key("ed25519.pub"), b"hello".to_vec(), Vec::new()] {
        assert!(invalid(vault.add_ssh_key(BANK.into(), data, false)).contains("not an OpenSSH private key"));
    }
    assert!(vault.ssh_keys().is_empty());
    assert!(matches!(
        vault.add_ssh_key("nope".into(), fixture_key("ed25519"), false),
        Err(VaultError::NotFound { .. })
    ));
}

#[test]
fn a_passphrase_key_needs_the_entry_password() {
    let (_dir, _path, vault) = plain_vault();
    let key = fixture_key("ed25519_enc");
    let draft = |password: &str| {
        let e = vault.entry(BANK.into()).unwrap();
        EntryDraft {
            id: Some(BANK.into()),
            title: e.title,
            username: e.username,
            password: password.into(),
            url: e.url,
            notes: e.notes,
            custom_fields: None,
            tags: None,
            extra_urls: None,
        }
    };
    vault.save_entry(vault.root().id, draft("")).unwrap();
    assert!(invalid(vault.add_ssh_key(BANK.into(), key.clone(), false)).contains("has a passphrase"));
    vault.save_entry(vault.root().id, draft("wrong")).unwrap();
    assert!(invalid(vault.add_ssh_key(BANK.into(), key.clone(), false)).contains("not this key's passphrase"));
    vault.save_entry(vault.root().id, draft("hunter2")).unwrap();
    assert!(vault.add_ssh_key(BANK.into(), key, false).unwrap().encrypted);
}

#[test]
fn options_and_removal() {
    let (_dir, _path, vault) = plain_vault();
    vault.add_ssh_key(BANK.into(), fixture_key("ed25519"), false).unwrap();
    vault.set_ssh_key_options(BANK.into(), false, true).unwrap();
    let k = &vault.ssh_keys()[0];
    assert!(!k.allow_use && k.confirm);
    assert_eq!(identity_count(&vault), 0, "a key that is not allowed is not offered");
    vault.set_ssh_key_options(BANK.into(), true, false).unwrap();
    assert_eq!(identity_count(&vault), 1);
    vault.remove_ssh_key(BANK.into()).unwrap();
    assert!(vault.ssh_keys().is_empty());
    assert!(!attachment_names(&vault).iter().any(|n| n.starts_with("id_") || n.starts_with("KeeAgent")));
    assert!(matches!(vault.remove_ssh_key(BANK.into()), Err(VaultError::NotFound { .. })));
}
