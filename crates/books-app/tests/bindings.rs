//! The TypeScript the interface is built against must match the Rust it was generated from.

use std::fs;
use std::path::PathBuf;

/// Set this to write the file instead of checking it.
const UPDATE: &str = "BOOKS_UPDATE_BINDINGS";

#[test]
fn the_checked_in_typescript_bindings_are_up_to_date() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/ui/src/engine/bindings.ts");
    let generated = books_app::typescript_bindings();

    if std::env::var_os(UPDATE).is_some() {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, &generated).unwrap();
        return;
    }

    let checked_in = fs::read_to_string(&file)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", file.display()))
        .replace("\r\n", "\n");
    assert!(
        checked_in == generated,
        "{} is out of date. Regenerate it with:\n\n    \
         cargo run -p books-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts\n",
        file.display()
    );
}
