//! What happens where the reading helper cannot be locked in: nothing is read, documents are
//! kept all the same, and the command line says why. Only Windows has a lock yet. There these
//! tests keep it from being made; everywhere else there is nothing to do for that.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use grev_docs::helper::{self, Answer, Request};
use grev_docs::reading::codes;

/// An e-invoice, which is read with none of the native files.
const INVOICE: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
  xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:ID>MADE-UP-1</cbc:ID>
  <cbc:IssueDate>2026-12-01</cbc:IssueDate>
  <cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
</Invoice>
"#;

fn program() -> &'static str {
    env!("CARGO_BIN_EXE_grev")
}

/// Puts a file in `folder` that the helper has to be let read, and that nobody, not even its
/// owner, can let anything else read.
#[cfg(windows)]
fn keep_from_locking(folder: &Path) {
    use std::os::windows::fs::OpenOptionsExt;

    /// The right to change who may do what with a file.
    const WRITE_DAC: u32 = 0x0004_0000;

    let library = folder.join("pdfium.dll");
    fs::write(&library, "no library at all").unwrap();
    // Some folders pass their rights on to a new file, and in others it gets rights of its own:
    // those go first, and then the folder's.
    let steps: [&[&str]; 2] = [
        &["/reset"],
        &["/inheritance:r", "/grant:r", "*S-1-3-4:(RX)"],
    ];
    for step in steps {
        let changed = Command::new("icacls")
            .arg(&library)
            .args(step)
            .output()
            .unwrap();
        assert!(changed.status.success(), "{changed:?}");
    }
    let opened = fs::File::options().access_mode(WRITE_DAC).open(&library);
    assert!(opened.is_err(), "its rights can still be changed");
}

#[cfg(not(windows))]
fn keep_from_locking(_: &Path) {}

#[test]
fn the_helper_reads_nothing_outside_its_lock() {
    let mut started = Command::new(program())
        .arg("read-documents")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = Request {
        media_type: "application/xml".to_owned(),
        languages: Vec::new(),
    };
    // It may have gone before this reaches it.
    let mut input = started.stdin.take().unwrap();
    let _ = helper::write_message(&mut input, &request)
        .and_then(|()| helper::write_frame(&mut input, INVOICE));

    let mut output = started.stdout.take().unwrap();
    let answer: Answer = helper::read_message(&mut output).unwrap().unwrap();
    assert!(
        matches!(&answer, Answer::Refused { code, .. } if code == codes::NOT_LOCKED),
        "{answer:?}"
    );
    assert_eq!(helper::read_frame(&mut output).unwrap(), None);
    assert!(!started.wait().unwrap().success());
}

#[test]
fn a_document_is_kept_where_nothing_can_be_read_and_the_command_line_says_why() {
    let folder = tempfile::tempdir().unwrap();
    let native = folder.path().join("native");
    fs::create_dir(&native).unwrap();
    keep_from_locking(&native);
    let [book, invoice] = ["book", "invoice.xml"].map(|name| {
        let path = folder.path().join(name);
        path.to_str().unwrap().to_owned()
    });
    fs::write(&invoice, INVOICE).unwrap();
    let grev = |arguments: &[&str]| -> Output {
        Command::new(program())
            .args(arguments)
            .env("GREV_CONFIG_DIR", folder.path().join("settings"))
            .env("GREV_HOME", folder.path().join("books"))
            .env("GREV_NATIVE_DIR", &native)
            .output()
            .unwrap()
    };
    let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let refused = |output: &Output| {
        let why = said(&output.stderr);
        assert!(!output.status.success());
        assert!(why.starts_with("error[reader.not_locked]: "), "{why}");
        assert_eq!(why.contains("pdfium.dll"), cfg!(windows), "{why}");
    };

    assert!(
        grev(&["new", &book, "--name", "Household"])
            .status
            .success()
    );
    let added = grev(&["add-document", &book, &invoice, "--wait"]);
    assert_eq!(said(&added.stdout), "Added 1 document(s).\n");
    refused(&added);
    refused(&grev(&["read-documents-again", &book]));

    let listed = said(&grev(&["documents", &book]).stdout);
    assert!(
        listed.starts_with("1 document(s): 1 waiting") && listed.contains("  not read"),
        "{listed}"
    );
}
