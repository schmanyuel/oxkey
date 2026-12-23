use std::sync::Arc;

use oxkey_core::{
    CredentialIdentity, CustomField, EntryDraft, EntrySummary, LoginCheck, LoginDraft, LoginSaved, Vault,
    VaultError,
};

fn open() -> Arc<Vault> {
    let path = format!(
        "{}/tests/fixtures/kdbx4-password.kdbx",
        env!("CARGO_MANIFEST_DIR")
    );
    Vault::open(path, Some("weakbox-test".into()), None).unwrap()
}

fn add(v: &Vault, title: &str, username: &str, url: &str) -> String {
    add_pw(v, title, username, "pw", url)
}

fn add_pw(v: &Vault, title: &str, username: &str, password: &str, url: &str) -> String {
    let root = v.root().id;
    v.save_entry(
        root,
        EntryDraft {
            id: None,
            title: title.into(),
            username: username.into(),
            password: password.into(),
            url: url.into(),
            notes: String::new(),
            custom_fields: None,
            tags: None,
            extra_urls: None,
        },
    )
    .unwrap()
}

fn titles(v: &Vault, url: &str) -> Vec<String> {
    v.entries_for_url(url.into())
        .into_iter()
        .map(|e| e.title)
        .collect()
}

#[test]
fn entries_for_android_app_matches_the_exact_package_only() {
    let v = open();
    add(&v, "App", "me", "androidapp://com.example.app");
    add(&v, "Padded", "me", "  androidapp://com.example.app  ");
    add(&v, "Other app", "me", "androidapp://com.example.app.pro");
    add(&v, "Web", "me", "https://example.com");
    let app = |p: &str| -> Vec<String> {
        v.entries_for_android_app(p.into()).into_iter().map(|e| e.title).collect()
    };
    assert_eq!(app("com.example.app"), ["App", "Padded"]);
    assert!(app("com.example").is_empty());
    assert!(app("COM.EXAMPLE.APP").is_empty());
    assert!(app("").is_empty());
}

#[test]
fn entries_for_url_matches_host_and_parent_domains() {
    let v = open();
    add(&v, "Example", "me", "https://www.example.com/login");
    add(&v, "Login only", "me", "login.example.com");
    add(&v, "Other", "me", "https://badexample.com");
    add(&v, "Command", "me", "cmd://example.com");

    assert_eq!(titles(&v, "https://example.com/"), ["Example"]);
    assert_eq!(
        titles(&v, "https://login.example.com/x"),
        ["Login only", "Example"]
    );
    assert_eq!(titles(&v, "example.com"), ["Example"]);
    assert!(titles(&v, "ftp://example.com").is_empty());
    assert!(titles(&v, "").is_empty());
}

#[test]
fn deleted_entries_are_not_offered() {
    let v = open();
    let id = add(&v, "Gone", "me", "https://gone.example");
    v.delete_entry(id).unwrap();
    assert!(titles(&v, "https://gone.example").is_empty());
    assert!(v
        .credential_identities()
        .iter()
        .all(|i| i.host != "gone.example"));
}

#[test]
fn credential_identities_list_web_entries_without_passwords() {
    let v = open();
    let id = add(
        &v,
        "Example",
        "me@example.com",
        "https://www.Example.com/login",
    );
    add(&v, "No URL", "me", "");

    let identities = v.credential_identities();
    assert!(identities.contains(&CredentialIdentity {
        entry_id: id,
        host: "example.com".into(),
        username: "me@example.com".into(),
    }));
    assert!(identities.iter().all(|i| !i.host.is_empty()));
}

#[test]
fn entries_for_url_tell_ports_apart() {
    let v = open();
    add(&v, "Jellyfin", "me", "https://host.ts.net:5005");
    add(&v, "Grafana", "me", "https://host.ts.net:4005/login");
    add(&v, "Plain", "me", "host.ts.net");
    assert_eq!(titles(&v, "https://host.ts.net:5005/web"), ["Jellyfin"]);
    assert_eq!(titles(&v, "https://host.ts.net:4005/"), ["Grafana"]);
    assert_eq!(titles(&v, "https://host.ts.net/"), ["Plain"]);
    assert_eq!(titles(&v, "https://host.ts.net:443/"), ["Plain"]);
}

#[test]
fn credential_identities_carry_non_default_ports() {
    let v = open();
    let id = add(&v, "Jellyfin", "me", "https://host.ts.net:5005");
    assert!(v.credential_identities().contains(&CredentialIdentity {
        entry_id: id, host: "host.ts.net:5005".into(), username: "me".into(),
    }));
}

fn check(v: &Vault, url: &str, user: &str, pw: &str, generated: Option<&str>) -> LoginCheck {
    v.check_login(
        url.into(),
        user.into(),
        pw.into(),
        generated.map(String::from),
    )
    .unwrap()
}

fn ids(list: &[EntrySummary]) -> Vec<&str> {
    list.iter().map(|e| e.id.as_str()).collect()
}

fn changed_ids(c: LoginCheck) -> Vec<String> {
    match c {
        LoginCheck::Changed { candidates } => {
            ids(&candidates).into_iter().map(String::from).collect()
        }
        other => panic!("expected Changed, got {other:?}"),
    }
}

fn login(url: &str, user: &str, pw: &str, entry_id: Option<&str>) -> LoginDraft {
    LoginDraft {
        url: url.into(),
        title: None,
        username: user.into(),
        password: pw.into(),
        group_id: None,
        entry_id: entry_id.map(String::from),
    }
}

#[test]
fn check_login_new_unchanged_changed() {
    let v = open();
    let id = add_pw(&v, "Example", "me", "old", "https://example.com");
    let url = "https://example.com/login";
    assert_eq!(
        check(&v, url, "me", "old", None),
        LoginCheck::Unchanged {
            entry_id: id.clone()
        }
    );
    assert_eq!(changed_ids(check(&v, url, "me", "new", None)), [id]);
    assert_eq!(check(&v, url, "you", "x", None), LoginCheck::New);
}

#[test]
fn check_login_ignores_username_case_and_spaces() {
    let v = open();
    let id = add_pw(&v, "Example", "me@example.com", "pw", "https://example.com");
    assert_eq!(
        check(&v, "https://example.com", " Me@Example.com ", "pw", None),
        LoginCheck::Unchanged { entry_id: id }
    );
}

#[test]
fn check_login_respects_ports() {
    let v = open();
    add_pw(&v, "Jellyfin", "me", "pw", "https://h.ts.net:5005");
    assert_eq!(
        check(&v, "https://h.ts.net:4005", "me", "other", None),
        LoginCheck::New
    );
}

#[test]
fn check_login_ranks_exact_host_first() {
    let v = open();
    let parent = add_pw(&v, "Parent", "me", "pw", "https://example.com");
    let exact = add_pw(&v, "Login", "me", "pw", "https://login.example.com");
    assert_eq!(
        changed_ids(check(&v, "https://login.example.com", "me", "other", None)),
        [exact, parent]
    );
}

#[test]
fn check_login_empty_username_offers_all_site_entries() {
    let v = open();
    let a = add_pw(&v, "A", "me", "pw", "https://example.com");
    let b = add_pw(&v, "B", "you", "pw", "https://example.com/x");
    assert_eq!(
        changed_ids(check(&v, "https://example.com", "", "new", None)),
        [a, b]
    );
}

#[test]
fn check_login_generated_entry() {
    let v = open();
    let url = "https://example.com/signup";
    let g = add_pw(&v, "Generated", "", "gen", "https://example.com");
    assert_eq!(
        check(&v, url, "me", "gen", Some(&g)),
        LoginCheck::Generated {
            entry_id: g.clone()
        }
    );

    let existing = add_pw(&v, "Example", "me", "old", "https://example.com");
    match check(&v, url, "me", "gen", Some(&g)) {
        LoginCheck::ReplacesExisting {
            generated_id,
            candidates,
        } => {
            assert_eq!(generated_id, g);
            assert_eq!(ids(&candidates), [existing.as_str()]);
        }
        other => panic!("expected ReplacesExisting, got {other:?}"),
    }
    assert_eq!(
        changed_ids(check(&v, url, "me", "typed", Some(&g))),
        [existing.clone()]
    );

    // a generated id that no longer exists, or is in the recycle bin, is ignored
    let gone = "00000000-0000-0000-0000-000000000001";
    assert_eq!(
        changed_ids(check(&v, url, "me", "gen", Some(gone))),
        [existing.clone()]
    );
    v.delete_entry(g.clone()).unwrap();
    assert_eq!(
        changed_ids(check(&v, url, "me", "gen", Some(&g))),
        [existing]
    );
}

#[test]
fn check_login_rejects_non_web_urls() {
    let v = open();
    let result = v.check_login("cmd://x".into(), "me".into(), "pw".into(), None);
    assert!(
        matches!(result, Err(VaultError::InvalidOperation { .. })),
        "{result:?}"
    );
}

#[test]
fn save_login_creates_with_label_title_and_origin_url() {
    let v = open();
    let LoginSaved::Created { entry_id } = v
        .save_login(login("https://h.ts.net:5005/login?a=1", " me ", "pw", None))
        .unwrap()
    else {
        panic!("expected Created");
    };
    let e = v.entry(entry_id).unwrap();
    assert_eq!(e.title, "h.ts.net:5005");
    assert_eq!(e.url, "https://h.ts.net:5005");
    assert_eq!(e.username, "me");
    assert_eq!(e.password, "pw");
    assert_eq!(e.group_id, v.root().id);

    let mut titled = login("https://example.com", "me", "pw", None);
    titled.title = Some("My Example".into());
    let LoginSaved::Created { entry_id } = v.save_login(titled).unwrap() else {
        panic!("expected Created");
    };
    assert_eq!(v.entry(entry_id).unwrap().title, "My Example");

    let mut blank = login("https://example.com", "me", "pw", None);
    blank.title = Some("  ".into());
    let LoginSaved::Created { entry_id } = v.save_login(blank).unwrap() else {
        panic!("expected Created");
    };
    assert_eq!(v.entry(entry_id).unwrap().title, "example.com");
}

#[test]
fn save_login_updates_password_and_keeps_history() {
    let v = open();
    let id = add_pw(&v, "Example", "me", "old", "https://example.com");
    let draft = login("https://example.com/login", "me", "new", Some(&id));
    assert_eq!(
        v.save_login(draft.clone()).unwrap(),
        LoginSaved::Updated {
            entry_id: id.clone()
        }
    );
    assert_eq!(v.entry(id.clone()).unwrap().password, "new");
    let history = v.entry_history(id.clone()).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].entry.password, "old");

    v.mark_saved(v.export_bytes().unwrap().generation);
    assert_eq!(
        v.save_login(draft).unwrap(),
        LoginSaved::Unchanged {
            entry_id: id.clone()
        }
    );
    assert_eq!(v.entry_history(id.clone()).unwrap().len(), 1);
    assert!(!v.is_dirty());

    // a username differing only in case or spaces is not a change
    let same = login("https://example.com", " ME ", "new", Some(&id));
    assert_eq!(
        v.save_login(same).unwrap(),
        LoginSaved::Unchanged {
            entry_id: id.clone()
        }
    );
    // an empty username keeps the entry's
    let blank = login("https://example.com", "", "newer", Some(&id));
    assert_eq!(
        v.save_login(blank).unwrap(),
        LoginSaved::Updated {
            entry_id: id.clone()
        }
    );
    assert_eq!(v.entry(id).unwrap().username, "me");
}

#[test]
fn save_login_sets_username_of_generated_entry() {
    let v = open();
    let g = add_pw(&v, "Generated", "", "gen", "https://example.com");
    let saved = v
        .save_login(login("https://example.com", " me ", "gen", Some(&g)))
        .unwrap();
    assert_eq!(
        saved,
        LoginSaved::Updated {
            entry_id: g.clone()
        }
    );
    let e = v.entry(g).unwrap();
    assert_eq!(e.username, "me");
    assert_eq!(e.password, "gen");
}

#[test]
fn save_login_refuses_other_site_and_recycled_entries() {
    let v = open();
    let id = add_pw(&v, "Example", "me", "old", "https://example.com");
    let no_url = add_pw(&v, "No URL", "me", "old", "");
    let other = v.save_login(login("https://other.com", "me", "new", Some(&id)));
    assert!(
        matches!(other, Err(VaultError::InvalidOperation { .. })),
        "{other:?}"
    );
    let other = v.save_login(login("https://other.com", "me", "new", Some(&no_url)));
    assert!(
        matches!(other, Err(VaultError::InvalidOperation { .. })),
        "{other:?}"
    );

    v.delete_entry(id.clone()).unwrap();
    let recycled = v.save_login(login("https://example.com", "me", "new", Some(&id)));
    assert!(
        matches!(recycled, Err(VaultError::NotFound { .. })),
        "{recycled:?}"
    );
}

#[test]
fn save_login_keeps_the_entry_where_it_is_and_its_other_fields() {
    let v = open();
    let id = add_pw(&v, "Example", "me", "old", "https://example.com/login");
    assert!(matches!(
        check(&v, "https://example.com", "me", "new", None),
        LoginCheck::Changed { .. }
    ));
    // edited elsewhere between check_login and save_login
    let group = v.create_group(v.root().id, "Moved".into()).unwrap();
    let mut detail = v.entry(id.clone()).unwrap();
    detail.notes = "edited".into();
    v.save_entry(
        group.clone(),
        EntryDraft {
            id: Some(id.clone()),
            title: detail.title,
            username: detail.username,
            password: detail.password,
            url: detail.url,
            notes: detail.notes,
            custom_fields: None,
            tags: None,
            extra_urls: None,
        },
    )
    .unwrap();

    let saved = v
        .save_login(login("https://example.com", "me", "new", Some(&id)))
        .unwrap();
    assert_eq!(
        saved,
        LoginSaved::Updated {
            entry_id: id.clone()
        }
    );
    let e = v.entry(id).unwrap();
    assert_eq!(e.group_id, group);
    assert_eq!(e.notes, "edited");
    assert_eq!(e.url, "https://example.com/login");
    assert_eq!(e.password, "new");
}

#[test]
fn android_app_logins_check_and_save() {
    let v = open();
    let url = "androidapp://com.example.shop";
    let check = |user: &str, pw: &str| v.check_login(url.into(), user.into(), pw.into(), None).unwrap();

    assert!(matches!(check("me", "pw"), LoginCheck::New));
    let LoginSaved::Created { entry_id } = v.save_login(login(url, " me ", "pw", None)).unwrap() else {
        panic!("expected Created");
    };
    let e = v.entry(entry_id.clone()).unwrap();
    assert_eq!((e.title.as_str(), e.url.as_str(), e.username.as_str()), ("com.example.shop", url, "me"));
    assert_eq!(v.entries_for_android_app("com.example.shop".into()).len(), 1);

    assert!(matches!(check("me", "pw"), LoginCheck::Unchanged { .. }));
    let LoginCheck::Changed { candidates } = check("me", "new") else {
        panic!("expected Changed");
    };
    assert_eq!(candidates.len(), 1);
    let LoginSaved::Updated { .. } = v.save_login(login(url, "me", "new", Some(&entry_id))).unwrap() else {
        panic!("expected Updated");
    };
    assert_eq!(v.entry(entry_id.clone()).unwrap().password, "new");

    // another package is another identity: nothing found, and the entry cannot be updated through it
    let other = "androidapp://com.example.shop.pro";
    assert!(matches!(v.check_login(other.into(), "me".into(), "new".into(), None).unwrap(), LoginCheck::New));
    assert!(v.save_login(login(other, "me", "x", Some(&entry_id))).is_err());
    // a malformed package is not an identity
    assert!(v.check_login("androidapp://bad package".into(), "me".into(), "pw".into(), None).is_err());
}

// Several URLs per entry: the additional URLs of Keepass2Android and KeePassXC (`KP2A_URL`,
// `KP2A_URL_<n>`), kept as plain custom fields.

fn add_urls(v: &Vault, title: &str, url: &str, extra: &[(&str, &str)]) -> String {
    let fields = extra
        .iter()
        .map(|(k, val)| CustomField {
            key: (*k).into(),
            value: (*val).into(),
            protected: false,
        })
        .collect();
    v.save_entry(
        v.root().id,
        EntryDraft {
            id: None,
            title: title.into(),
            username: "me".into(),
            password: "pw".into(),
            url: url.into(),
            notes: String::new(),
            custom_fields: Some(fields),
            tags: None,
            extra_urls: None,
        },
    )
    .unwrap()
}

fn app_titles(v: &Vault, package: &str) -> Vec<String> {
    v.entries_for_android_app(package.into()).into_iter().map(|e| e.title).collect()
}

#[test]
fn an_extra_url_matches_its_site_and_its_app() {
    let v = open();
    add_urls(
        &v,
        "Shop",
        "https://shop.example",
        &[("KP2A_URL", "androidapp://com.shop.app"), ("KP2A_URL_1", "https://shop.example.net/login")],
    );
    assert_eq!(titles(&v, "https://shop.example"), ["Shop"]);
    assert_eq!(titles(&v, "https://shop.example.net"), ["Shop"]);
    assert_eq!(titles(&v, "https://www.shop.example.net"), ["Shop"]); // parent domain, as for the main URL
    assert!(titles(&v, "https://shop.example.org").is_empty());
    assert_eq!(app_titles(&v, "com.shop.app"), ["Shop"]);
    assert!(app_titles(&v, "com.shop").is_empty());
    assert!(app_titles(&v, "com.shop.app.pro").is_empty());
}

#[test]
fn an_entry_with_two_urls_on_one_site_appears_once_and_ranks_by_its_best_url() {
    let v = open();
    add_urls(&v, "A", "https://example.com", &[("KP2A_URL_1", "https://login.example.com")]);
    add_urls(&v, "B", "https://login.example.com", &[]);
    add(&v, "C", "me", "https://example.com");
    // A has an exact-host URL through its extra field, so it is not behind C; tree order inside the group
    assert_eq!(titles(&v, "https://login.example.com"), ["A", "B", "C"]);
}

#[test]
fn only_the_ordered_digit_fields_count_as_extra_urls() {
    let v = open();
    add_urls(
        &v,
        "Odd",
        "",
        &[
            ("kp2a_url", "https://lower.example"),
            ("KP2A_URLX", "https://suffix.example"),
            ("KP2A_URL_", "https://empty.example"),
            ("KP2A_URL_a", "https://letter.example"),
            ("KP2A_URL_3", "https://gap.example"),
            ("KP2A_URL_10", "https://ten.example"),
        ],
    );
    for url in ["lower", "suffix", "empty", "letter"] {
        assert!(titles(&v, &format!("https://{url}.example")).is_empty(), "{url}");
    }
    assert_eq!(titles(&v, "https://gap.example"), ["Odd"]);
    assert_eq!(titles(&v, "https://ten.example"), ["Odd"]);
}

#[test]
fn extra_urls_do_not_get_around_save_only_or_the_recycle_bin() {
    let v = open();
    let id = add_urls(&v, "Shop", "", &[("KP2A_URL", "androidapp://com.shop.app"), ("KP2A_URL_1", "https://shop.example")]);
    v.set_save_only(true);
    assert!(titles(&v, "https://shop.example").is_empty());
    assert!(app_titles(&v, "com.shop.app").is_empty());
    assert!(v.credential_identities().is_empty());
    v.set_save_only(false);
    v.delete_entry(id).unwrap();
    assert!(titles(&v, "https://shop.example").is_empty());
    assert!(app_titles(&v, "com.shop.app").is_empty());
}

#[test]
fn save_and_check_login_fit_through_an_extra_url() {
    let v = open();
    let id = add_urls(&v, "Shop", "https://shop.example", &[("KP2A_URL", "androidapp://com.shop.app"), ("KP2A_URL_1", "https://shop.example.net")]);
    for (url, pw) in [("androidapp://com.shop.app", "app-pw"), ("https://shop.example.net", "net-pw")] {
        assert!(matches!(
            v.check_login(url.into(), "me".into(), pw.into(), None).unwrap(),
            LoginCheck::Changed { .. }
        ));
        let saved = v.save_login(login(url, "me", pw, Some(&id))).unwrap();
        assert!(matches!(saved, LoginSaved::Updated { .. }), "{saved:?}");
        assert_eq!(v.entry(id.clone()).unwrap().password, pw);
    }
    let other = v.save_login(login("androidapp://com.other.app", "me", "x", Some(&id)));
    assert!(matches!(other, Err(VaultError::InvalidOperation { .. })), "{other:?}");
}

#[test]
fn search_finds_an_entry_by_an_extra_url() {
    let v = open();
    add_urls(&v, "Shop", "https://shop.example", &[("KP2A_URL_1", "androidapp://com.shop.app")]);
    assert_eq!(v.search("com.shop.app".into()).len(), 1);
    assert_eq!(v.search("shop.example".into()).len(), 1);
    assert!(v.search("com.other".into()).is_empty());
}

#[test]
fn identities_are_one_per_distinct_site_of_an_entry() {
    let v = open();
    let id = add_urls(
        &v,
        "Shop",
        "https://shop.example",
        &[("KP2A_URL", "https://www.shop.example/login"), ("KP2A_URL_1", "https://other.example"), ("KP2A_URL_2", "androidapp://com.shop.app")],
    );
    let own: Vec<CredentialIdentity> =
        v.credential_identities().into_iter().filter(|i| i.entry_id == id).collect();
    let hosts: Vec<&str> = own.iter().map(|i| i.host.as_str()).collect();
    assert_eq!(hosts, ["shop.example", "other.example"]);
    let app_only = add_urls(&v, "App only", "androidapp://com.x.y", &[]);
    assert!(v.credential_identities().iter().all(|i| i.entry_id != app_only));
}

#[test]
fn additional_url_fields_survive_a_save_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.kdbx");
    let fixture = format!("{}/tests/fixtures/kdbx4-password.kdbx", env!("CARGO_MANIFEST_DIR"));
    std::fs::copy(fixture, &path).unwrap();
    let path = path.to_str().unwrap().to_string();
    let extras = [("KP2A_URL", "https://a.example"), ("KP2A_URL_1", "androidapp://com.a.app"), ("KP2A_URL_3", "https://c.example")];
    let v = Vault::open(path.clone(), Some("weakbox-test".into()), None).unwrap();
    let id = add_urls(&v, "Keep", "https://main.example", &extras);
    v.save().unwrap();
    let again = Vault::open(path, Some("weakbox-test".into()), None).unwrap();
    let mut keys: Vec<(String, String)> =
        again.entry(id).unwrap().custom_fields.into_iter().map(|f| (f.key, f.value)).collect();
    keys.sort();
    let want: Vec<(String, String)> = extras.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    assert_eq!(keys, want);
    assert_eq!(titles(&again, "https://c.example"), ["Keep"]);
}

// Editing the additional URLs as a list (`EntryDraft::extra_urls`).

/// Saves `id` again with its current fields, `custom` and `extra` as given.
fn edit_urls(v: &Vault, id: &str, custom: Option<Vec<CustomField>>, extra: Option<&[&str]>) {
    let d = v.entry(id.into()).unwrap();
    v.save_entry(
        d.group_id.clone(),
        EntryDraft {
            id: Some(id.into()),
            title: d.title,
            username: d.username,
            password: d.password,
            url: d.url,
            notes: d.notes,
            custom_fields: custom,
            tags: None,
            extra_urls: extra.map(|l| l.iter().map(|u| u.to_string()).collect()),
        },
    )
    .unwrap();
}

fn keys(v: &Vault, id: &str) -> Vec<(String, String)> {
    v.entry(id.into()).unwrap().custom_fields.into_iter().map(|f| (f.key, f.value)).collect()
}

fn pair(k: &str, v: &str) -> (String, String) {
    (k.into(), v.into())
}

#[test]
fn the_detail_lists_the_other_addresses_in_order_without_the_main_one() {
    let v = open();
    let id = add_urls(
        &v,
        "Shop",
        "https://shop.example",
        &[("KP2A_URL_10", "androidapp://com.ten"), ("KP2A_URL", "https://shop.example"), ("KP2A_URL_2", " https://two.example "), ("Note", "x")],
    );
    assert_eq!(v.entry(id).unwrap().extra_urls, ["https://two.example", "androidapp://com.ten"]);
}

#[test]
fn a_list_replaces_the_addresses_and_leaves_other_custom_fields_alone() {
    let v = open();
    let id = add_urls(&v, "Shop", "https://shop.example", &[("KP2A_URL", "https://old.example"), ("Pin", "1234")]);
    // an editor that shows the addresses as a list sends the custom fields without them
    let custom = vec![CustomField { key: "Pin".into(), value: "1234".into(), protected: false }];
    edit_urls(&v, &id, Some(custom), Some(&["androidapp://com.shop.app", " https://new.example ", "https://new.example", "", "https://shop.example"]));
    assert_eq!(v.entry(id.clone()).unwrap().extra_urls, ["androidapp://com.shop.app", "https://new.example"]);
    assert_eq!(
        keys(&v, &id),
        [pair("KP2A_URL_1", "androidapp://com.shop.app"), pair("KP2A_URL_2", "https://new.example"), pair("Pin", "1234")]
    );
    assert_eq!(app_titles(&v, "com.shop.app"), ["Shop"]);
    assert!(titles(&v, "https://old.example").is_empty());
}

#[test]
fn the_same_list_keeps_foreign_keys_and_writes_no_history() {
    let v = open();
    let id = add_urls(&v, "Shop", "https://shop.example", &[("KP2A_URL", "https://a.example"), ("KP2A_URL_3", "androidapp://com.a")]);
    let before = keys(&v, &id);
    let versions = v.entry_history(id.clone()).unwrap().len();
    edit_urls(&v, &id, None, Some(&["https://a.example", "androidapp://com.a"]));
    assert_eq!(keys(&v, &id), before);
    assert_eq!(v.entry_history(id).unwrap().len(), versions);
}

#[test]
fn an_empty_list_removes_every_address_field_and_none_keeps_them() {
    let v = open();
    let id = add_urls(&v, "Shop", "https://shop.example", &[("KP2A_URL", "https://a.example"), ("KP2A_URL_1", "https://b.example"), ("KP2A_URLX", "kept")]);
    edit_urls(&v, &id, None, None);
    assert_eq!(v.entry(id.clone()).unwrap().extra_urls.len(), 2);
    edit_urls(&v, &id, None, Some(&[]));
    assert!(v.entry(id.clone()).unwrap().extra_urls.is_empty());
    assert_eq!(keys(&v, &id), [pair("KP2A_URLX", "kept")]);
}

#[test]
fn with_a_list_the_address_fields_in_the_custom_fields_are_ignored() {
    let v = open();
    let id = add_urls(&v, "Shop", "https://shop.example", &[("KP2A_URL", "https://a.example")]);
    let custom = vec![CustomField { key: "KP2A_URL_7".into(), value: "https://ignored.example".into(), protected: false }];
    edit_urls(&v, &id, Some(custom), Some(&["https://a.example"]));
    assert_eq!(keys(&v, &id), [pair("KP2A_URL", "https://a.example")]);
}

#[test]
fn a_new_entry_can_be_created_with_a_list() {
    let v = open();
    let id = v
        .save_entry(
            v.root().id,
            EntryDraft {
                id: None,
                title: "Shop".into(),
                username: "me".into(),
                password: "pw".into(),
                url: "https://shop.example".into(),
                notes: String::new(),
                custom_fields: None,
                tags: None,
                extra_urls: Some(vec!["androidapp://com.shop.app".into()]),
            },
        )
        .unwrap();
    assert_eq!(app_titles(&v, "com.shop.app"), ["Shop"]);
    assert_eq!(v.entry(id).unwrap().extra_urls, ["androidapp://com.shop.app"]);
}

#[test]
fn a_login_known_from_another_site_can_add_the_page_to_that_entry() {
    let v = open();
    let id = add_pw(&v, "Shop", "me@mail.test", "s3cret", "https://shop.example");
    let page = "https://account.other.test/login?next=1";
    let check = |user: &str, pw: &str| v.check_login(page.into(), user.into(), pw.into(), None).unwrap();

    let LoginCheck::KnownElsewhere { candidates } = check(" Me@Mail.test ", "s3cret") else {
        panic!("expected KnownElsewhere");
    };
    assert_eq!(candidates.iter().map(|c| &c.id).collect::<Vec<_>>(), [&id]);
    assert_eq!(check("me@mail.test", "wrong"), LoginCheck::New);
    assert_eq!(check("", "s3cret"), LoginCheck::New);

    let add_url = |url: &str, pw: &str| v.add_login_url(id.clone(), url.into(), "me@mail.test".into(), pw.into());
    assert!(add_url(page, "wrong").is_err(), "only with the entry's own login");
    assert!(add_url("file:///etc/passwd", "s3cret").is_err());
    assert_eq!(v.entry(id.clone()).unwrap().extra_urls, Vec::<String>::new());

    assert_eq!(add_url(page, "s3cret").unwrap(), LoginSaved::Updated { entry_id: id.clone() });
    let e = v.entry(id.clone()).unwrap();
    assert_eq!(e.url, "https://shop.example");
    assert_eq!(e.extra_urls, ["https://account.other.test"]);
    assert_eq!(v.entry_history(id.clone()).unwrap().len(), 1);
    assert!(matches!(check("me@mail.test", "s3cret"), LoginCheck::Unchanged { .. }));
    assert_eq!(add_url(page, "s3cret").unwrap(), LoginSaved::Unchanged { entry_id: id.clone() });

    // a second address keeps the first one; an empty main URL is filled instead
    add_url("https://third.test", "s3cret").unwrap();
    assert_eq!(v.entry(id.clone()).unwrap().extra_urls, ["https://account.other.test", "https://third.test"]);
    let bare = add_pw(&v, "Bare", "bare", "pw9", "");
    v.add_login_url(bare.clone(), page.into(), "bare".into(), "pw9".into()).unwrap();
    assert_eq!(v.entry(bare.clone()).unwrap().url, "https://account.other.test");

    // recycled entries and save-only vaults are never offered
    v.delete_entry(id.clone()).unwrap();
    let elsewhere = "https://fourth.test";
    let again = || v.check_login(elsewhere.into(), "me@mail.test".into(), "s3cret".into(), None).unwrap();
    assert_eq!(again(), LoginCheck::New);
    assert!(add_url(elsewhere, "s3cret").is_err());
    v.set_save_only(true);
    assert_eq!(v.check_login(elsewhere.into(), "bare".into(), "pw9".into(), None).unwrap(), LoginCheck::New);
    assert!(v.add_login_url(bare, elsewhere.into(), "bare".into(), "pw9".into()).is_err());
}
