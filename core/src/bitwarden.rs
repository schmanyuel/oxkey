//! Bitwarden JSON export (File > Export vault > .json, not encrypted). Turned into the same
//! `CsvTable` as a CSV import, with the mapping already set, so the review sheet and
//! `import_rows` handle both. Logins, secure notes, cards, identities and SSH keys; custom fields
//! become columns of their own.

use std::collections::HashMap;

use serde_json::Value;

use crate::{
    error::VaultError,
    import::{CsvTable, ImportField},
};

/// Values that stay hidden until revealed, by their key in the item's `card`, `identity` or
/// `sshKey` object.
const SECRET_KEYS: &[&str] = &[
    "number",
    "code",
    "ssn",
    "passportNumber",
    "licenseNumber",
    "privateKey",
];

pub(crate) fn read(text: &str) -> Result<CsvTable, VaultError> {
    let invalid = |message: &str| VaultError::InvalidOperation {
        message: message.into(),
    };
    let json: Value = serde_json::from_str(text)
        .map_err(|_| invalid("The file is not a Bitwarden JSON export."))?;
    if json["encrypted"] == true || json["passwordProtected"] == true {
        return Err(invalid(
            "This Bitwarden export is encrypted. Export again with the format \u{201C}.json\u{201D} (not encrypted).",
        ));
    }
    let items = json["items"]
        .as_array()
        .ok_or_else(|| invalid("The file is not a Bitwarden JSON export."))?;
    let folders: HashMap<&str, &str> = json["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f["id"].as_str()?, f["name"].as_str()?)))
        .collect();

    let mut table = Table::default();
    for item in items {
        let mut row = HashMap::new();
        let mut set =
            |name: &str, field: ImportField, value: &Value| table.set(&mut row, name, field, value);
        let folder = item["folderId"].as_str().and_then(|id| folders.get(id));
        set(
            "Folder",
            ImportField::Group,
            &folder.map_or(Value::Null, |f| (*f).into()),
        );
        set("Name", ImportField::Title, &item["name"]);
        let login = &item["login"];
        set("Username", ImportField::Username, &login["username"]);
        set("Password", ImportField::Password, &login["password"]);
        let uris: Vec<&str> = login["uris"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|u| u["uri"].as_str())
            .collect();
        if let Some((first, rest)) = uris.split_first() {
            set("URL", ImportField::Url, &(*first).into());
            set("Other URLs", ImportField::Custom, &rest.join("\n").into());
        }
        set("TOTP", ImportField::Otp, &login["totp"]);
        set("Notes", ImportField::Notes, &item["notes"]);
        for (section, prefix) in [("card", "Card "), ("identity", ""), ("sshKey", "SSH ")] {
            for (key, value) in item[section].as_object().into_iter().flatten() {
                let field = if SECRET_KEYS.contains(&key.as_str()) {
                    ImportField::ProtectedCustom
                } else {
                    ImportField::Custom
                };
                set(&format!("{prefix}{}", label(key)), field, value);
            }
        }
        for f in item["fields"].as_array().into_iter().flatten() {
            let name = f["name"].as_str().unwrap_or_default();
            // type 1 = hidden; 3 = linked to another field, it holds no value
            let field = match f["type"].as_u64() {
                Some(1) => ImportField::ProtectedCustom,
                _ => ImportField::Custom,
            };
            set(name, field, &f["value"]);
        }
        table.rows.push(row);
    }
    Ok(table.finish())
}

/// Columns are created when a value first needs them, so empty ones never show up.
#[derive(Default)]
struct Table {
    headers: Vec<String>,
    mapping: Vec<ImportField>,
    rows: Vec<HashMap<usize, String>>,
}

impl Table {
    fn set(
        &mut self,
        row: &mut HashMap<usize, String>,
        name: &str,
        field: ImportField,
        value: &Value,
    ) {
        let value = match value {
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            _ => return,
        };
        if value.trim().is_empty() {
            return;
        }
        let name = if name.trim().is_empty() {
            "Field"
        } else {
            name
        };
        let i = match self.headers.iter().position(|h| h == name) {
            Some(i) => i,
            None => {
                self.headers.push(name.into());
                self.mapping.push(field);
                self.headers.len() - 1
            }
        };
        // a field that is hidden in any item stays hidden in all
        if field == ImportField::ProtectedCustom && self.mapping[i] == ImportField::Custom {
            self.mapping[i] = field;
        }
        row.insert(i, value);
    }

    fn finish(self) -> CsvTable {
        let width = self.headers.len();
        let rows = self
            .rows
            .into_iter()
            .map(|mut r| {
                (0..width)
                    .map(|i| r.remove(&i).unwrap_or_default())
                    .collect()
            })
            .collect();
        CsvTable {
            headers: self.headers,
            rows,
            mapping: self.mapping,
        }
    }
}

/// "cardholderName" -> "Cardholder Name", "address1" -> "Address 1".
fn label(key: &str) -> String {
    let mut out = String::new();
    for (i, c) in key.chars().enumerate() {
        let prev = out.chars().last();
        let boundary = c.is_ascii_uppercase()
            || (c.is_ascii_digit() && prev.is_some_and(|p| !p.is_ascii_digit()));
        if i > 0 && boundary {
            out.push(' ');
        }
        out.push(if i == 0 { c.to_ascii_uppercase() } else { c });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ImportField::*;

    #[test]
    fn labels() {
        assert_eq!(label("cardholderName"), "Cardholder Name");
        assert_eq!(label("address1"), "Address 1");
        assert_eq!(label("ssn"), "Ssn");
    }

    #[test]
    fn rejects_encrypted_and_other_json() {
        assert!(read(r#"{"encrypted": true, "items": []}"#).is_err());
        assert!(read(r#"{"passwordProtected": true}"#).is_err());
        assert!(read(r#"{"foo": 1}"#).is_err());
        assert!(read("{not json").is_err());
    }

    #[test]
    fn hidden_in_one_item_is_hidden_for_the_column() {
        let t = read(
            r#"{"items": [
                {"type": 2, "name": "A", "fields": [{"name": "PIN", "value": "1", "type": 0}]},
                {"type": 2, "name": "B", "fields": [{"name": "PIN", "value": "2", "type": 1},
                                                    {"name": "Linked", "value": null, "type": 3}]}
            ]}"#,
        )
        .unwrap();
        assert_eq!(t.headers, ["Name", "PIN"]);
        assert_eq!(t.mapping, [Title, ProtectedCustom]);
        assert_eq!(t.rows, [vec!["A", "1"], vec!["B", "2"]]);
    }
}
