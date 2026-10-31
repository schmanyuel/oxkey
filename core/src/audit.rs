//! Password audit: weak and reused passwords, and the pieces of the Have I Been Pwned range check
//! that need no network (hashing and reading the answer; the request itself is the app's).

use std::collections::HashMap;

use sha1::{Digest, Sha1};

use crate::model::EntrySummary;

#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct AuditReport {
    /// Passwords an attacker guesses quickly (zxcvbn score below 3), in tree order.
    pub weak: Vec<EntrySummary>,
    /// Entries that share one password, one group per password, in tree order.
    pub reused: Vec<ReusedGroup>,
}

#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct ReusedGroup {
    pub entries: Vec<EntrySummary>,
}

/// One entry's password for the range check: only `prefix` is sent to the service, `suffix` stays
/// here and is looked for in the answer (k-anonymity). Both are uppercase hex of the SHA-1.
#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct BreachProbe {
    pub entry_id: String,
    pub prefix: String,
    pub suffix: String,
}

/// An entry with its password, collected under the vault lock and analysed after releasing it.
pub(crate) struct Credential {
    pub entry: EntrySummary,
    pub password: String,
}

pub(crate) fn audit(credentials: Vec<Credential>) -> AuditReport {
    let mut weak = Vec::new();
    let mut reused: Vec<ReusedGroup> = Vec::new();
    let mut group_of: HashMap<String, usize> = HashMap::new();
    for Credential { entry, password } in credentials {
        if password.is_empty() {
            continue;
        }
        if zxcvbn::zxcvbn(&password, &[&entry.title, &entry.username]).score() < zxcvbn::Score::Three
        {
            weak.push(entry.clone());
        }
        match group_of.get(&password) {
            Some(&i) => reused[i].entries.push(entry),
            None => {
                group_of.insert(password, reused.len());
                reused.push(ReusedGroup { entries: vec![entry] });
            }
        }
    }
    reused.retain(|g| g.entries.len() > 1);
    AuditReport { weak, reused }
}

pub(crate) fn probes(credentials: Vec<Credential>) -> Vec<BreachProbe> {
    credentials
        .into_iter()
        .filter(|c| !c.password.is_empty())
        .map(|c| {
            let hash: String = Sha1::digest(c.password.as_bytes())
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect();
            BreachProbe {
                entry_id: c.entry.id,
                prefix: hash[..5].to_string(),
                suffix: hash[5..].to_string(),
            }
        })
        .collect()
}

/// How often the service has seen the password: the count behind `suffix` in a range answer
/// (`SUFFIX:COUNT` per line), 0 if it is not listed. Padding lines carry a count of 0.
#[uniffi::export]
pub fn breach_count(range_response: String, suffix: String) -> u64 {
    range_response
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(s, _)| s.trim().eq_ignore_ascii_case(&suffix))
        .and_then(|(_, n)| n.trim().parse().ok())
        .unwrap_or(0)
}
