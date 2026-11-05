//! SSH agent, KeeAgent-compatible: an entry holds the private key (OpenSSH format) as an
//! attachment and `KeeAgent.settings` (XML attachment) names it. The core answers agent protocol
//! messages (draft-miller-ssh-agent); the app only owns the socket and asks the user when a key
//! needs confirmation. Encrypted keys use the entry's password as passphrase, like KeeAgent.

use serde::Deserialize;
use signature::Signer;
use ssh_key::{
    private::{KeypairData, PrivateKey, RsaKeypair},
    HashAlg,
};

pub(crate) const SETTINGS_ATTACHMENT: &str = "KeeAgent.settings";

const FAILURE: u8 = 5;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
const RSA_SHA2_256: u32 = 2;
const RSA_SHA2_512: u32 = 4;

/// What the agent answers to one message.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SshAgentReply {
    /// The response message (without the 4-byte length prefix).
    Response { message: Vec<u8> },
    /// The key asks for confirmation. Ask the user, then send the same request again with
    /// `approved` set, or answer with `ssh_agent_failure()` if the user declines.
    Confirm { title: String, fingerprint: String },
}

/// A key the agent offers: an entry with usable `KeeAgent.settings`.
pub(crate) struct AgentKey {
    pub title: String,
    password: String,
    confirm: bool,
    key: PrivateKey,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Settings {
    allow_use_of_ssh_key: bool,
    use_confirm_constraint: bool,
    location: Location,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Location {
    attachment_name: String,
}

/// An entry's SSH key for the key list. No key material.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SshKeyInfo {
    pub entry_id: String,
    pub title: String,
    /// `ssh-ed25519`, `ecdsa-sha2-nistp256`, `ssh-rsa`, ...
    pub algorithm: String,
    /// `SHA256:...`
    pub fingerprint: String,
    /// One line for `authorized_keys`.
    pub public_key: String,
    /// The key has a passphrase (the entry's password).
    pub encrypted: bool,
    /// The agent offers it.
    pub allow_use: bool,
    /// Every use asks the user.
    pub confirm: bool,
}

/// The entry's key and its settings from `KeeAgent.settings` and the attachment it names.
fn read(attachment: impl Fn(&str) -> Option<Vec<u8>>) -> Option<(Settings, PrivateKey)> {
    let xml = String::from_utf8(attachment(SETTINGS_ATTACHMENT)?).ok()?;
    let settings: Settings = quick_xml::de::from_str(xml.trim_start_matches('\u{feff}')).ok()?;
    let key = PrivateKey::from_openssh(attachment(&settings.location.attachment_name)?).ok()?;
    Some((settings, key))
}

/// The key list row of an entry, `None` if it has no usable key.
pub(crate) fn info(
    entry_id: String,
    title: String,
    attachment: impl Fn(&str) -> Option<Vec<u8>>,
) -> Option<SshKeyInfo> {
    let (settings, key) = read(attachment)?;
    Some(SshKeyInfo {
        entry_id,
        title,
        algorithm: key.algorithm().as_str().to_string(),
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        public_key: key.public_key().to_openssh().ok()?,
        encrypted: key.is_encrypted(),
        allow_use: settings.allow_use_of_ssh_key,
        confirm: settings.use_confirm_constraint,
    })
}

/// What `add_ssh_key` stores: the attachment name for the key and the settings XML.
pub(crate) struct NewKey {
    pub name: &'static str,
    pub settings: Vec<u8>,
}

/// Checks `data` is an OpenSSH private key the agent can use with `password` as its passphrase.
/// The message is meant for the user.
pub(crate) fn validate(data: &[u8], password: &str, confirm: bool) -> Result<NewKey, String> {
    let key = PrivateKey::from_openssh(data).map_err(|_| {
        "This is not an OpenSSH private key. Choose the private key file (for example id_ed25519, not id_ed25519.pub). Keys in the old PEM format are not supported: ssh-keygen -p -f <copy of the key> rewrites one in the OpenSSH format."
            .to_string()
    })?;
    if key.is_encrypted() {
        if password.is_empty() {
            return Err("This key has a passphrase. Enter it as the entry's password first, the agent uses it to unlock the key.".into());
        }
        key.decrypt(password)
            .map_err(|_| "The entry's password is not this key's passphrase.".to_string())?;
    }
    let name = match key.algorithm() {
        ssh_key::Algorithm::Ed25519 => "id_ed25519",
        ssh_key::Algorithm::Ecdsa { .. } => "id_ecdsa",
        ssh_key::Algorithm::Rsa { .. } => "id_rsa",
        other => return Err(format!("The agent does not support {} keys.", other.as_str())),
    };
    Ok(NewKey { name, settings: settings_xml(name, true, confirm) })
}

/// KeeAgent's settings file for a key stored as the attachment `name`.
pub(crate) fn settings_xml(name: &str, allow_use: bool, confirm: bool) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\"?>\n<EntrySettings>\n  <AllowUseOfSshKey>{allow_use}</AllowUseOfSshKey>\n  \
         <AddAtDatabaseOpen>true</AddAtDatabaseOpen>\n  <RemoveAtDatabaseClose>true</RemoveAtDatabaseClose>\n  \
         <UseConfirmConstraint>{confirm}</UseConfirmConstraint>\n  <Location>\n    \
         <SelectedType>attachment</SelectedType>\n    <AttachmentName>{name}</AttachmentName>\n    \
         <SaveAttachmentToTempFile>false</SaveAttachmentToTempFile>\n  </Location>\n</EntrySettings>\n"
    )
    .into_bytes()
}

/// The attachment that holds the key, from the entry's settings.
pub(crate) fn key_attachment_name(settings: &[u8]) -> Option<String> {
    let xml = String::from_utf8(settings.to_vec()).ok()?;
    let s: Settings = quick_xml::de::from_str(xml.trim_start_matches('\u{feff}')).ok()?;
    Some(s.location.attachment_name).filter(|n| !n.is_empty())
}

impl AgentKey {
    /// The key of an entry from its settings XML and a way to read an attachment by name.
    /// `None` without usable settings, with use of the key not allowed, or without a parsable key.
    pub fn from_entry(
        title: String,
        password: String,
        attachment: impl Fn(&str) -> Option<Vec<u8>>,
    ) -> Option<Self> {
        let (settings, key) = read(attachment)?;
        settings.allow_use_of_ssh_key.then_some(())?;
        Some(Self { title, password, confirm: settings.use_confirm_constraint, key })
    }

    fn blob(&self) -> Vec<u8> {
        self.key.public_key().to_bytes().unwrap_or_default()
    }

    fn fingerprint(&self) -> String {
        self.key.fingerprint(HashAlg::Sha256).to_string()
    }

    /// SSH signature blob (algorithm name and signature). `flags` are the agent's: RSA keys sign
    /// with SHA-512 (4) or SHA-256 (2); without either (legacy SHA-1 `ssh-rsa`) there is no
    /// signature.
    fn sign(&self, data: &[u8], flags: u32) -> Option<Vec<u8>> {
        let key = if self.key.is_encrypted() {
            self.key.decrypt(&self.password).ok()?
        } else {
            self.key.clone()
        };
        let (algorithm, signature) = match key.key_data() {
            KeypairData::Rsa(rsa) => sign_rsa(rsa, data, flags)?,
            other => {
                let s = other.try_sign(data).ok()?;
                (s.algorithm().as_str().to_string(), s.as_bytes().to_vec())
            }
        };
        let mut out = Vec::new();
        put(&mut out, algorithm.as_bytes());
        put(&mut out, &signature);
        Some(out)
    }
}

/// RSA PKCS#1 v1.5 with the hash the client asked for. The `ssh-key` crate cannot do this: it
/// builds the RSA key with `p` twice instead of `p` and `q` (0.6.7), so its signing always fails.
fn sign_rsa(key: &RsaKeypair, data: &[u8], flags: u32) -> Option<(String, Vec<u8>)> {
    use rsa::{
        pkcs1v15::SigningKey,
        sha2::{Sha256, Sha512},
        signature::{SignatureEncoding, Signer},
        BigUint, RsaPrivateKey,
    };
    let n = |m: &ssh_key::Mpint| m.as_positive_bytes().map(BigUint::from_bytes_be);
    let private = RsaPrivateKey::from_components(
        n(&key.public.n)?,
        n(&key.public.e)?,
        n(&key.private.d)?,
        vec![n(&key.private.p)?, n(&key.private.q)?],
    )
    .ok()?;
    if flags & RSA_SHA2_512 != 0 {
        let s = SigningKey::<Sha512>::new(private).try_sign(data).ok()?;
        Some(("rsa-sha2-512".into(), s.to_vec()))
    } else if flags & RSA_SHA2_256 != 0 {
        let s = SigningKey::<Sha256>::new(private).try_sign(data).ok()?;
        Some(("rsa-sha2-256".into(), s.to_vec()))
    } else {
        None
    }
}

pub(crate) fn failure() -> Vec<u8> {
    vec![FAILURE]
}

/// Handles one agent message. `approved`: the user confirmed this request.
pub(crate) fn handle(keys: &[AgentKey], request: &[u8], approved: bool) -> SshAgentReply {
    let respond = |message| SshAgentReply::Response { message };
    match request.split_first() {
        Some((&REQUEST_IDENTITIES, _)) => {
            let mut out = vec![IDENTITIES_ANSWER];
            out.extend((keys.len() as u32).to_be_bytes());
            for k in keys {
                put(&mut out, &k.blob());
                put(&mut out, k.title.as_bytes());
            }
            respond(out)
        }
        Some((&SIGN_REQUEST, body)) => {
            let Some((blob, data, flags)) = parse_sign(body) else {
                return respond(failure());
            };
            let Some(key) = keys.iter().find(|k| k.blob() == blob) else {
                return respond(failure());
            };
            if key.confirm && !approved {
                return SshAgentReply::Confirm {
                    title: key.title.clone(),
                    fingerprint: key.fingerprint(),
                };
            }
            respond(match key.sign(data, flags) {
                Some(signature) => {
                    let mut out = vec![SIGN_RESPONSE];
                    put(&mut out, &signature);
                    out
                }
                None => failure(),
            })
        }
        _ => respond(failure()),
    }
}

/// Key blob, data and flags of a sign request.
fn parse_sign(body: &[u8]) -> Option<(&[u8], &[u8], u32)> {
    let (blob, rest) = take(body)?;
    let (data, rest) = take(rest)?;
    Some((blob, data, u32::from_be_bytes(rest.get(..4)?.try_into().ok()?)))
}

/// A length-prefixed string and what follows it.
fn take(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let len = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let end = 4usize.checked_add(len)?;
    Some((bytes.get(4..end)?, bytes.get(end..)?))
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_be_bytes());
    out.extend(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use signature::Verifier;
    use ssh_key::{PublicKey, Signature};

    const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ssh");

    fn settings(name: &str, allow: bool, confirm: bool) -> Vec<u8> {
        format!(
            "<?xml version=\"1.0\"?><EntrySettings><AllowUseOfSshKey>{allow}</AllowUseOfSshKey>\
             <UseConfirmConstraint>{confirm}</UseConfirmConstraint><Location>\
             <SelectedType>attachment</SelectedType><AttachmentName>{name}</AttachmentName>\
             </Location></EntrySettings>"
        )
        .into_bytes()
    }

    fn key(name: &str, password: &str, allow: bool, confirm: bool) -> Option<AgentKey> {
        let file = std::fs::read(format!("{DIR}/{name}")).unwrap();
        AgentKey::from_entry("host".into(), password.into(), |n| match n {
            SETTINGS_ATTACHMENT => Some(settings(name, allow, confirm)),
            n if n == name => Some(file.clone()),
            _ => None,
        })
    }

    fn sign_request(k: &AgentKey, data: &[u8]) -> Vec<u8> {
        sign_request_flags(k, data, RSA_SHA2_512)
    }

    fn sign_request_flags(k: &AgentKey, data: &[u8], flags: u32) -> Vec<u8> {
        let mut m = vec![SIGN_REQUEST];
        put(&mut m, &k.blob());
        put(&mut m, data);
        m.extend(flags.to_be_bytes());
        m
    }

    fn message(r: SshAgentReply) -> Vec<u8> {
        match r {
            SshAgentReply::Response { message } => message,
            other => panic!("expected a response, got {other:?}"),
        }
    }

    #[test]
    fn lists_identities() {
        let k = key("ed25519", "", true, false).unwrap();
        let m = message(handle(std::slice::from_ref(&k), &[REQUEST_IDENTITIES], false));
        assert_eq!(m[0], IDENTITIES_ANSWER);
        assert_eq!(u32::from_be_bytes(m[1..5].try_into().unwrap()), 1);
        let (blob, rest) = take(&m[5..]).unwrap();
        assert_eq!(blob, k.blob());
        assert_eq!(take(rest).unwrap().0, b"host");
    }

    #[test]
    fn signatures_verify_for_every_key_type() {
        for (name, password) in
            [("ed25519", ""), ("ed25519_enc", "hunter2"), ("ecdsa", ""), ("rsa", "")]
        {
            let k = key(name, password, true, false).unwrap();
            let m = message(handle(std::slice::from_ref(&k), &sign_request(&k, b"payload"), false));
            assert_eq!(m[0], SIGN_RESPONSE, "{name}");
            let (blob, _) = take(&m[1..]).unwrap();
            let (algorithm, rest) = take(blob).unwrap();
            let (data, _) = take(rest).unwrap();
            let public = std::fs::read_to_string(format!("{DIR}/{name}.pub")).unwrap();
            let public = PublicKey::from_openssh(&public).unwrap();
            let signature = Signature::new(
                std::str::from_utf8(algorithm).unwrap().parse().unwrap(),
                data.to_vec(),
            )
            .unwrap();
            public.key_data().verify(b"payload", &signature).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }

    #[test]
    fn rsa_honours_the_requested_hash() {
        let k = key("rsa", "", true, false).unwrap();
        let algorithm = |flags| {
            let m = message(handle(std::slice::from_ref(&k), &sign_request_flags(&k, b"x", flags), false));
            (m[0] == SIGN_RESPONSE).then(|| take(take(&m[1..]).unwrap().0).unwrap().0.to_vec())
        };
        assert_eq!(algorithm(RSA_SHA2_256).unwrap(), b"rsa-sha2-256");
        assert_eq!(algorithm(RSA_SHA2_512).unwrap(), b"rsa-sha2-512");
        assert_eq!(algorithm(0), None); // legacy SHA-1 ssh-rsa is not offered
    }

    #[test]
    fn wrong_passphrase_fails_to_sign() {
        let k = key("ed25519_enc", "nope", true, false).unwrap();
        let m = message(handle(std::slice::from_ref(&k), &sign_request(&k, b"x"), false));
        assert_eq!(m, failure());
    }

    #[test]
    fn disallowed_or_missing_settings_offer_no_key() {
        assert!(key("ed25519", "", false, false).is_none());
        let file = std::fs::read(format!("{DIR}/ed25519")).unwrap();
        assert!(AgentKey::from_entry("t".into(), String::new(), |n| {
            (n == "ed25519").then(|| file.clone())
        })
        .is_none());
    }

    #[test]
    fn confirm_constraint_asks_before_signing() {
        let k = key("ed25519", "", true, true).unwrap();
        let request = sign_request(&k, b"x");
        match handle(std::slice::from_ref(&k), &request, false) {
            SshAgentReply::Confirm { title, fingerprint } => {
                assert_eq!(title, "host");
                assert!(fingerprint.starts_with("SHA256:"));
            }
            other => panic!("expected confirm, got {other:?}"),
        }
        assert_eq!(message(handle(std::slice::from_ref(&k), &request, true))[0], SIGN_RESPONSE);
    }

    #[test]
    fn unknown_key_and_garbage_fail() {
        let k = key("ed25519", "", true, false).unwrap();
        let other = key("ecdsa", "", true, false).unwrap();
        for request in [sign_request(&other, b"x"), vec![SIGN_REQUEST, 0, 0], vec![], vec![99]] {
            assert_eq!(message(handle(std::slice::from_ref(&k), &request, true)), failure());
        }
    }
}
