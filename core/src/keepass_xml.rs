//! KeePass 2 XML export (KeePass: File > Export > KeePass XML (2.x); KeePassXC: Database > Export
//! to XML). Values are plain text there. Becomes a `CsvTable` like the other imports; attachments
//! and history do not fit into it and are reported as warnings.

use serde::{de::IgnoredAny, Deserialize};

use crate::{
    error::VaultError,
    import::{CsvTable, ImportField, TableBuilder},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct KeePassFile {
    #[serde(default)]
    meta: Meta,
    root: Root,
}

#[derive(Deserialize, Default)]
struct Meta {
    #[serde(rename = "RecycleBinUUID", default)]
    recycle_bin_uuid: String,
}

#[derive(Deserialize)]
struct Root {
    #[serde(rename = "Group")]
    group: Group,
}

#[derive(Deserialize)]
struct Group {
    #[serde(rename = "UUID", default)]
    uuid: String,
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Entry", default)]
    entries: Vec<Entry>,
    #[serde(rename = "Group", default)]
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "String", default)]
    strings: Vec<StringField>,
    #[serde(rename = "Binary", default)]
    binaries: Vec<IgnoredAny>,
    #[serde(rename = "Tags", default)]
    tags: String,
    #[serde(rename = "History")]
    history: Option<History>,
}

#[derive(Deserialize)]
struct History {
    #[serde(rename = "Entry", default)]
    entries: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct StringField {
    #[serde(rename = "Key")]
    key: String,
    #[serde(rename = "Value")]
    value: FieldValue,
}

#[derive(Deserialize)]
struct FieldValue {
    #[serde(rename = "$text", default)]
    text: String,
    /// Export: the value is plain text and should stay protected.
    #[serde(rename = "@ProtectInMemory", default)]
    protect_in_memory: String,
    /// Inside a KDBX file: the value is encrypted with the inner stream, unreadable here.
    #[serde(rename = "@Protected", default)]
    protected: String,
}

#[derive(Default)]
struct Left {
    attachments: usize,
    histories: usize,
}

pub(crate) fn read(text: &str) -> Result<CsvTable, VaultError> {
    let file: KeePassFile = quick_xml::de::from_str(text)
        .map_err(|_| invalid("The file is not a KeePass XML export."))?;
    let mut table = TableBuilder::default();
    let mut left = Left::default();
    // the root group's name is not part of the paths
    walk(
        &file.root.group,
        &mut vec![],
        &file.meta.recycle_bin_uuid,
        &mut table,
        &mut left,
    )?;
    if left.attachments > 0 {
        table.warn(format!(
            "{} {} not imported. Save them from KeePass and attach them again.",
            left.attachments,
            if left.attachments == 1 {
                "attachment is"
            } else {
                "attachments are"
            }
        ));
    }
    if left.histories > 0 {
        table.warn(format!(
            "The history of {} {} is not imported.",
            left.histories,
            if left.histories == 1 {
                "entry"
            } else {
                "entries"
            }
        ));
    }
    Ok(table.finish())
}

fn invalid(message: &str) -> VaultError {
    VaultError::InvalidOperation {
        message: message.into(),
    }
}

/// Adds the entries of `group` and its subgroups; the recycle bin is skipped.
fn walk(
    group: &Group,
    path: &mut Vec<String>,
    bin: &str,
    table: &mut TableBuilder,
    left: &mut Left,
) -> Result<(), VaultError> {
    for entry in &group.entries {
        table.set("Group", ImportField::Group, &path.join("/"));
        for s in &entry.strings {
            if s.value.protected.eq_ignore_ascii_case("true") {
                return Err(invalid(
                    "This XML holds encrypted values. Export it from KeePass as \u{201C}KeePass XML (2.x)\u{201D}.",
                ));
            }
            let field = match s.key.as_str() {
                "Title" => ImportField::Title,
                "UserName" => ImportField::Username,
                "Password" => ImportField::Password,
                "URL" => ImportField::Url,
                "Notes" => ImportField::Notes,
                "otp" => ImportField::Otp,
                _ if s.value.protect_in_memory.eq_ignore_ascii_case("true") => {
                    ImportField::ProtectedCustom
                }
                _ => ImportField::Custom,
            };
            table.set(&s.key, field, &s.value.text);
        }
        table.set("Tags", ImportField::Tags, &entry.tags);
        table.end_row();
        left.attachments += entry.binaries.len();
        left.histories += usize::from(
            entry
                .history
                .as_ref()
                .is_some_and(|h| !h.entries.is_empty()),
        );
    }
    for child in &group.groups {
        if !bin.is_empty() && child.uuid == bin {
            continue;
        }
        path.push(child.name.clone());
        walk(child, path, bin, table, left)?;
        path.pop();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ImportField::*;

    /// The KeePass 2 XML the test databases were made from.
    fn fixture() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fixture.xml"
        ))
        .unwrap()
    }

    #[test]
    fn reads_the_fixture_with_groups_custom_fields_and_warnings() {
        let t = read(&fixture()).unwrap();
        let col = |h: &str| t.headers.iter().position(|x| x == h).unwrap();
        assert_eq!(t.mapping[col("Group")], Group);
        assert_eq!(t.mapping[col("UserName")], Username);
        assert_eq!(t.mapping[col("PIN")], Custom);
        let titles: Vec<_> = t.rows.iter().map(|r| r[col("Title")].as_str()).collect();
        assert_eq!(
            titles,
            ["Root Note", "Work Mail", "Ünïcødé 🔑", "Bank Login", "Visa"]
        );
        let bank = &t.rows[3];
        assert_eq!(bank[col("Group")], "Banking");
        assert_eq!(bank[col("Password")], "bank-pass-3");
        assert_eq!(t.rows[4][col("Group")], "Banking/Cards");
        assert_eq!(
            t.warnings,
            [
                "1 attachment is not imported. Save them from KeePass and attach them again.",
                "The history of 1 entry is not imported."
            ]
        );
    }

    #[test]
    fn protect_in_memory_and_recycle_bin() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<KeePassFile><Meta><RecycleBinUUID>YmluYmluYmluYmluYmluYg==</RecycleBinUUID></Meta>
<Root><Group><UUID>cm9vdA==</UUID><Name>Root</Name>
  <Entry><String><Key>Title</Key><Value>A</Value></String>
         <String><Key>Secret</Key><Value ProtectInMemory="True">s</Value></String>
         <String><Key>Empty</Key><Value/></String><Tags>x;y</Tags></Entry>
  <Group><UUID>YmluYmluYmluYmluYmluYg==</UUID><Name>Recycle Bin</Name>
    <Entry><String><Key>Title</Key><Value>Deleted</Value></String></Entry></Group>
</Group></Root></KeePassFile>"#;
        let t = read(xml).unwrap();
        assert_eq!(t.headers, ["Title", "Secret", "Tags"]);
        assert_eq!(t.mapping, [Title, ProtectedCustom, Tags]);
        assert_eq!(t.rows, [vec!["A", "s", "x;y"]]);
        assert!(t.warnings.is_empty());
    }

    #[test]
    fn refuses_encrypted_values_and_other_xml() {
        let xml = r#"<KeePassFile><Root><Group><Name>R</Name><Entry>
            <String><Key>Password</Key><Value Protected="True">c2VjcmV0</Value></String>
            </Entry></Group></Root></KeePassFile>"#;
        assert!(read(xml).is_err());
        assert!(read("<html><body/></html>").is_err());
    }
}
