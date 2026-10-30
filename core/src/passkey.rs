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

/// WebAuthn assertion for `client_data_hash`: the authenticator data (RP ID hash, flags, sign
/// count 0 like KeePassXC) and the ES256 signature (ASN.1 DER) over authenticator data followed
/// by the hash. `None` if the key is not P-256.
pub(crate) fn sign_assertion(
    private_key: &str,
    rp_id: &str,
    client_data_hash: &[u8],
    user_verified: bool,
) -> Option<(Vec<u8>, Vec<u8>)> {
    use p256::ecdsa::{signature::Signer, Signature, SigningKey};
    use sha2::{Digest, Sha256};

    let key = SigningKey::from(p256::SecretKey::from_pkcs8_pem(private_key.trim()).ok()?);
    let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
    data.push(0x01 | if user_verified { 0x04 } else { 0 }); // UP, UV
    data.extend_from_slice(&[0; 4]); // sign count
    let mut signed = data.clone();
    signed.extend_from_slice(client_data_hash);
    let signature: Signature = key.sign(&signed);
    Some((data, signature.to_der().as_bytes().to_vec()))
}

/// A fresh passkey and what WebAuthn registration returns for it.
pub(crate) struct NewPasskey {
    /// base64url
    pub credential_id: String,
    pub private_key_pem: String,
    /// SubjectPublicKeyInfo DER
    pub public_key: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    /// CBOR, attestation format `none`
    pub attestation_object: Vec<u8>,
}

/// Creates a P-256 passkey for `rp_id` (ES256, no attestation, AAGUID zero, sign count 0).
/// `None` if the system has no randomness.
pub(crate) fn new_passkey(rp_id: &str, user_verified: bool) -> Option<NewPasskey> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use p256::pkcs8::EncodePublicKey;
    use sha2::{Digest, Sha256};

    let mut seed = [0u8; 32];
    let key = loop {
        getrandom::fill(&mut seed).ok()?;
        if let Ok(key) = p256::SecretKey::from_slice(&seed) {
            break key;
        }
    };
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).ok()?;
    let spki = key.public_key().to_public_key_der().ok()?.as_bytes().to_vec();
    let point = &spki[spki.len() - 64..]; // 0x04 || x || y: the last 64 bytes are x || y

    // COSE_Key: {1: 2 (EC2), 3: -7 (ES256), -1: 1 (P-256), -2: x, -3: y}
    let mut cose = vec![0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20];
    cose.extend_from_slice(&point[..32]);
    cose.extend_from_slice(&[0x22, 0x58, 0x20]);
    cose.extend_from_slice(&point[32..]);

    let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
    data.push(0x01 | 0x40 | if user_verified { 0x04 } else { 0 }); // UP, AT, UV
    data.extend_from_slice(&[0; 4]); // sign count
    data.extend_from_slice(&[0; 16]); // AAGUID
    data.extend_from_slice(&(id.len() as u16).to_be_bytes());
    data.extend_from_slice(&id);
    data.extend_from_slice(&cose);

    // {"fmt": "none", "attStmt": {}, "authData": bytes}; authData is 148 bytes (one length byte)
    let mut attestation = vec![0xa3, 0x63];
    attestation.extend_from_slice(b"fmt\x64none\x67attStmt\xa0\x68authData");
    attestation.extend_from_slice(&[0x58, data.len() as u8]);
    attestation.extend_from_slice(&data);

    Some(NewPasskey {
        credential_id: URL_SAFE_NO_PAD.encode(id),
        private_key_pem: key.to_pkcs8_pem(LineEnding::LF).ok()?.to_string(),
        public_key: spki,
        authenticator_data: data,
        attestation_object: attestation,
    })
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
    fn assertion_verifies_against_the_public_key() {
        use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
        use p256::pkcs8::DecodePublicKey;
        use sha2::{Digest, Sha256};

        let hash = [7u8; 32];
        let (data, sig) = sign_assertion(PRIVATE, "example.com", &hash, true).unwrap();
        assert_eq!(data[..32], Sha256::digest(b"example.com")[..]);
        assert_eq!(data[32], 0x05);
        assert_eq!(data[33..], [0; 4]);
        let key = VerifyingKey::from_public_key_pem(PUBLIC).unwrap();
        let signed = [data.as_slice(), &hash].concat();
        key.verify(&signed, &Signature::from_der(&sig).unwrap())
            .unwrap();
        assert_eq!(
            sign_assertion(PRIVATE, "example.com", &hash, false)
                .unwrap()
                .0[32],
            0x01
        );
        assert!(sign_assertion("junk", "example.com", &hash, true).is_none());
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
