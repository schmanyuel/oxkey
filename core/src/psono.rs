//! Psono CSV export (Account > Export > CSV). The file has a column set per item type
//! (`website_password_title`, `credit_card_number`, ...); each row fills only the set named in
//! its `type` column. Turned into the same `CsvTable` as a CSV import, with the mapping already
//! set, so the review sheet and `import_rows` handle it.

use serde_json::Value;

use crate::{
    import::{CsvTable, ImportField, TableBuilder},
    totp::percent_encode,
};

/// Values that stay hidden until revealed, by their key after the type prefix.
const SECRET_KEYS: &[&str] = &[
    "private_key",
    "private",
    "number",
    "cvc",
    "pin",
    "retrieval_code",
    "file_content",
];

/// Psono's header starts with `path,type` and has the website password columns.
pub(crate) fn is_psono(headers: &[String]) -> bool {
    headers.starts_with(&["path".into(), "type".into()])
        && headers.iter().any(|h| h == "website_password_title")
}

pub(crate) fn read(headers: &[String], rows: &[Vec<String>]) -> CsvTable {
    let mut table = TableBuilder::default();
    let mut passkeys = 0;
    for row in rows {
        let cell = |name: &str| {
            headers
                .iter()
                .position(|h| h == name)
                .map_or("", |i| row[i].as_str())
        };
        let kind = cell("type");
        if kind == "passkey" {
            passkeys += 1;
            continue;
        }
        table.set("Folder", ImportField::Group, &folder(cell("path")));
        let prefix = format!("{kind}_");
        let mut otp = Otp::default();
        for (header, value) in headers.iter().zip(row) {
            let Some(key) = header.strip_prefix(&prefix) else {
                continue;
            };
            // website passwords: `totp_code`; TOTP items: `code`
            let otp_key = key.strip_prefix("totp_").or((kind == "totp").then_some(key));
            match (key, otp_key) {
                (_, Some("code")) => otp.secret = value.trim(),
                (_, Some("algorithm")) => otp.algorithm = value.trim(),
                (_, Some("period")) => otp.period = value.trim(),
                (_, Some("digits")) => otp.digits = value.trim(),
                ("title", _) => table.set("Title", ImportField::Title, value),
                ("username", _) => table.set("Username", ImportField::Username, value),
                ("password", _) => table.set("Password", ImportField::Password, value),
                ("url", _) => table.set("URL", ImportField::Url, value),
                ("notes", _) => table.set("Notes", ImportField::Notes, value),
                // Psono's autofill settings; Oxkey matches by URL
                ("auto_submit" | "url_filter", _) => {}
                _ => {
                    let field = if SECRET_KEYS.contains(&key) {
                        ImportField::ProtectedCustom
                    } else {
                        ImportField::Custom
                    };
                    table.set(&label(key), field, value);
                }
            }
        }
        table.set("TOTP", ImportField::Otp, &otp.input(cell(&format!("{prefix}title"))));
        for f in json_array(cell("custom_fields")) {
            let field = if f["type"] == "password" {
                ImportField::ProtectedCustom
            } else {
                ImportField::Custom
            };
            if let (Some(name), Some(value)) = (f["name"].as_str(), f["value"].as_str()) {
                table.set(name, field, value);
            }
        }
        let tags = json_array(cell("tags"));
        let tags: Vec<&str> = tags.iter().filter_map(Value::as_str).collect();
        table.set("Tags", ImportField::Tags, &tags.join(", "));
        table.end_row();
    }
    if passkeys > 0 {
        table.warn(format!(
            "{passkeys} {} not imported: Oxkey has no passkey support yet.",
            if passkeys == 1 {
                "passkey is"
            } else {
                "passkeys are"
            }
        ));
    }
    table.finish()
}

#[derive(Default)]
struct Otp<'a> {
    secret: &'a str,
    algorithm: &'a str,
    period: &'a str,
    digits: &'a str,
}

impl Otp<'_> {
    /// The secret alone when it uses the defaults (SHA1, 30 s, 6 digits), else an `otpauth://` URI.
    fn input(&self, title: &str) -> String {
        let default = |v: &str, d: &str| v.is_empty() || v.eq_ignore_ascii_case(d);
        if self.secret.is_empty()
            || default(self.algorithm, "SHA1")
                && default(self.period, "30")
                && default(self.digits, "6")
        {
            return self.secret.into();
        }
        let secret: String = self
            .secret
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '='))
            .collect();
        let mut uri = format!(
            "otpauth://totp/{}?secret={}",
            percent_encode(title),
            secret.to_ascii_uppercase()
        );
        for (key, value) in [
            ("algorithm", self.algorithm),
            ("period", self.period),
            ("digits", self.digits),
        ] {
            if !value.is_empty() {
                uri += &format!("&{key}={}", percent_encode(value));
            }
        }
        uri
    }
}

/// `\Work\Mail\` -> `Work/Mail`; the root `\` -> "".
// ponytail: a `/` inside a Psono folder name splits it into two groups
fn folder(path: &str) -> String {
    path.split('\\')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// Psono writes custom fields and tags as JSON arrays; an empty or unreadable cell gives none.
fn json_array(cell: &str) -> Vec<Value> {
    serde_json::from_str(cell).unwrap_or_default()
}

/// "first_name" -> "First Name".
fn label(key: &str) -> String {
    key.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_labels() {
        assert_eq!(folder("\\"), "");
        assert_eq!(folder("\\Work\\Mail\\"), "Work/Mail");
        assert_eq!(label("valid_through"), "Valid Through");
    }

    #[test]
    fn otp_uri_only_for_non_default_settings() {
        let otp = |algorithm, period, digits| Otp {
            secret: "jbsw y3dp",
            algorithm,
            period,
            digits,
        };
        assert_eq!(otp("SHA1", "30", "6").input("A"), "jbsw y3dp");
        assert_eq!(
            otp("SHA256", "30", "8").input("A b"),
            "otpauth://totp/A%20b?secret=JBSWY3DP&algorithm=SHA256&period=30&digits=8"
        );
    }
}
