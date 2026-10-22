//! 1Password 1PUX export (File > Export > .1pux, not encrypted): a zip archive holding
//! `export.data`, JSON. Turned into the same `CsvTable` as a CSV import, with the mapping already
//! set, so the review sheet and `import_rows` handle both. Every item category works the same
//! way: login fields and section fields become columns, archived items go to `Archive/<vault>`.

use std::{
    collections::HashSet,
    io::{Read, Seek},
};

use chrono::DateTime;
use serde_json::Value;

use crate::{
    error::VaultError,
    import::{CsvTable, ImportField, TableBuilder},
    zip,
};

/// Columns the importer sets itself. A custom field with one of these names gets a suffix, or its
/// values would land in a column with a different meaning.
const STANDARD: &[&str] = &[
    "Vault",
    "Title",
    "Username",
    "Password",
    "URL",
    "Notes",
    "Tags",
    "TOTP",
    "Other URLs",
];

pub(crate) fn read(archive: &mut (impl Read + Seek)) -> Result<CsvTable, VaultError> {
    let invalid = |message: &str| VaultError::InvalidOperation {
        message: message.into(),
    };
    let not_1pux = || invalid("The file is not a 1Password export (.1pux).");
    let data = zip::read_member(archive, "export.data")?
        .ok_or_else(|| invalid("The zip archive is not a 1Password export (.1pux)."))?;
    let json: Value = serde_json::from_slice(&data).map_err(|_| not_1pux())?;
    let accounts = json["accounts"].as_array().ok_or_else(not_1pux)?;

    let mut table = TableBuilder::default();
    let (mut with_history, mut attachments, mut skipped) = (0, 0, 0);
    for account in accounts {
        let account_name = ["accountName", "email"]
            .iter()
            .find_map(|k| non_empty(&account["attrs"][*k]))
            .unwrap_or("Account");
        for vault in list(&account["vaults"]) {
            let vault_name = non_empty(&vault["attrs"]["name"]).unwrap_or_default();
            for item in list(&vault["items"]) {
                let overview = &item["overview"];
                let details = &item["details"];
                let group = [
                    (item["state"] == "archived").then_some("Archive"),
                    (accounts.len() > 1).then_some(account_name),
                    Some(vault_name),
                ]
                .into_iter()
                .flatten()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("/");
                table.set("Vault", ImportField::Group, &group);
                table.set(
                    "Title",
                    ImportField::Title,
                    overview["title"].as_str().unwrap_or_default(),
                );

                let login: Vec<&Value> = list(&details["loginFields"]).collect();
                let by_designation = |d: &str| {
                    login
                        .iter()
                        .position(|f| f["designation"] == d && non_empty(&f["value"]).is_some())
                };
                let (user_at, pass_at) = (by_designation("username"), by_designation("password"));
                let mut fields = Vec::new();
                for section in list(&details["sections"]) {
                    for f in list(&section["fields"]) {
                        let Some((kind, value)) =
                            f["value"].as_object().and_then(|o| o.iter().next())
                        else {
                            continue;
                        };
                        if kind == "file" {
                            attachments += 1;
                            continue;
                        }
                        let name = ["title", "id"]
                            .iter()
                            .find_map(|k| non_empty(&f[*k]))
                            .unwrap_or("Field");
                        let Some(value) = text(kind, value) else {
                            skipped += 1;
                            continue;
                        };
                        fields.push((name, kind.as_str(), value));
                    }
                }

                let mut password = pass_at
                    .and_then(|i| login[i]["value"].as_str())
                    .or_else(|| non_empty(&details["password"]))
                    .unwrap_or_default();
                // Database, Server and Router items keep the password in a section
                let section_password = if password.is_empty() {
                    fields.iter().position(|(name, kind, value)| {
                        *kind == "concealed"
                            && name.eq_ignore_ascii_case("password")
                            && !value.trim().is_empty()
                    })
                } else {
                    None
                };
                if let Some(i) = section_password {
                    password = &fields[i].2;
                }
                let otp_at = fields
                    .iter()
                    .position(|(_, kind, value)| *kind == "totp" && !value.trim().is_empty());

                let mut urls: Vec<&str> = Vec::new();
                for url in [non_empty(&overview["url"])]
                    .into_iter()
                    .flatten()
                    .chain(list(&overview["urls"]).filter_map(|u| non_empty(&u["url"])))
                {
                    if !urls.contains(&url) {
                        urls.push(url);
                    }
                }
                let tags: Vec<&str> = list(&overview["tags"]).filter_map(Value::as_str).collect();
                table.set(
                    "Username",
                    ImportField::Username,
                    user_at
                        .and_then(|i| login[i]["value"].as_str())
                        .unwrap_or_default(),
                );
                table.set("Password", ImportField::Password, password);
                if let Some((first, rest)) = urls.split_first() {
                    table.set("URL", ImportField::Url, first);
                    table.set("Other URLs", ImportField::Custom, &rest.join("\n"));
                }
                table.set(
                    "Notes",
                    ImportField::Notes,
                    details["notesPlain"].as_str().unwrap_or_default(),
                );
                table.set("Tags", ImportField::Tags, &tags.join(", "));
                if let Some(i) = otp_at {
                    table.set("TOTP", ImportField::Otp, &fields[i].2);
                }

                // the standard columns are taken; a clash gets " 2", " 3", ...
                let mut used: HashSet<String> = STANDARD.iter().map(|s| (*s).into()).collect();
                let mut custom = |name: &str, field: ImportField, value: &str| {
                    if value.trim().is_empty() {
                        return;
                    }
                    let mut unique = name.to_string();
                    let mut n = 2;
                    while !used.insert(unique.clone()) {
                        unique = format!("{name} {n}");
                        n += 1;
                    }
                    table.set(&unique, field, value);
                };
                for (i, f) in login.iter().enumerate() {
                    if Some(i) == user_at || Some(i) == pass_at {
                        continue;
                    }
                    let field = if f["fieldType"] == "P" {
                        ImportField::ProtectedCustom
                    } else {
                        ImportField::Custom
                    };
                    custom(
                        non_empty(&f["name"]).unwrap_or("Field"),
                        field,
                        f["value"].as_str().unwrap_or_default(),
                    );
                }
                for (i, (name, kind, value)) in fields.iter().enumerate() {
                    if Some(i) == section_password || Some(i) == otp_at {
                        continue;
                    }
                    let field = match *kind {
                        "concealed" | "creditCardNumber" | "sshKey" | "totp" => {
                            ImportField::ProtectedCustom
                        }
                        _ => ImportField::Custom,
                    };
                    custom(name, field, value);
                }

                if list(&details["passwordHistory"]).next().is_some() {
                    with_history += 1;
                }
                if details["documentAttributes"].is_object() {
                    attachments += 1;
                }
                table.end_row();
            }
        }
    }
    if with_history > 0 {
        table.warn(format!(
            "The 1Password password history of {with_history} {} is not imported.",
            if with_history == 1 { "item" } else { "items" }
        ));
    }
    match attachments {
        0 => {}
        1 => table.warn("1 attachment is not imported.".into()),
        n => table.warn(format!("{n} attachments are not imported.")),
    }
    match skipped {
        0 => {}
        1 => table.warn("1 field is not imported.".into()),
        n => table.warn(format!("{n} fields are not imported.")),
    }
    Ok(table.finish())
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// The string, unless it is missing or blank.
fn non_empty(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.trim().is_empty())
}

/// The text of a field value, `kind` being the single key of the `value` object. `None` when the
/// value has content in a shape this importer does not know.
fn text(kind: &str, value: &Value) -> Option<String> {
    let string = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Some(match (kind, value) {
        ("reference", _) => String::new(),
        ("date", _) => value.as_i64().and_then(date).unwrap_or_default(),
        ("monthYear", _) => value.as_i64().map(month_year).unwrap_or_default(),
        // a plain value where the kind usually has an object
        (_, Value::String(s)) => s.clone(),
        (_, Value::Number(n)) => n.to_string(),
        ("email", _) => string(&value["email_address"]),
        ("sshKey", _) => string(&value["privateKey"]),
        ("address", _) => {
            let part = |k: &str| non_empty(&value[k]).unwrap_or_default();
            let region: Vec<&str> = ["city", "state", "zip"]
                .iter()
                .map(|k| part(k))
                .filter(|p| !p.is_empty())
                .collect();
            [part("street"), &region.join(" "), part("country")]
                .into_iter()
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        }
        (_, Value::Object(o)) if !o.is_empty() => return None,
        (_, Value::Array(a)) if !a.is_empty() => return None,
        _ => String::new(),
    })
}

/// Unix seconds -> "2020-01-01" (UTC).
fn date(seconds: i64) -> Option<String> {
    Some(
        DateTime::from_timestamp(seconds, 0)?
            .format("%Y-%m-%d")
            .to_string(),
    )
}

/// 202512 -> "12/2025". A value without a month 1-12 stays the raw number.
fn month_year(value: i64) -> String {
    match value % 100 {
        1..=12 => format!("{:02}/{}", value % 100, value / 100),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_invalid(r: Result<CsvTable, VaultError>) -> bool {
        matches!(r, Err(VaultError::InvalidOperation { .. }))
    }

    #[test]
    fn rejects_zip_without_export_data() {
        let zip = crate::zip::archive(&[("export.attributes", b"{}", true)]);
        assert!(is_invalid(read(&mut std::io::Cursor::new(zip))));
    }

    #[test]
    fn rejects_other_json() {
        let zip = crate::zip::archive(&[("export.data", br#"{"items": []}"#, true)]);
        assert!(is_invalid(read(&mut std::io::Cursor::new(zip))));
    }

    #[test]
    fn formats_month_year_and_dates() {
        assert_eq!(month_year(202512), "12/2025");
        assert_eq!(month_year(200901), "01/2009");
        assert_eq!(month_year(0), "0");
        assert_eq!(month_year(2025), "2025");
        assert_eq!(month_year(202513), "202513");
        assert_eq!(date(1577836800).as_deref(), Some("2020-01-01"));
        assert_eq!(date(i64::MAX), None);
    }

    #[test]
    fn keeps_plain_values_and_counts_skipped_fields() {
        let json = br#"{"accounts": [{"attrs": {}, "vaults": [{"attrs": {"name": "V"}, "items": [
            {"overview": {"title": "T"}, "details": {"sections": [{"fields": [
                {"title": "Mail", "value": {"email": "x@y"}},
                {"title": "Weird", "value": {"hologram": {"a": 1}}},
                {"title": "Weirder", "value": {"hologram": [1]}},
                {"title": "Ref", "value": {"reference": "abc"}}
            ]}]}}]}]}]}"#;
        let zip = crate::zip::archive(&[("export.data", json, true)]);
        let table = read(&mut std::io::Cursor::new(zip)).unwrap();
        let col = table.headers.iter().position(|h| h == "Mail").unwrap();
        assert_eq!(table.rows[0][col], "x@y");
        assert_eq!(table.warnings, ["2 fields are not imported."]);
    }
}
