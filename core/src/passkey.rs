//! Passkeys stored the way KeePassXC and Strongbox store them: `KPEX_PASSKEY_*` custom fields,
//! one passkey per entry, the private key as PKCS#8 PEM. Read-only for now.

use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, LineEnding};

use crate::model::Passkey;

pub(crate) const RELYING_PARTY: &str = "KPEX_PASSKEY_RELYING_PARTY";
pub(crate) const USERNAME: &str = "KPEX_PASSKEY_USERNAME";
pub(crate) const CREDENTIAL_ID: &str = "KPEX_PASSKEY_CREDENTIAL_ID";
pub(crate) const USER_HANDLE: &str = "KPEX_PASSKEY_USER_HANDLE";
pub(crate) const PRIVATE_KEY_PEM: &str = "KPEX_PASSKEY_PRIVATE_KEY_PEM";

/// Passkey fields are shown as the entry's passkey, not as custom fields, and editing the custom
/// fields keeps them.
pub(crate) fn is_passkey_field(key: &str) -> bool {
    key.starts_with("KPEX_PASSKEY_")
}

/// The entry's passkey, if it has a private key. `get` reads a field of the entry.
pub(crate) fn passkey(get: impl Fn(&str) -> Option<String>) -> Option<Passkey> {
    let private_key = get(PRIVATE_KEY_PEM).filter(|k| !k.trim().is_empty())?;
    let field = |k| get(k).unwrap_or_default();
    Some(Passkey {
        relying_party: field(RELYING_PARTY),
        username: field(USERNAME),
        credential_id: field(CREDENTIAL_ID),
        user_handle: field(USER_HANDLE),
        public_key: public_key_pem(&private_key),
        private_key,
    })
}

/// The public key (SubjectPublicKeyInfo PEM) of a P-256 private key, the algorithm (ES256)
/// passkeys use in practice. `None` for other key types or a damaged key.
fn public_key_pem(private_key: &str) -> Option<String> {
    let key = p256::SecretKey::from_pkcs8_pem(private_key.trim()).ok()?;
    key.public_key().to_public_key_pem(LineEnding::LF).ok()
}

/// A P-256 private key as PKCS#8 DER (Bitwarden's `keyValue`), as the PEM stored in
/// `KPEX_PASSKEY_PRIVATE_KEY_PEM`. `None` if it is not a P-256 key.
pub(crate) fn pem_from_der(der: &[u8]) -> Option<String> {
    let key = p256::SecretKey::from_pkcs8_der(der).ok()?;
    Some(key.to_pkcs8_pem(LineEnding::LF).ok()?.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Synthetic test key (openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256).
    pub(crate) const PRIVATE: &str = "-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgzSN9gY+P1aSAnVdB
l5gm1X5G3NTQWOXcJS+x8mL+EtyhRANCAAT140js3buZu0cFAXzF/WfLG/jA5+il
iq6ytoTpgRU5yuUME46d3i4edGbfi2ZX/djWPAd1/z8/CyynI+VjYF6j
-----END PRIVATE KEY-----
";
    /// openssl pkey -pubout
    pub(crate) const PUBLIC: &str = "-----BEGIN PUBLIC KEY-----
MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE9eNI7N27mbtHBQF8xf1nyxv4wOfo
pYqusraE6YEVOcrlDBOOnd4uHnRm34tmV/3Y1jwHdf8/PwsspyPlY2Beow==
-----END PUBLIC KEY-----
";

    #[test]
    fn derives_the_public_key() {
        assert_eq!(public_key_pem(PRIVATE).as_deref(), Some(PUBLIC));
        assert_eq!(
            public_key_pem("-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"),
            None
        );
    }

    #[test]
    fn passkey_needs_a_private_key() {
        assert!(passkey(|k| (k == RELYING_PARTY).then(|| "example.com".into())).is_none());
        let p = passkey(|k| match k {
            RELYING_PARTY => Some("example.com".into()),
            PRIVATE_KEY_PEM => Some(PRIVATE.into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(p.relying_party, "example.com");
        assert_eq!(p.public_key.as_deref(), Some(PUBLIC));
    }
}
