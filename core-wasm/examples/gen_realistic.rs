//! Native helper for `make wasm`: writes target/wasm/realistic.kdbx (Argon2id, 64 MiB, 10 iterations,
//! 4 lanes, password `weakbox-test`) to time a realistic open in wasm. Not committed output.
use oxkey_core::{Cipher, EncryptionSettings, Kdf, Vault};

fn main() {
    let path = std::env::args().nth(1).expect("output path");
    let _ = std::fs::remove_file(&path);
    let v = Vault::create(path, "weakbox-test".into(), None).unwrap();
    v.set_encryption(EncryptionSettings {
        cipher: Cipher::Aes256,
        kdf: Kdf::Argon2id,
        iterations: 10,
        memory_mib: 64,
        parallelism: 4,
    })
    .unwrap();
}
