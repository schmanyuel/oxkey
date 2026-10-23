//! Bitwarden JSON export (File > Export vault > .json, not encrypted). Turned into the same
//! `CsvTable` as a CSV import, with the mapping already set, so the review sheet and
//! `import_rows` handle both. Logins, secure notes, cards, identities and SSH keys; custom fields
//! become columns of their own. A login's passkey becomes KeePassXC's `KPEX_PASSKEY_*` fields.

use std::collections::HashMap;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    error::VaultError,
    import::{CsvTable, ImportField, TableBuilder},
    passkey,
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

    let mut table = TableBuilder::default();
    let mut with_history = 0;
    let mut unreadable_passkeys = 0;
    let mut extra_passkeys = 0;
    for item in items {
        let mut set = |name: &str, field: ImportField, value: &Value| {
            let text = match value {
                Value::String(s) => s.clone(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                _ => return,
            };
            table.set(name, field, &text);
        };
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
        let passkeys = login["fido2Credentials"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        if let Some(first) = passkeys.first() {
            match passkey_fields(first) {
                Some(fields) => {
                    for (name, field, value) in fields {
                        set(name, field, &value.into());
                    }
                }
                None => unreadable_passkeys += 1,
            }
            if passkeys.len() > 1 {
                extra_passkeys += 1;
            }
        }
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
        if item["passwordHistory"]
            .as_array()
            .is_some_and(|h| !h.is_empty())
        {
            with_history += 1;
        }
        table.end_row();
    }
    if with_history > 0 {
        table.warn(format!(
            "The Bitwarden password history of {with_history} {} is not imported.",
            item_word(with_history)
        ));
    }
    if unreadable_passkeys > 0 {
        table.warn(format!(
            "The passkey of {unreadable_passkeys} {} is not imported: only P-256 (ES256) keys are supported.",
            item_word(unreadable_passkeys)
        ));
    }
    if extra_passkeys > 0 {
        table.warn(format!(
            "{extra_passkeys} {} more than one passkey; only the first one is imported.",
            if extra_passkeys == 1 {
                "item has"
            } else {
                "items have"
            }
        ));
    }
    Ok(table.finish())
}

fn item_word(n: usize) -> &'static str {
    if n == 1 {
        "item"
    } else {
        "items"
    }
}

/// A Bitwarden `fido2Credentials` item as `KPEX_PASSKEY_*` fields. Bitwarden stores the key as
/// base64url PKCS#8 DER and the credential ID as a UUID (or `b64.` + base64url); KeePassXC wants
/// PEM and the base64url of the ID's bytes. `None` if the key cannot be read.
fn passkey_fields(p: &Value) -> Option<[(&'static str, ImportField, String); 5]> {
    let key = p["keyValue"]
        .as_str()?
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_");
    let private_key = passkey::pem_from_der(&URL_SAFE_NO_PAD.decode(key).ok()?)?;
    let id = p["credentialId"].as_str()?;
    let credential_id = match (id.strip_prefix("b64."), Uuid::parse_str(id)) {
        (Some(b64), _) => b64.to_string(),
        (None, Ok(uuid)) => URL_SAFE_NO_PAD.encode(uuid.as_bytes()),
        (None, Err(_)) => id.to_string(),
    };
    let text = |k: &str| p[k].as_str().unwrap_or_default().to_string();
    Some([
        (passkey::RELYING_PARTY, ImportField::Custom, text("rpId")),
        (passkey::USERNAME, ImportField::Custom, text("userName")),
        (passkey::CREDENTIAL_ID, ImportField::Custom, credential_id),
        (
            passkey::USER_HANDLE,
            ImportField::Custom,
            text("userHandle"),
        ),
        (
            passkey::PRIVATE_KEY_PEM,
            ImportField::ProtectedCustom,
            private_key,
        ),
    ])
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
    fn passkeys_become_keepassxc_fields() {
        let t = read(
            r#"{"items": [
                {"type": 1, "name": "A", "login": {"username": "me", "fido2Credentials": [{
                    "credentialId": "00112233-4455-6677-8899-aabbccddeeff",
                    "keyType": "public-key", "keyAlgorithm": "ECDSA", "keyCurve": "P-256",
                    "keyValue": "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgzSN9gY-P1aSAnVdBl5gm1X5G3NTQWOXcJS-x8mL-EtyhRANCAAT140js3buZu0cFAXzF_WfLG_jA5-iliq6ytoTpgRU5yuUME46d3i4edGbfi2ZX_djWPAd1_z8_CyynI-VjYF6j",
                    "rpId": "example.com", "userHandle": "dXNlcg", "userName": "me@example.com"
                }]}},
                {"type": 1, "name": "B", "login": {"fido2Credentials": [
                    {"credentialId": "x", "keyValue": "AAAA"}, {"credentialId": "y", "keyValue": "AAAA"}
                ]}}
            ]}"#,
        )
        .unwrap();
        let col = |name: &str| t.headers.iter().position(|h| h == name).unwrap();
        let row = &t.rows[0];
        assert_eq!(row[col(passkey::RELYING_PARTY)], "example.com");
        assert_eq!(row[col(passkey::USERNAME)], "me@example.com");
        assert_eq!(row[col(passkey::CREDENTIAL_ID)], "ABEiM0RVZneImaq7zN3u_w");
        assert_eq!(row[col(passkey::USER_HANDLE)], "dXNlcg");
        assert_eq!(row[col(passkey::PRIVATE_KEY_PEM)], passkey::tests::PRIVATE);
        assert_eq!(t.mapping[col(passkey::PRIVATE_KEY_PEM)], ProtectedCustom);
        assert_eq!(t.warnings.len(), 2, "{:?}", t.warnings);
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
