//! Fixture helper (run by tests/fixtures/make-fixtures.sh). keepassxc-cli 2.7 can only write
//! KDBX 3.1 and cannot protect custom fields, so this converts a KeePassXC-written KDBX 3.1
//! database to KDBX4 (Argon2, ChaCha20) and marks the `PIN` field of "Bank Login" as protected.
//! Usage: to_kdbx4 <in.kdbx> <out.kdbx> <password> [keyfile]
use keepass::{config::DatabaseConfig, Database, DatabaseKey};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (input, output, pw) = (&args[1], &args[2], &args[3]);
    let key = |keyfile: Option<&String>| {
        let k = DatabaseKey::new().with_password(pw);
        match keyfile {
            Some(f) => k
                .with_keyfile(&mut std::fs::File::open(f).unwrap())
                .unwrap(),
            None => k,
        }
    };

    let mut db = Database::open(&mut std::fs::File::open(input).unwrap(), key(None)).unwrap();
    let id = db
        .root()
        .group_by_name("Banking")
        .and_then(|g| g.entry_by_name("Bank Login").map(|e| e.id()))
        .expect("Bank Login entry");
    let pin = db
        .entry(id)
        .unwrap()
        .get("PIN")
        .expect("PIN field")
        .to_string();
    db.entry_mut(id).unwrap().set_protected("PIN", pin);
    db.config = DatabaseConfig::default();
    db.save(
        &mut std::fs::File::create(output).unwrap(),
        key(args.get(4)),
    )
    .unwrap();
}
