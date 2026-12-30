//! The TypeScript the interface is built against must match the Rust it was generated from.

use std::fs;
use std::path::PathBuf;

use grev_app::api::{Command, Query};
use strum::VariantNames;

/// Set this to write the file instead of checking it.
const UPDATE: &str = "GREV_UPDATE_BINDINGS";

#[test]
fn the_checked_in_typescript_bindings_are_up_to_date() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/ui/src/engine/bindings.ts");
    let generated = grev_app::typescript_bindings();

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
         cargo run -p grev-cli -- bindings --out apps/desktop/ui/src/engine/bindings.ts\n",
        file.display()
    );
}

#[test]
fn each_command_and_query_is_called_what_its_json_says() {
    let bindings = grev_app::typescript_bindings();
    assert_eq!(Command::Undo.name(), "undo");
    assert_eq!(Query::Verify.name(), "verify");
    for name in Command::VARIANTS.iter().chain(Query::VARIANTS) {
        let written = format!("\"type\": \"{name}\"");
        assert!(bindings.contains(&written), "{name}");
    }
}
