//! Password and passphrase generator. Randomness comes from the OS (`getrandom`), and every
//! character or word is picked uniformly (rejection sampling, no modulo bias).

use crate::error::VaultError;

const LOWERCASE: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPERCASE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
/// No quotes, backslash or space: those break too many sign-up forms.
const SYMBOLS: &str = "!#$%&()*+,-./:;<=>?@[]^_{|}~";
/// Characters that are easy to confuse when read or typed by hand.
const AMBIGUOUS: &str = "Il1|O0o";
/// EFF large wordlist (CC BY 3.0, https://www.eff.org/dice): 7776 lines "11111\tabacus".
const WORDLIST: &str = include_str!("eff_large_wordlist.txt");

#[derive(Debug, Clone, uniffi::Record)]
pub struct PasswordOptions {
    pub length: u32,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
    pub exclude_ambiguous: bool,
}

#[derive(Debug, Clone, uniffi::Record, serde::Serialize)]
pub struct GeneratedPassword {
    pub password: String,
    /// Strength of the generator settings (not of this particular result), in bits.
    pub entropy_bits: f64,
}

/// Random password from the enabled character sets, with at least one character of each.
#[uniffi::export]
pub fn generate_password(options: PasswordOptions) -> Result<GeneratedPassword, VaultError> {
    let sets: Vec<Vec<char>> = [
        (options.lowercase, LOWERCASE),
        (options.uppercase, UPPERCASE),
        (options.digits, DIGITS),
        (options.symbols, SYMBOLS),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, set)| {
        set.chars()
            .filter(|c| !(options.exclude_ambiguous && AMBIGUOUS.contains(*c)))
            .collect()
    })
    .collect();
    let length = options.length as usize;
    if sets.is_empty() {
        return Err(invalid("choose at least one character set"));
    }
    if !(sets.len()..=1024).contains(&length) {
        return Err(invalid(&format!(
            "the length must be between {} and 1024",
            sets.len()
        )));
    }

    let pool: Vec<char> = sets.concat();
    // Draw from the whole pool and retry until every set occurs: uniform over all valid
    // passwords. Retries are rare except for very short lengths.
    loop {
        let password = (0..length)
            .map(|_| random_below(pool.len()).map(|i| pool[i]))
            .collect::<Result<String, _>>()?;
        if sets
            .iter()
            .all(|s| password.chars().any(|c| s.contains(&c)))
        {
            return Ok(GeneratedPassword {
                password,
                entropy_bits: length as f64 * (pool.len() as f64).log2(),
            });
        }
    }
}

/// Diceware passphrase from the EFF large wordlist, words joined by `separator`.
#[uniffi::export]
pub fn generate_passphrase(words: u32, separator: String) -> Result<GeneratedPassword, VaultError> {
    if !(1..=64).contains(&words) {
        return Err(invalid("the number of words must be between 1 and 64"));
    }
    let list: Vec<&str> = WORDLIST
        .lines()
        .filter_map(|l| l.split('\t').nth(1))
        .collect();
    let password = (0..words)
        .map(|_| random_below(list.len()).map(|i| list[i]))
        .collect::<Result<Vec<_>, _>>()?
        .join(&separator);
    Ok(GeneratedPassword {
        password,
        entropy_bits: words as f64 * (list.len() as f64).log2(),
    })
}

/// Uniform random index in `0..n` (n > 0).
fn random_below(n: usize) -> Result<usize, VaultError> {
    let n = n as u64;
    // largest multiple of n that fits; values above it would favour small indices
    let zone = u64::MAX - u64::MAX % n;
    loop {
        let x = getrandom::u64().map_err(|e| VaultError::Io {
            message: format!("no randomness from the OS: {e}"),
        })?;
        if x < zone {
            return Ok((x % n) as usize);
        }
    }
}

fn invalid(message: &str) -> VaultError {
    VaultError::InvalidOperation {
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(length: u32) -> PasswordOptions {
        PasswordOptions {
            length,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
            exclude_ambiguous: false,
        }
    }

    #[test]
    fn password_has_length_and_every_enabled_set() {
        for _ in 0..200 {
            let p = generate_password(opts(4)).unwrap().password;
            assert_eq!(p.chars().count(), 4);
            for set in [LOWERCASE, UPPERCASE, DIGITS, SYMBOLS] {
                assert!(p.chars().any(|c| set.contains(c)), "{p} misses {set}");
            }
        }
    }

    #[test]
    fn password_respects_disabled_sets_and_ambiguous() {
        let o = PasswordOptions {
            uppercase: false,
            symbols: false,
            exclude_ambiguous: true,
            ..opts(500)
        };
        let g = generate_password(o).unwrap();
        assert!(g
            .password
            .chars()
            .all(|c| (c.is_ascii_lowercase() || c.is_ascii_digit()) && !AMBIGUOUS.contains(c)));
        // 26 + 10 minus l, 1, 0, o = 32 characters = 5 bits each
        assert!((g.entropy_bits - 2500.0).abs() < 1e-9);
    }

    #[test]
    fn password_rejects_bad_options() {
        let none = PasswordOptions {
            lowercase: false,
            uppercase: false,
            digits: false,
            symbols: false,
            ..opts(20)
        };
        assert!(generate_password(none).is_err());
        assert!(generate_password(opts(3)).is_err()); // shorter than the 4 required sets
        assert!(generate_password(opts(1025)).is_err());
    }

    #[test]
    fn passphrase_uses_wordlist_words() {
        // a space, not "-": the list has "drop-down", "t-shirt" and "yo-yo"
        let g = generate_passphrase(6, " ".into()).unwrap();
        let words: Vec<&str> = g.password.split(' ').collect();
        assert_eq!(words.len(), 6);
        // line by line: a Windows checkout may have CRLF line endings
        assert!(words.iter().all(|w| WORDLIST.lines().any(|l| l.split('\t').nth(1) == Some(*w))));
        assert!((g.entropy_bits - 6.0 * 7776f64.log2()).abs() < 1e-9);
        assert!(generate_passphrase(0, "-".into()).is_err());
    }

    #[test]
    fn random_below_covers_range() {
        let mut seen = [false; 7];
        for _ in 0..1000 {
            seen[random_below(7).unwrap()] = true;
        }
        assert!(seen.iter().all(|s| *s));
    }
}
