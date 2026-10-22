//! Merges another version of the open database into it, for a save that finds the file changed
//! by another app.
//!
//! The work is keepass's `Database::merge`: it matches entries and groups by UUID, keeps the
//! version with the newer modification time and files the other one in the entry's history,
//! and applies the deletions each side recorded in `deleted_objects`. It does not handle
//! attachments (`keepass-0.17.0/src/db/merge.rs`, "TODO: attachments"): versions it copies from
//! the other database keep their `AttachmentId`s, which index that database's own pool, and a
//! newer version's fields are copied without its attachments. So the merge runs only when every
//! attachment ID of the other file holds the same bytes here, a newer version from the other
//! file is taken whole, and afterwards every merged version must equal, attachments included, a
//! version from one of the two sides. Anything else returns `None`, and nothing is merged.

use std::collections::{BTreeMap, HashMap};
use std::ops::Deref;

use chrono::NaiveDateTime;
use keepass::db::{AttachmentId, Entry, EntryId, EntryRef, GroupId, History, Times, Value};
use keepass::Database;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// `ours` (the open database) merged with `theirs` (the file's current content), or `None` when
/// that is not provably safe.
// ponytail: refuses whenever an attachment ID means different bytes on the two sides; a
// crate-side attachment remap would let every merge succeed, upgrade when keepass fixes its TODO.
pub(crate) fn merge(ours: &Database, theirs: &Database) -> Option<Database> {
    if ours.root().id() != theirs.root().id() {
        return None;
    }
    let mut merged = ours.clone();

    // The crate copies theirs' attachment IDs as they are, so each must mean the same bytes here.
    // The protected flag is only an in-memory hint (KeePassXC sets it on every binary it writes).
    let mut missing = Vec::new();
    for a in theirs.iter_all_attachments() {
        match merged.attachment(a.id()) {
            Some(m) if m.data.get() != a.data.get() => return None,
            Some(_) => {}
            None => missing.push((a.id(), a.data.clone())),
        }
    }
    missing.sort_by_key(|(id, _)| id.id());
    // A temporary entry holds the binaries ours lacks until the merged entries refer to them.
    let mut holder = None;
    if !missing.is_empty() {
        let mut root = merged.root_mut();
        let mut h = root.add_entry();
        for (id, data) in missing {
            // add_attachment takes the lowest free ID
            if h.add_attachment(id.to_string(), data).id() != id {
                return None;
            }
        }
        holder = Some(h.id());
    }

    merged.merge(theirs).ok()?;
    // The crate deletes entries with ours' back-references, which miss the versions it copied
    // from theirs, so it can drop a binary those versions still use.
    if theirs
        .iter_all_attachments()
        .any(|a| merged.attachment(a.id()).is_none())
    {
        return None;
    }
    take_newer_versions(&mut merged, ours, theirs)?;
    sort_histories(&mut merged, ours, theirs);
    adopt_recycle_bin(&mut merged, theirs);
    merged.remove_unused_attachments();
    if let Some(holder) = holder {
        // References are rebuilt, so this deletes only binaries no version uses, and
        // `EntryMut::remove` (unlike a tracked remove) records no deletion.
        merged.entry_mut(holder)?.remove();
        merged.remove_unused_attachments();
    }

    (nothing_lost(&merged, ours, theirs) && verify(&merged, ours, theirs)).then_some(merged)
}

/// The crate never merges `meta`. Oxkey creates the recycle bin on first delete, so when the
/// other app created it, take theirs; otherwise the next delete would create a second bin.
fn adopt_recycle_bin(merged: &mut Database, theirs: &Database) {
    let in_merged =
        |uuid: Option<Uuid>| uuid.is_some_and(|u| merged.group(GroupId::from_uuid(u)).is_some());
    if !in_merged(merged.meta.recyclebin_uuid) && in_merged(theirs.meta.recyclebin_uuid) {
        merged.meta.recyclebin_uuid = theirs.meta.recyclebin_uuid;
        merged.meta.recyclebin_changed = theirs.meta.recyclebin_changed;
    }
}

/// Every entry and group of either side is in `merged`, unless the other side lacks it and
/// recorded its deletion after its last change. The crate decides a group deletion from the
/// group's direct children only and then removes it recursively, which can take along an
/// entry the other side added or moved there later.
fn nothing_lost(merged: &Database, ours: &Database, theirs: &Database) -> bool {
    [(ours, theirs), (theirs, ours)]
        .into_iter()
        .all(|(side, other)| {
            let kept = |uuid: Uuid, times: &Times, in_merged: bool, in_other: bool| {
                in_merged || (!in_other && deleted_after(other, uuid, times))
            };
            side.iter_all_entries().all(|e| {
                let id = e.id();
                kept(
                    id.uuid(),
                    &e.times,
                    merged.entry(id).is_some(),
                    other.entry(id).is_some(),
                )
            }) && side.iter_all_groups().all(|g| {
                let id = g.id();
                kept(
                    id.uuid(),
                    &g.times,
                    merged.group(id).is_some(),
                    other.group(id).is_some(),
                )
            })
        })
}

/// `db` recorded deleting `uuid` no earlier than `times` says it last changed. A missing time
/// proves nothing.
fn deleted_after(db: &Database, uuid: Uuid, times: &Times) -> bool {
    let changed = times.last_modification.max(times.location_changed);
    match (db.deleted_objects.get(&uuid), changed) {
        (Some(Some(deleted)), Some(changed)) => *deleted >= changed,
        _ => false,
    }
}

/// Where theirs' version of an entry is newer, the crate copies its fields but keeps ours'
/// attachments. Takes theirs' version whole instead, with the merged history and location time.
fn take_newer_versions(merged: &mut Database, ours: &Database, theirs: &Database) -> Option<()> {
    let digests = (digests(merged), digests(theirs));
    for t in theirs.iter_all_entries() {
        let (Some(o), Some(m)) = (ours.entry(t.id()), merged.entry(t.id())) else {
            continue;
        };
        let newer = matches!(
            (t.times.last_modification, o.times.last_modification),
            (Some(t), Some(o)) if t > o
        );
        if !newer || attachments(&m, &digests.0)? == attachments(&t, &digests.1)? {
            continue;
        }
        // a concurrent move; the crate kept ours' location, which theirs' version would undo
        if m.parent().id() != t.parent().id()
            || m.previous_parent().map(|g| g.id()) != t.previous_parent().map(|g| g.id())
        {
            return None;
        }
        let mut version = t.deref().clone();
        version.history = m.history.clone();
        version.times.location_changed = m.times.location_changed;
        *merged.entry_mut(t.id())? = version;
    }
    Some(())
}

/// The crate leaves the histories it merged newest first; KeePass keeps them oldest first and
/// trims from the front (see `move_snapshot_last` in vault.rs). A history equal to ours' or
/// theirs' was not rebuilt and is already in file order, so it is left alone.
fn sort_histories(db: &mut Database, ours: &Database, theirs: &Database) {
    db.foreach_entry_mut(|mut e| {
        let id = e.id();
        let side = |db: &Database| db.entry(id).and_then(|o| o.history.clone());
        if e.history.is_none() || [side(ours), side(theirs)].contains(&e.history) {
            return;
        }
        if let Some(history) = e.history.take() {
            let mut versions = history.get_entries().clone();
            // newest first: reversed, so versions sharing a timestamp keep their oldest-first order
            versions.reverse();
            versions.sort_by_key(|v| v.times.last_modification);
            // the crate files a version again when the other side's history already has it
            versions.dedup_by(|b, a| same_version(a, b));
            // add_entry inserts at the front, so add newest first
            let mut sorted = History::default();
            for v in versions.into_iter().rev() {
                sorted.add_entry(v);
            }
            e.history = Some(sorted);
        }
    });
}

/// Equal versions: same modification time and contents (other times and history aside).
fn same_version(a: &Entry, b: &Entry) -> bool {
    let contents = |e: &Entry| {
        let mut e = e.clone();
        e.times = Times::default();
        e.history = None;
        e
    };
    a.times.last_modification == b.times.last_modification && contents(a) == contents(b)
}

/// SHA-256 of an attachment's bytes, so versions compare without copying them.
type Content = [u8; 32];

fn digests(db: &Database) -> HashMap<AttachmentId, Content> {
    db.iter_all_attachments()
        .map(|a| (a.id(), Sha256::digest(a.get()).into()))
        .collect()
}

/// The version's attachments by name, or `None` when one is missing from the pool. Reading a
/// missing one would panic in the crate, so the IDs are probed first: every name must use its
/// own ID from the pool (a version naming one binary twice is refused as well).
fn attachments(
    v: &EntryRef<'_>,
    digests: &HashMap<AttachmentId, Content>,
) -> Option<BTreeMap<String, Content>> {
    let in_pool = digests.keys().filter(|&&id| v.attachment(id).is_some());
    if in_pool.count() != v.attachments_named().count() {
        return None;
    }
    v.attachments_named()
        .map(|(name, a)| Some((name.to_string(), *digests.get(&a.id())?)))
        .collect()
}

/// What a version has to keep through the merge.
#[derive(PartialEq)]
struct Version {
    modified: Option<NaiveDateTime>,
    fields: HashMap<String, Value<String>>,
    attachments: BTreeMap<String, Content>,
}

/// Every version of every entry, or `None` when one refers to a missing attachment.
fn versions(db: &Database) -> Option<HashMap<EntryId, Vec<Version>>> {
    let digests = digests(db);
    let version = |v: &EntryRef<'_>| {
        Some(Version {
            modified: v.times.last_modification,
            fields: v.fields.clone(),
            attachments: attachments(v, &digests)?,
        })
    };
    db.iter_all_entries()
        .map(|e| {
            let count = e.history.as_ref().map_or(0, |h| h.get_entries().len());
            let history = (0..count).filter_map(|i| e.historical(i));
            let all = std::iter::once(version(&e))
                .chain(history.map(|v| version(&v)))
                .collect::<Option<_>>()?;
            Some((e.id(), all))
        })
        .collect()
}

/// Every merged version equals one of ours or theirs, attachments included.
fn verify(merged: &Database, ours: &Database, theirs: &Database) -> bool {
    let (Some(merged), Some(ours), Some(theirs)) =
        (versions(merged), versions(ours), versions(theirs))
    else {
        return false;
    };
    merged.iter().all(|(id, merged)| {
        let o = ours.get(id).map_or(&[][..], Vec::as_slice);
        let t = theirs.get(id).map_or(&[][..], Vec::as_slice);
        merged.iter().all(|v| o.contains(v) || t.contains(v))
    })
}

#[cfg(test)]
mod tests {
    use super::{merge, verify};
    use chrono::{NaiveDate, NaiveDateTime};
    use keepass::db::{EntryId, GroupId, Times, Value};
    use keepass::Database;

    fn at(minute: u32) -> Option<NaiveDateTime> {
        NaiveDate::from_ymd_opt(2020, 1, 1).and_then(|d| d.and_hms_opt(0, minute, 0))
    }

    fn add(db: &mut Database, title: &str) -> EntryId {
        let mut root = db.root_mut();
        let mut e = root.add_entry();
        e.set_unprotected("Title", title);
        e.times.last_modification = at(0);
        e.id()
    }

    /// A tracked edit, as the vault makes it, stamped `minute`.
    fn edit(db: &mut Database, id: EntryId, minute: u32, key: &str, value: &str) {
        let mut e = db.entry_mut(id).unwrap();
        e.edit_tracking(|e| e.set_unprotected(key, value));
        e.times.last_modification = at(minute);
    }

    fn attach(db: &mut Database, id: EntryId, minute: u32, name: &str, data: &[u8]) {
        let mut e = db.entry_mut(id).unwrap();
        e.add_attachment(name, Value::unprotected(data.to_vec()));
        e.times.last_modification = at(minute);
    }

    fn get(db: &Database, id: EntryId, key: &str) -> Option<String> {
        db.entry(id).and_then(|e| e.get(key).map(str::to_string))
    }

    fn attachment(db: &Database, id: EntryId, history: Option<usize>, name: &str) -> Vec<u8> {
        let e = db.entry(id).unwrap();
        let v = match history {
            Some(i) => e.historical(i).unwrap(),
            None => db.entry(id).unwrap(),
        };
        v.attachment_by_name(name).unwrap().data.get().clone()
    }

    fn base_ab() -> (Database, EntryId, EntryId) {
        let mut db = Database::new();
        let a = add(&mut db, "A");
        let b = add(&mut db, "B");
        (db, a, b)
    }

    #[test]
    fn merges_independent_edits() {
        let (mut ours, a, b) = base_ab();
        let mut theirs = ours.clone();
        edit(&mut ours, a, 1, "Password", "ours");
        edit(&mut theirs, b, 2, "Title", "B2");
        let c = add(&mut theirs, "C");

        let m = merge(&ours, &theirs).expect("merge");
        assert_eq!(get(&m, a, "Password").as_deref(), Some("ours"));
        assert_eq!(get(&m, b, "Title").as_deref(), Some("B2"));
        assert_eq!(get(&m, c, "Title").as_deref(), Some("C"));
    }

    #[test]
    fn newer_edit_wins_and_older_goes_to_history() {
        let (mut ours, a, _) = base_ab();
        let mut theirs = ours.clone();
        edit(&mut ours, a, 1, "Password", "ours");
        edit(&mut theirs, a, 2, "Password", "theirs");

        let m = merge(&ours, &theirs).expect("merge");
        assert_eq!(get(&m, a, "Password").as_deref(), Some("theirs"));
        let history = m.entry(a).unwrap().history.clone().unwrap();
        let versions = history.get_entries();
        // oldest first, as KeePass keeps it
        assert_eq!(versions.last().unwrap().get("Password"), Some("ours"));
        assert_eq!(versions.first().unwrap().get("Password"), None);
    }

    #[test]
    fn deletion_in_theirs_is_applied() {
        let (ours, _, b) = base_ab();
        let mut theirs = ours.clone();
        theirs.entry_mut(b).unwrap().track_changes().remove();

        let m = merge(&ours, &theirs).expect("merge");
        assert!(m.entry(b).is_none());
    }

    #[test]
    fn refuses_unrelated_database() {
        assert!(merge(&Database::new(), &Database::new()).is_none());
    }

    #[test]
    fn refuses_when_attachment_ids_disagree() {
        let (mut ours, a, b) = base_ab();
        let mut theirs = ours.clone();
        attach(&mut ours, a, 1, "a.txt", b"ours");
        attach(&mut theirs, b, 2, "b.txt", b"theirs");

        assert!(merge(&ours, &theirs).is_none());
    }

    #[test]
    fn keeps_shared_attachments_intact() {
        let (mut base, a, b) = base_ab();
        attach(&mut base, a, 1, "doc.pdf", b"pdf");
        edit(&mut base, a, 2, "Notes", "v2");
        base.remove_unused_attachments();
        let mut ours = base.clone();
        let mut theirs = base;
        edit(&mut ours, a, 3, "Notes", "ours");
        edit(&mut theirs, b, 4, "Title", "B2");

        let m = merge(&ours, &theirs).expect("merge");
        assert_eq!(get(&m, a, "Notes").as_deref(), Some("ours"));
        assert_eq!(attachment(&m, a, None, "doc.pdf"), b"pdf");
        let versions = m
            .entry(a)
            .unwrap()
            .history
            .as_ref()
            .unwrap()
            .get_entries()
            .len();
        assert_eq!(versions, 2);
        for i in 0..versions {
            assert_eq!(attachment(&m, a, Some(i), "doc.pdf"), b"pdf");
        }
        assert_eq!(m.num_attachments(), 1);
    }

    #[test]
    fn attachments_from_theirs_survive_when_ids_line_up() {
        let (ours, _, b) = base_ab();
        let mut theirs = ours.clone();
        attach(&mut theirs, b, 2, "t.txt", b"t");

        let m = merge(&ours, &theirs).expect("merge");
        assert_eq!(attachment(&m, b, None, "t.txt"), b"t");
        assert_eq!(m.num_attachments(), 1);
    }

    #[test]
    fn holder_entry_leaves_no_trace() {
        let (mut ours, a, b) = base_ab();
        let mut theirs = ours.clone();
        theirs.entry_mut(a).unwrap().track_changes().remove();
        attach(&mut theirs, b, 2, "t.txt", b"t");
        edit(&mut ours, b, 1, "Notes", "ours");

        let m = merge(&ours, &theirs).expect("merge");
        let ids: Vec<EntryId> = m.iter_all_entries().map(|e| e.id()).collect();
        assert_eq!(ids, vec![b]);
        assert_eq!(m.root().entries().count(), 1);
        assert_eq!(m.deleted_objects.len(), 1);
        assert!(m.deleted_objects.contains_key(&a.uuid()));
    }

    #[test]
    fn verify_rejects_what_the_crate_alone_produces() {
        let (ours, _, b) = base_ab();
        let mut theirs = ours.clone();
        attach(&mut theirs, b, 2, "t.txt", b"t");
        let mut crate_only = ours.clone();
        crate_only.merge(&theirs).unwrap();

        assert!(!verify(&crate_only, &ours, &theirs));
    }

    #[test]
    fn refuses_when_the_crate_drops_a_binary_theirs_still_uses() {
        // theirs duplicated B (sharing its binary) and then deleted B for good
        let (mut ours, _, b) = base_ab();
        attach(&mut ours, b, 0, "x", b"X");
        let mut theirs = ours.clone();
        theirs.entry_mut(b).unwrap().track_changes().remove();
        let c = add(&mut theirs, "C");
        attach(&mut theirs, c, 1, "x", b"X");
        assert_eq!(theirs.num_attachments(), 1);

        assert!(merge(&ours, &theirs).is_none());
    }

    #[test]
    fn attachments_line_up_when_only_the_protected_flag_differs() {
        let (mut ours, a, b) = base_ab();
        attach(&mut ours, a, 1, "a.txt", b"same");
        let mut theirs = ours.clone();
        let id = theirs
            .entry(a)
            .unwrap()
            .attachment_by_name("a.txt")
            .unwrap()
            .id();
        theirs.attachment_mut(id).unwrap().data = Value::protected(b"same".to_vec());
        edit(&mut theirs, b, 2, "Title", "B2");

        let m = merge(&ours, &theirs).expect("merge");
        assert_eq!(get(&m, b, "Title").as_deref(), Some("B2"));
        assert_eq!(attachment(&m, a, None, "a.txt"), b"same");
    }

    fn group(db: &mut Database, parent: Option<GroupId>, name: &str) -> GroupId {
        let parent = parent.unwrap_or_else(|| db.root().id());
        let mut p = db.group_mut(parent).unwrap();
        let mut g = p.add_group();
        g.name = name.into();
        g.times.last_modification = at(0);
        g.times.location_changed = at(0);
        g.id()
    }

    fn add_in(db: &mut Database, group: GroupId, title: &str) -> EntryId {
        let mut g = db.group_mut(group).unwrap();
        let mut e = g.add_entry();
        e.set_unprotected("Title", title);
        e.times.last_modification = at(0);
        e.times.location_changed = at(0);
        e.id()
    }

    fn delete_group(db: &mut Database, id: GroupId) {
        db.group_mut(id).unwrap().track_changes().remove().unwrap();
    }

    #[test]
    fn refuses_when_theirs_deletes_a_group_ours_added_an_entry_to() {
        let mut base = Database::new();
        let g = group(&mut base, None, "G");
        let s = group(&mut base, Some(g), "S");
        let mut ours = base.clone();
        let mut theirs = base;
        let x = add_in(&mut ours, s, "X");
        // dated after the deletion below
        ours.entry_mut(x).unwrap().times.last_modification =
            Some(Times::now() + chrono::Duration::days(1));
        delete_group(&mut theirs, g);

        assert!(merge(&ours, &theirs).is_none());
    }

    #[test]
    fn refuses_when_theirs_deletes_a_group_ours_moved_an_entry_into() {
        let (mut base, a, _) = base_ab();
        let g = group(&mut base, None, "G");
        let mut ours = base.clone();
        let mut theirs = base;
        ours.entry_mut(a)
            .unwrap()
            .track_changes()
            .move_to(g)
            .unwrap();
        delete_group(&mut theirs, g);

        assert!(merge(&ours, &theirs).is_none());
    }

    #[test]
    fn applies_a_group_deletion_ours_did_not_touch() {
        let (mut base, a, _) = base_ab();
        let g = group(&mut base, None, "G");
        let c = add_in(&mut base, g, "C");
        let mut ours = base.clone();
        let mut theirs = base;
        edit(&mut ours, a, 1, "Password", "ours");
        delete_group(&mut theirs, g);

        let m = merge(&ours, &theirs).expect("merge");
        assert!(m.group(g).is_none());
        assert!(m.entry(c).is_none());
        assert_eq!(get(&m, a, "Password").as_deref(), Some("ours"));
    }

    #[test]
    fn files_a_version_once_when_theirs_already_has_it() {
        let (ours, a, _) = base_ab();
        let mut theirs = ours.clone();
        edit(&mut theirs, a, 1, "Password", "t1");
        edit(&mut theirs, a, 2, "Password", "t2");

        let m = merge(&ours, &theirs).expect("merge");
        assert_eq!(get(&m, a, "Password").as_deref(), Some("t2"));
        let e = m.entry(a).unwrap();
        let passwords: Vec<_> = e
            .history
            .as_ref()
            .unwrap()
            .get_entries()
            .iter()
            .map(|v| v.get("Password").map(str::to_string))
            .collect();
        assert_eq!(passwords, [None, Some("t1".to_string())]);
    }

    #[test]
    fn takes_the_recycle_bin_theirs_created() {
        let ours = Database::new();
        let mut theirs = ours.clone();
        let bin = group(&mut theirs, None, "Recycle Bin");
        theirs.meta.recyclebin_uuid = Some(bin.uuid());
        theirs.meta.recyclebin_changed = at(5);

        let m = merge(&ours, &theirs).expect("merge");
        assert_eq!(m.meta.recyclebin_uuid, Some(bin.uuid()));
        assert_eq!(m.meta.recyclebin_changed, at(5));
        assert!(m.recycle_bin().is_some());
    }
}
