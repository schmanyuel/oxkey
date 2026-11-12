use std::sync::Arc;

use oxkey_core::{breach_count, EntryDraft, Vault};

fn open() -> Arc<Vault> {
    let path = format!(
        "{}/tests/fixtures/kdbx4-password.kdbx",
        env!("CARGO_MANIFEST_DIR")
    );
    Vault::open(path, Some("weakbox-test".into()), None).unwrap()
}

fn add(v: &Vault, title: &str, password: &str) -> String {
    let root = v.root().id;
    v.save_entry(
        root,
        EntryDraft {
            id: None,
            title: title.into(),
            username: "me".into(),
            password: password.into(),
            url: String::new(),
            notes: String::new(),
            custom_fields: None,
            tags: None,
            extra_urls: None,
        },
    )
    .unwrap()
}

/// The fixture's own entries have passwords too; the tests look at the ones they add.
fn weak_titles(v: &Vault) -> Vec<String> {
    v.audit().weak.into_iter().map(|e| e.title).collect()
}

#[test]
fn weak_lists_a_common_password_but_not_a_long_random_one() {
    let v = open();
    add(&v, "Common", "password123");
    add(&v, "Strong", "q7#Zk!vR2$mXp9&Lw4@tNb8^");
    let weak = weak_titles(&v);
    assert!(weak.contains(&"Common".to_string()));
    assert!(!weak.contains(&"Strong".to_string()));
}

#[test]
fn reused_groups_identical_passwords_only() {
    let v = open();
    add(&v, "A", "q7#Zk!vR2$mXp9&Lw4@tNb8^");
    add(&v, "B", "q7#Zk!vR2$mXp9&Lw4@tNb8^");
    add(&v, "C", "j3&Hd#Yc6!Qs0%Vf5*Ue1+Ga");
    let groups: Vec<Vec<String>> = v
        .audit()
        .reused
        .into_iter()
        .map(|g| g.entries.into_iter().map(|e| e.title).collect())
        .collect();
    assert!(groups
        .iter()
        .any(|g| g.contains(&"A".to_string()) && g.contains(&"B".to_string())));
    assert!(!groups.iter().any(|g| g.contains(&"C".to_string())));
}

#[test]
fn recycle_bin_and_empty_passwords_are_skipped() {
    let v = open();
    let a = add(&v, "Bin A", "password123");
    let b = add(&v, "Bin B", "password123");
    add(&v, "Empty 1", "");
    add(&v, "Empty 2", "");
    v.delete_entry(a).unwrap();
    v.delete_entry(b).unwrap();
    let report = v.audit();
    let all: Vec<String> = report
        .weak
        .iter()
        .map(|e| e.title.clone())
        .chain(report.reused.iter().flat_map(|g| g.entries.iter().map(|e| e.title.clone())))
        .collect();
    for skipped in ["Bin A", "Bin B", "Empty 1", "Empty 2"] {
        assert!(!all.contains(&skipped.to_string()), "{skipped} was reported");
    }
}

#[test]
fn breach_probe_sends_only_the_hash_prefix() {
    let v = open();
    let id = add(&v, "Known", "password");
    let probe = v
        .breach_probes()
        .into_iter()
        .find(|p| p.entry_id == id)
        .unwrap();
    // SHA-1("password") = 5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8
    assert_eq!(probe.prefix, "5BAA6");
    assert_eq!(probe.suffix, "1E4C9B93F3F0682250B6CF8331B7EE68FD8");
}

#[test]
fn breach_probes_skip_empty_passwords_and_the_recycle_bin() {
    let v = open();
    let empty = add(&v, "Empty", "");
    let binned = add(&v, "Binned", "hunter2");
    v.delete_entry(binned.clone()).unwrap();
    let ids: Vec<String> = v.breach_probes().into_iter().map(|p| p.entry_id).collect();
    assert!(!ids.contains(&empty));
    assert!(!ids.contains(&binned));
}

#[test]
fn breach_count_matches_the_suffix_and_ignores_padding() {
    let response = "0018A45C4D1DEF81644B54AB7F969B88D65:3\r\n\
                    1E4C9B93F3F0682250B6CF8331B7EE68FD8:9545824\r\n\
                    00D4F6E8FA6EECAD2A3AA415EEC418D38EC:0\r\n";
    assert_eq!(
        breach_count(response.into(), "1E4C9B93F3F0682250B6CF8331B7EE68FD8".into()),
        9_545_824
    );
    // padding lines carry a count of 0
    assert_eq!(
        breach_count(response.into(), "00D4F6E8FA6EECAD2A3AA415EEC418D38EC".into()),
        0
    );
    assert_eq!(breach_count(response.into(), "FFFFF".into()), 0);
}
