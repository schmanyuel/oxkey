//! Import from other password managers. CSV: browser exports (Chrome, Edge, Firefox, Safari),
//! Bitwarden, 1Password, KeePassXC and Psono CSV, or any CSV with a header row. Also Bitwarden JSON,
//! KeePass 2 XML and 1Password `.1pux`. `read_csv` guesses what each column is; the UI shows that
//! for review before `Vault::import_csv` writes anything.

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Cursor, Read, Seek},
};

use keepass::{
    db::{GroupId, Times},
    Database,
};

use crate::{
    error::VaultError,
    model::{CustomField, EntryDraft},
    totp::set_totp,
    vault::{is_standard, set_fields},
};

/// What a CSV column becomes in the entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum ImportField {
    Ignore,
    Title,
    Username,
    Password,
    Url,
    Notes,
    /// One-time code: `otpauth://` URI, Base32 secret or `steam://` secret.
    Otp,
    /// Group path below the import group, `/`-separated.
    Group,
    /// Comma- or semicolon-separated.
    Tags,
    /// A custom field named after the column.
    Custom,
    /// A protected custom field named after the column (hidden until revealed).
    ProtectedCustom,
}

#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct CsvTable {
    pub headers: Vec<String>,
    /// Every row has exactly one cell per header.
    pub rows: Vec<Vec<String>>,
    /// One per header: what the column becomes. Guessed by `read_csv`, changeable by the user.
    pub mapping: Vec<ImportField>,
    /// What the export holds but the import leaves out, to show before importing.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct ImportResult {
    pub group_id: String,
    pub entries: u32,
}

/// Reads an export for review: Bitwarden JSON (unencrypted), KeePass 2 XML, or CSV with a header
/// row.
#[uniffi::export]
pub fn read_import(text: String) -> Result<CsvTable, VaultError> {
    let body = text.trim_start_matches('\u{feff}').trim_start();
    if body.starts_with('{') {
        crate::bitwarden::read(body)
    } else if body.starts_with('<') {
        crate::keepass_xml::read(body)
    } else {
        read_csv(text)
    }
}

/// Reads an export held in memory: a 1Password `.1pux` archive (not encrypted), or text as
/// `read_import` takes it. Text that is not UTF-8 is read as Windows-1252, what older Windows
/// exports use.
#[uniffi::export]
pub fn read_import_data(data: Vec<u8>) -> Result<CsvTable, VaultError> {
    read_source(&mut Cursor::new(data))
}

/// Like `read_import_data` for a file on disk. A `.1pux` is read in place, so its attachments
/// never have to fit in memory or cross the FFI.
#[uniffi::export]
pub fn read_import_file(path: String) -> Result<CsvTable, VaultError> {
    read_source(&mut File::open(path)?)
}

fn read_source(source: &mut (impl Read + Seek)) -> Result<CsvTable, VaultError> {
    let mut magic = Vec::new();
    source.by_ref().take(4).read_to_end(&mut magic)?;
    source.rewind()?;
    if magic == b"PK\x03\x04" || magic == b"PK\x05\x06" {
        return crate::onepux::read(source);
    }
    let mut data = Vec::new();
    source.read_to_end(&mut data)?;
    read_import(match String::from_utf8(data) {
        Ok(text) => text,
        Err(e) => windows_1252(e.as_bytes()),
    })
}

/// Windows-1252 as the WHATWG spec defines it: the five undefined bytes map to the code point
/// of the same value.
fn windows_1252(bytes: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => HIGH[usize::from(b - 0x80)],
            _ => char::from(b),
        })
        .collect()
}

/// Reads CSV text with a header row and guesses the meaning of each column.
#[uniffi::export]
pub fn read_csv(text: String) -> Result<CsvTable, VaultError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut rows = parse(text, delimiter(text))?;
    if rows.is_empty() {
        return Err(invalid("The file is empty."));
    }
    let headers: Vec<String> = rows
        .remove(0)
        .into_iter()
        .map(|h| h.trim().into())
        .collect();
    for row in &mut rows {
        row.resize(headers.len(), String::new());
    }
    if crate::psono::is_psono(&headers) {
        return Ok(crate::psono::read(&headers, &rows));
    }
    let mapping = guess_mapping(&headers);
    Ok(CsvTable {
        headers,
        rows,
        mapping,
        warnings: vec![],
    })
}

/// Builds a `CsvTable` from records with named values (JSON and XML exports). A column is created
/// when a value first needs it, so empty ones never show up.
#[derive(Default)]
pub(crate) struct TableBuilder {
    headers: Vec<String>,
    mapping: Vec<ImportField>,
    rows: Vec<HashMap<usize, String>>,
    row: HashMap<usize, String>,
    warnings: Vec<String>,
}

impl TableBuilder {
    /// Puts `value` into column `name` of the current row; empty values are skipped. A column
    /// that is protected in any record stays protected for all.
    pub(crate) fn set(&mut self, name: &str, field: ImportField, value: &str) {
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
        if field == ImportField::ProtectedCustom && self.mapping[i] == ImportField::Custom {
            self.mapping[i] = field;
        }
        self.row.insert(i, value.into());
    }

    pub(crate) fn end_row(&mut self) {
        self.rows.push(std::mem::take(&mut self.row));
    }

    pub(crate) fn warn(&mut self, message: String) {
        self.warnings.push(message);
    }

    pub(crate) fn finish(self) -> CsvTable {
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
            warnings: self.warnings,
        }
    }
}

fn invalid(message: &str) -> VaultError {
    VaultError::InvalidOperation {
        message: message.into(),
    }
}

/// Comma, or semicolon or tab when the header line has more of those (European spreadsheets).
fn delimiter(text: &str) -> char {
    let header = text.lines().next().unwrap_or_default();
    [',', ';', '\t']
        .into_iter()
        .max_by_key(|d| (header.matches(*d).count(), *d == ','))
        .unwrap_or(',')
}

/// RFC 4180: quoted cells may hold delimiters, line breaks and doubled quotes. Blank lines are
/// skipped.
fn parse(text: &str, delimiter: char) -> Result<Vec<Vec<String>>, VaultError> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                _ => cell.push(c),
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() => quoted = true,
            '\r' if chars.peek() == Some(&'\n') => {}
            '\r' | '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c if c == delimiter => row.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    if quoted {
        return Err(invalid(
            "The file is not valid CSV: a quoted value is never closed.",
        ));
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|r| !(r.len() == 1 && r[0].trim().is_empty()));
    Ok(rows)
}

/// The header names of the known exports, lowercased without punctuation. Only the first column
/// per field is used; an `email` column is the username when there is no username column.
fn guess_mapping(headers: &[String]) -> Vec<ImportField> {
    use ImportField::*;
    let guess = |h: &str| match h {
        "title" | "name" => Title,
        "username" | "user" | "login" | "loginusername" => Username,
        "password" | "pass" | "loginpassword" => Password,
        "url" | "uri" | "website" | "loginuri" | "web" => Url,
        "notes" | "note" | "extra" | "comments" => Notes,
        "otpauth" | "totp" | "otp" | "logintotp" | "onetimepassword" => Otp,
        "group" | "folder" | "grouping" => Group,
        "tags" => Tags,
        _ => Ignore,
    };
    let keys: Vec<String> = headers
        .iter()
        .map(|h| {
            h.chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
                .to_ascii_lowercase()
        })
        .collect();
    let mut seen = HashSet::new();
    let mut mapping: Vec<ImportField> = keys
        .iter()
        .map(|k| match guess(k) {
            Ignore => Ignore,
            f if seen.insert(f) => f,
            _ => Ignore,
        })
        .collect();
    if !seen.contains(&Username) {
        if let Some(i) = keys.iter().position(|k| k == "email") {
            mapping[i] = Username;
        }
    }
    mapping
}

/// Creates group `group_name` in `parent` and an entry per row that has any mapped value.
pub(crate) fn import_rows(
    db: &mut Database,
    parent: GroupId,
    group_name: &str,
    table: &CsvTable,
) -> Result<ImportResult, VaultError> {
    if table.mapping.len() != table.headers.len() {
        return Err(invalid("Every column needs a mapping."));
    }
    if group_name.trim().is_empty() {
        return Err(invalid("The import needs a group name."));
    }
    let top = {
        let mut parent = db.group_mut(parent).ok_or_else(|| VaultError::NotFound {
            id: parent.uuid().to_string(),
        })?;
        let mut g = parent.add_group();
        g.name = group_name.trim().into();
        g.id()
    };
    let column = |f: ImportField| table.mapping.iter().position(|m| *m == f);
    let paths: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| column(ImportField::Group).map_or(vec![], |i| path(&row[i])))
        .collect();
    let skip = shared_root(&paths);
    let mut groups: HashMap<Vec<String>, GroupId> = HashMap::new();
    let mut entries = 0;

    for (row, path) in table.rows.iter().zip(&paths) {
        let value = |f: ImportField| column(f).map_or("", |i| row[i].trim());
        let mapped = table
            .mapping
            .iter()
            .zip(row)
            .any(|(m, v)| *m != ImportField::Ignore && !v.trim().is_empty());
        if !mapped {
            continue;
        }
        let (url, username) = (value(ImportField::Url), value(ImportField::Username));
        let title = [value(ImportField::Title), &host(url), username]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("Untitled")
            .to_string();

        let mut custom = Vec::new();
        for (i, header) in table.headers.iter().enumerate() {
            let protected = match table.mapping[i] {
                ImportField::Custom => false,
                ImportField::ProtectedCustom => true,
                _ => continue,
            };
            if !row[i].trim().is_empty() {
                push_custom(&mut custom, header, &row[i], protected);
            }
        }
        let otp = value(ImportField::Otp);
        if !otp.is_empty() {
            let input = match otp.strip_prefix("steam://") {
                Some(secret) => {
                    format!("otpauth://totp/Steam?secret={secret}&issuer=Steam&encoder=steam")
                }
                None => otp.to_string(),
            };
            match set_totp(vec![], input, title.clone(), username.into()) {
                Ok(fields) => custom.extend(fields),
                // kept as it was, so nothing is lost; the entry shows why there is no code
                Err(_) => push_custom(
                    &mut custom,
                    &table.headers[column(ImportField::Otp).expect("value came from it")],
                    otp,
                    true,
                ),
            }
        }
        let draft = EntryDraft {
            id: None,
            title,
            username: username.into(),
            password: column(ImportField::Password).map_or(String::new(), |i| row[i].clone()),
            url: url.into(),
            notes: column(ImportField::Notes).map_or(String::new(), |i| row[i].clone()),
            custom_fields: Some(custom),
            tags: None,
            extra_urls: None,
        };

        let target = group_for(db, top, &path[skip.min(path.len())..], &mut groups);
        let mut group = db.group_mut(target).expect("created above");
        let mut e = group.add_entry();
        set_fields(&mut e, &draft);
        e.tags = value(ImportField::Tags)
            .split([',', ';'])
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(String::from)
            .collect();
        e.times.last_modification = Some(Times::now());
        entries += 1;
    }
    Ok(ImportResult {
        group_id: top.uuid().to_string(),
        entries,
    })
}

fn path(s: &str) -> Vec<String> {
    s.split('/')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}

/// KeePassXC writes the root group's name in front of every path ("Root", "Root/Email"); that
/// level is dropped. Detected as: all paths start with the same name, one is only that name and
/// one goes deeper.
fn shared_root(paths: &[Vec<String>]) -> usize {
    let Some(first) = paths.iter().find_map(|p| p.first()) else {
        return 0;
    };
    let all = paths.iter().all(|p| p.first() == Some(first));
    let bare = paths.iter().any(|p| p.len() == 1);
    let deeper = paths.iter().any(|p| p.len() > 1);
    usize::from(all && bare && deeper)
}

/// The group at `path` below `top`, created on first use.
fn group_for(
    db: &mut Database,
    top: GroupId,
    path: &[String],
    groups: &mut HashMap<Vec<String>, GroupId>,
) -> GroupId {
    let mut current = top;
    for depth in 1..=path.len() {
        let key = path[..depth].to_vec();
        current = match groups.get(&key) {
            Some(id) => *id,
            None => {
                let mut parent = db.group_mut(current).expect("created before");
                let mut g = parent.add_group();
                g.name = path[depth - 1].clone();
                let id = g.id();
                groups.insert(key, id);
                id
            }
        };
    }
    current
}

/// Adds a custom field named after the column, made unique and kept off the standard names.
pub(crate) fn push_custom(
    custom: &mut Vec<CustomField>,
    header: &str,
    value: &str,
    protected: bool,
) {
    let base = match header.trim() {
        "" => "Field",
        h => h,
    };
    let taken = |k: &str| is_standard(k) || k == "otp" || custom.iter().any(|f| f.key == k);
    let mut key = base.to_string();
    let mut n = 2;
    while taken(&key) {
        key = format!("{base} {n}");
        n += 1;
    }
    custom.push(CustomField {
        key,
        value: value.to_string(),
        protected,
    });
}

/// "https://www.example.org:8443/login" -> "example.org"; "" if there is no host.
fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', ':', '?', '#']).next().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ImportField::*;

    fn table(csv: &str) -> CsvTable {
        read_csv(csv.into()).unwrap()
    }

    #[test]
    fn parses_quotes_line_breaks_and_crlf() {
        let t = table(
            "\u{feff}name,url,note\r\n\"A, B\",https://a.example,\"line 1\nline \"\"2\"\"\"\r\n\r\nC,,\r\n",
        );
        assert_eq!(t.headers, ["name", "url", "note"]);
        assert_eq!(
            t.rows,
            [
                vec!["A, B", "https://a.example", "line 1\nline \"2\""],
                vec!["C", "", ""]
            ]
        );
    }

    #[test]
    fn short_rows_are_padded_and_semicolons_detected() {
        let t = table("Title;Password\nonly-title\n");
        assert_eq!(t.rows, [vec!["only-title", ""]]);
        assert_eq!(t.mapping, [Title, Password]);
    }

    #[test]
    fn unclosed_quote_and_empty_file_are_errors() {
        assert!(read_csv("a,b\n\"x,y\n".into()).is_err());
        assert!(read_csv("\n\n".into()).is_err());
    }

    #[test]
    fn guesses_known_exports() {
        let m = |h: &str| table(&format!("{h}\n")).mapping;
        // Chrome / Edge
        assert_eq!(
            m("name,url,username,password,note"),
            [Title, Url, Username, Password, Notes]
        );
        // Firefox
        assert_eq!(
            m("url,username,password,httpRealm,formActionOrigin,guid,timeCreated,timeLastUsed,timePasswordChanged"),
            [Url, Username, Password, Ignore, Ignore, Ignore, Ignore, Ignore, Ignore]
        );
        // Safari
        assert_eq!(
            m("Title,URL,Username,Password,Notes,OTPAuth"),
            [Title, Url, Username, Password, Notes, Otp]
        );
        // Bitwarden
        assert_eq!(
            m("folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp"),
            [Group, Ignore, Ignore, Title, Notes, Ignore, Ignore, Url, Username, Password, Otp]
        );
        // 1Password
        assert_eq!(
            m("Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes"),
            [Title, Url, Username, Password, Otp, Ignore, Ignore, Tags, Notes]
        );
        // KeePassXC
        assert_eq!(
            m("\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\",\"Icon\",\"Last Modified\",\"Created\""),
            [Group, Title, Username, Password, Url, Notes, Otp, Ignore, Ignore, Ignore]
        );
        // email stands in for a missing username; a second title column is ignored
        assert_eq!(m("name,email,title"), [Title, Username, Ignore]);
    }

    #[test]
    fn host_and_shared_root() {
        assert_eq!(host("https://www.example.org:8443/login?x"), "example.org");
        assert_eq!(host("example.org/a"), "example.org");
        assert_eq!(host(""), "");
        let p = |s: &[&str]| s.iter().map(|x| path(x)).collect::<Vec<_>>();
        assert_eq!(
            shared_root(&p(&["Root", "Root/Email", "Root/Bank/Cards"])),
            1
        );
        assert_eq!(shared_root(&p(&["Work", "Work"])), 0);
        assert_eq!(shared_root(&p(&["Work/A", "Home/B"])), 0);
        assert_eq!(shared_root(&p(&["", ""])), 0);
    }

    #[test]
    fn custom_field_names_stay_unique_and_off_standard_names() {
        let mut c = Vec::new();
        push_custom(&mut c, "Password", "a", false);
        push_custom(&mut c, "Password", "b", true);
        push_custom(&mut c, " ", "c", false);
        let keys: Vec<_> = c.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys, ["Password 2", "Password 3", "Field"]);
        assert!(c[1].protected && !c[0].protected);
    }

    #[test]
    fn decodes_windows_1252() {
        assert_eq!(windows_1252(b"Caf\xE9 \x80 \x93x\x94"), "Café € “x”");
        assert_eq!(
            windows_1252(b"\x81\x8D\x8F\x90\x9D"),
            "\u{81}\u{8d}\u{8f}\u{90}\u{9d}"
        );
    }

    #[test]
    fn read_import_data_decodes_text() {
        let t = read_import_data(b"name,password\nCaf\xE9,p\n".to_vec()).unwrap();
        assert_eq!(t.rows, [vec!["Café", "p"]]);
        assert_eq!(t.mapping, [Title, Password]);
        let t = read_import_data("\u{feff}name,password\nx,p\n".as_bytes().to_vec()).unwrap();
        assert_eq!(t.rows, [vec!["x", "p"]]);
        assert!(read_import_data(crate::zip::archive(&[("a", b"x", false)])).is_err());
    }
}
