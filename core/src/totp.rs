//! TOTP codes (RFC 6238) from an entry's custom fields. Reads the three formats KeePass clients
//! write: KeePassXC's `otp` field (an `otpauth://totp/` URI), KeePass 2.47+ `TimeOtp-*` fields,
//! and the older `TOTP Seed` / `TOTP Settings` pair. A pure function: no vault lock involved.

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};

use crate::{error::VaultError, model::CustomField};

#[derive(Debug, Clone, PartialEq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct TotpCode {
    pub code: String,
    pub period: u32,
    /// Seconds until the next code, 1..=period.
    pub remaining: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

#[derive(Debug, PartialEq)]
struct Config {
    secret: Vec<u8>,
    algorithm: Algorithm,
    digits: u32,
    period: u64,
    /// Steam Guard: five characters from `STEAM_CHARS` instead of digits.
    steam: bool,
}

const STEAM_CHARS: &[u8] = b"23456789BCDFGHJKMNPQRTVWXY";

/// The current code for `fields`, or `None` if the entry has no TOTP. Fails on TOTP settings
/// that are present but unusable (bad secret, unknown algorithm, ...).
#[uniffi::export]
pub fn totp(fields: Vec<CustomField>, unix_time: u64) -> Result<Option<TotpCode>, VaultError> {
    let Some(c) = config(&fields)? else {
        return Ok(None);
    };
    let counter = (unix_time / c.period).to_be_bytes();
    let mac = match c.algorithm {
        Algorithm::Sha1 => hmac::<Hmac<Sha1>>(&c.secret, &counter),
        Algorithm::Sha256 => hmac::<Hmac<Sha256>>(&c.secret, &counter),
        Algorithm::Sha512 => hmac::<Hmac<Sha512>>(&c.secret, &counter),
    };
    // dynamic truncation, RFC 4226 section 5.3
    let offset = (mac[mac.len() - 1] & 0x0f) as usize;
    let bin = u32::from_be_bytes(mac[offset..offset + 4].try_into().unwrap()) & 0x7fff_ffff;
    let code = if c.steam {
        let mut rest = bin as usize;
        (0..5)
            .map(|_| {
                let ch = STEAM_CHARS[rest % STEAM_CHARS.len()] as char;
                rest /= STEAM_CHARS.len();
                ch
            })
            .collect()
    } else {
        let code = u64::from(bin) % 10u64.pow(c.digits);
        format!("{code:0width$}", width = c.digits as usize)
    };
    Ok(Some(TotpCode {
        code,
        period: c.period as u32,
        remaining: (c.period - unix_time % c.period) as u32,
    }))
}

/// Field names of all three TOTP formats (plus KeePass's Base64 secret, which `totp` does not
/// read). Setting up TOTP replaces all of them, so no stale settings stay behind.
const TOTP_KEYS: [&str; 10] = [
    "otp",
    "TimeOtp-Secret",
    "TimeOtp-Secret-Hex",
    "TimeOtp-Secret-Base32",
    "TimeOtp-Secret-Base64",
    "TimeOtp-Algorithm",
    "TimeOtp-Length",
    "TimeOtp-Period",
    "TOTP Seed",
    "TOTP Settings",
];

/// The field holds TOTP settings. The UI shows those as the one-time code, not as custom fields.
#[uniffi::export]
pub fn is_totp_field(key: String) -> bool {
    TOTP_KEYS.contains(&key.as_str())
}

/// `fields` with TOTP set up from `input`: an `otpauth://totp/` URI (from a QR code) or a Base32
/// secret key, stored as KeePassXC's protected `otp` field. A secret key becomes a URI with
/// SHA-1, 6 digits and 30 s, labelled `issuer:account`. Fields of the other TOTP formats are
/// removed; an empty `input` only removes. Fails if `input` does not give a usable code.
#[uniffi::export]
pub fn set_totp(
    fields: Vec<CustomField>,
    input: String,
    issuer: String,
    account: String,
) -> Result<Vec<CustomField>, VaultError> {
    let input = input.trim();
    let mut out: Vec<CustomField> = fields
        .into_iter()
        .filter(|f| !TOTP_KEYS.contains(&f.key.as_str()))
        .collect();
    if input.is_empty() {
        return Ok(out);
    }
    let uri = if input.starts_with("otpauth://") {
        input.to_string()
    } else {
        let secret: String = input
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '='))
            .collect::<String>()
            .to_ascii_uppercase();
        let label = match (issuer.is_empty(), account.is_empty()) {
            (_, true) => issuer.clone(),
            (true, false) => account,
            (false, false) => format!("{issuer}:{account}"),
        };
        format!(
            "otpauth://totp/{}?secret={secret}&period=30&digits=6&issuer={}",
            percent_encode(&label),
            percent_encode(&issuer)
        )
    };
    let otp = CustomField {
        key: "otp".into(),
        value: uri,
        protected: true,
    };
    // the same checks as showing a code
    config(std::slice::from_ref(&otp))?;
    out.push(otp);
    Ok(out)
}

/// Escapes everything but RFC 3986 unreserved characters.
pub(crate) fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn hmac<M: Mac + KeyInit>(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut m = <M as KeyInit>::new_from_slice(key).expect("HMAC takes keys of any length");
    m.update(msg);
    m.finalize().into_bytes().to_vec()
}

pub(crate) fn has_totp(fields: &[CustomField]) -> bool {
    matches!(config(fields), Ok(Some(_)))
}

fn config(fields: &[CustomField]) -> Result<Option<Config>, VaultError> {
    let get = |k: &str| {
        fields
            .iter()
            .find(|f| f.key == k)
            .map(|f| f.value.trim())
            .filter(|v| !v.is_empty())
    };
    let c = if let Some(uri) = get("otp") {
        from_uri(uri)?
    } else if let Some(secret) = get("TimeOtp-Secret-Base32")
        .map(base32)
        .or_else(|| get("TimeOtp-Secret-Hex").map(hex))
        .or_else(|| get("TimeOtp-Secret").map(|s| Ok(s.as_bytes().to_vec())))
    {
        Config {
            secret: secret?,
            algorithm: match get("TimeOtp-Algorithm") {
                None | Some("HMAC-SHA-1") => Algorithm::Sha1,
                Some("HMAC-SHA-256") => Algorithm::Sha256,
                Some("HMAC-SHA-512") => Algorithm::Sha512,
                Some(other) => return Err(bad(&format!("unknown algorithm {other}"))),
            },
            digits: number(get("TimeOtp-Length"), 6)?,
            period: number(get("TimeOtp-Period"), 30)?.into(),
            steam: false,
        }
    } else if let Some(seed) = get("TOTP Seed") {
        // "TOTP Settings" is "period;digits", where digits "S" means Steam
        let settings = get("TOTP Settings").unwrap_or("30;6");
        let (period, digits) = settings.split_once(';').unwrap_or((settings, "6"));
        let steam = digits == "S";
        Config {
            secret: base32(seed)?,
            algorithm: Algorithm::Sha1,
            digits: if steam { 5 } else { number(Some(digits), 6)? },
            period: number(Some(period), 30)?.into(),
            steam,
        }
    } else {
        return Ok(None);
    };
    if c.secret.is_empty() {
        return Err(bad("the secret is empty"));
    }
    if !(1..=10).contains(&c.digits) || c.period == 0 {
        return Err(bad("digits must be 1 to 10 and the period above 0"));
    }
    Ok(Some(c))
}

/// `otpauth://totp/Label?secret=...&algorithm=SHA256&digits=8&period=60`
fn from_uri(uri: &str) -> Result<Config, VaultError> {
    let rest = uri
        .strip_prefix("otpauth://totp/")
        .ok_or_else(|| bad("only otpauth://totp/ URIs are supported"))?;
    let query = rest.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut secret = None;
    let mut c = Config {
        secret: Vec::new(),
        algorithm: Algorithm::Sha1,
        digits: 6,
        period: 30,
        steam: false,
    };
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = percent_decode(v);
        match k.to_ascii_lowercase().as_str() {
            "secret" => secret = Some(base32(&v)?),
            "algorithm" => {
                c.algorithm = match v.to_ascii_uppercase().as_str() {
                    "SHA1" => Algorithm::Sha1,
                    "SHA256" => Algorithm::Sha256,
                    "SHA512" => Algorithm::Sha512,
                    _ => return Err(bad(&format!("unknown algorithm {v}"))),
                }
            }
            "digits" => c.digits = number(Some(&v), 6)?,
            "period" => c.period = number(Some(&v), 30)?.into(),
            "encoder" => c.steam = v.eq_ignore_ascii_case("steam"),
            _ => {}
        }
    }
    c.secret = secret.ok_or_else(|| bad("the URI has no secret"))?;
    Ok(c)
}

fn number(v: Option<&str>, default: u32) -> Result<u32, VaultError> {
    v.map_or(Ok(default), |v| {
        v.parse().map_err(|_| bad(&format!("{v} is not a number")))
    })
}

/// RFC 4648 Base32, case-insensitive; spaces, dashes and `=` padding are ignored.
fn base32(s: &str) -> Result<Vec<u8>, VaultError> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u64, 0u32);
    for c in s.chars().filter(|c| !matches!(c, ' ' | '-' | '=')) {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u64 - 'A' as u64,
            c @ '2'..='7' => c as u64 - '2' as u64 + 26,
            _ => return Err(bad("the secret is not valid Base32")),
        };
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

fn hex(s: &str) -> Result<Vec<u8>, VaultError> {
    let s: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !s.len().is_multiple_of(2) {
        return Err(bad("the secret is not valid hex"));
    }
    s.chunks(2)
        .map(|p| {
            u8::from_str_radix(&p.iter().collect::<String>(), 16)
                .map_err(|_| bad("the secret is not valid hex"))
        })
        .collect()
}

/// `%XX` escapes as in URI query values; anything malformed is kept as is.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let escaped = (b[i] == b'%' && i + 2 < b.len())
            .then(|| std::str::from_utf8(&b[i + 1..i + 3]).ok())
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match escaped {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn bad(message: &str) -> VaultError {
    VaultError::InvalidOperation {
        message: format!("invalid TOTP settings: {message}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(key: &str, value: &str) -> CustomField {
        CustomField {
            key: key.into(),
            value: value.into(),
            protected: true,
        }
    }

    fn code(fields: Vec<CustomField>, t: u64) -> String {
        totp(fields, t).unwrap().unwrap().code
    }

    // RFC 6238 appendix B: ASCII "12345678901234567890", repeated to 32/64 bytes for SHA-256/512
    const SHA1_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    const SHA256_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA";
    const SHA512_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA";

    #[test]
    fn rfc6238_vectors_via_otp_uri() {
        let uri = |secret: &str, alg: &str| {
            vec![field(
                "otp",
                &format!(
                    "otpauth://totp/Ex:alice?secret={secret}&algorithm={alg}&digits=8&period=30"
                ),
            )]
        };
        for (t, sha1, sha256, sha512) in [
            (59, "94287082", "46119246", "90693936"),
            (1111111109, "07081804", "68084774", "25091201"),
            (1234567890, "89005924", "91819424", "93441116"),
            (20000000000, "65353130", "77737706", "47863826"),
        ] {
            assert_eq!(code(uri(SHA1_SECRET, "SHA1"), t), sha1);
            assert_eq!(code(uri(SHA256_SECRET, "SHA256"), t), sha256);
            assert_eq!(code(uri(SHA512_SECRET, "SHA512"), t), sha512);
        }
    }

    #[test]
    fn uri_defaults_padding_and_remaining() {
        // lowercase, padded with %3D, no algorithm/digits/period: SHA-1, 6 digits, 30 s
        let f = vec![field(
            "otp",
            &format!(
                "otpauth://totp/x?secret={}%3D%3D",
                SHA1_SECRET.to_lowercase()
            ),
        )];
        let c = totp(f, 59).unwrap().unwrap();
        assert_eq!(
            c,
            TotpCode {
                code: "287082".into(),
                period: 30,
                remaining: 1
            }
        );
        let f = vec![field(
            "otp",
            &format!("otpauth://totp/x?secret={SHA1_SECRET}"),
        )];
        assert_eq!(totp(f, 60).unwrap().unwrap().remaining, 30);
    }

    #[test]
    fn keepass_timeotp_fields() {
        let f = vec![
            field("TimeOtp-Secret-Base32", SHA256_SECRET),
            field("TimeOtp-Algorithm", "HMAC-SHA-256"),
            field("TimeOtp-Length", "8"),
        ];
        assert_eq!(code(f, 59), "46119246");
        let f = vec![field("TimeOtp-Secret", "12345678901234567890")];
        assert_eq!(code(f, 59), "287082");
        let f = vec![field(
            "TimeOtp-Secret-Hex",
            "3132333435363738393031323334353637383930",
        )];
        assert_eq!(code(f, 59), "287082");
    }

    #[test]
    fn legacy_seed_and_settings() {
        let f = vec![
            field("TOTP Seed", SHA1_SECRET),
            field("TOTP Settings", "30;8"),
        ];
        assert_eq!(code(f, 59), "94287082");
    }

    /// Vectors from KeePassXC's tests (tests/TestTotp.cpp), taken there from the Steam app.
    #[test]
    fn steam_codes() {
        const SECRET: &str = "63BEDWCQZKTQWPESARIERL5DTTQFCJTK";
        let uri = vec![field(
            "otp",
            &format!("otpauth://totp/Steam:x?secret={SECRET}&period=30&digits=5&issuer=Steam&encoder=steam"),
        )];
        let legacy = vec![field("TOTP Seed", SECRET), field("TOTP Settings", "30;S")];
        for f in [uri, legacy] {
            assert_eq!(code(f.clone(), 1511200518), "FR8RV");
            assert_eq!(code(f, 1511200714), "9P3VP");
        }
    }

    #[test]
    fn totp_fields_are_recognized() {
        assert!(is_totp_field("otp".into()));
        assert!(is_totp_field("TimeOtp-Secret-Base32".into()));
        assert!(is_totp_field("TOTP Seed".into()));
        assert!(!is_totp_field("PIN".into()));
        assert!(!is_totp_field("OTP".into()));
    }

    #[test]
    fn set_totp_from_secret_or_uri_replaces_old_formats() {
        let keys = |f: &[CustomField]| f.iter().map(|f| f.key.clone()).collect::<Vec<_>>();
        let old = vec![
            field("PIN", "4242"),
            field("TimeOtp-Secret-Base32", SHA1_SECRET),
            field("TOTP Seed", SHA1_SECRET),
        ];
        // secret key with spaces, lowercase; label and issuer escaped
        let f = set_totp(
            old.clone(),
            " gezd gnbv gy3t qojq gezd gnbv gy3t qojq ".into(),
            "Ex Co".into(),
            "ä@x".into(),
        )
        .unwrap();
        assert_eq!(keys(&f), ["PIN", "otp"]);
        assert_eq!(
            f[1].value,
            format!("otpauth://totp/Ex%20Co%3A%C3%A4%40x?secret={SHA1_SECRET}&period=30&digits=6&issuer=Ex%20Co")
        );
        assert!(f[1].protected);
        assert_eq!(code(f, 59), "287082");

        // a URI is kept as is
        let uri = format!("otpauth://totp/x?secret={SHA1_SECRET}&digits=8");
        let f = set_totp(old.clone(), uri.clone(), "".into(), "".into()).unwrap();
        assert_eq!(f[1].value, uri);
        assert_eq!(code(f, 59), "94287082");

        // empty input removes TOTP; bad input fails
        assert_eq!(
            keys(&set_totp(old.clone(), " ".into(), "".into(), "".into()).unwrap()),
            ["PIN"]
        );
        for bad in ["not base32!", "otpauth://hotp/x?secret=GEZA", "==="] {
            assert!(
                set_totp(old.clone(), bad.into(), "".into(), "".into()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn no_totp_and_bad_settings() {
        assert_eq!(totp(vec![field("PIN", "4242")], 59).unwrap(), None);
        assert_eq!(totp(vec![field("otp", "  ")], 59).unwrap(), None);
        for bad in [
            "otpauth://hotp/x?secret=GEZA&counter=1",
            "otpauth://totp/x?secret=not+base32!",
            "otpauth://totp/x?digits=6",
            "otpauth://totp/x?secret=GEZA&period=0",
            "otpauth://totp/x?secret=GEZA&digits=%E2%82",
        ] {
            assert!(totp(vec![field("otp", bad)], 59).is_err(), "{bad}");
        }
        assert_eq!(percent_decode("%4"), "%4");
        assert_eq!(percent_decode("ü%2"), "ü%2");
    }
}
