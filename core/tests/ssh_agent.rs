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
