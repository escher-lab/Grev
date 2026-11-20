//! The reading helper: this program started again with a hidden argument, reading the files it
//! is given on its standard input and answering on its standard output, a file at a time.
//!
//! It never sees a path and never opens a book. PDFium and the text recognition models are
//! loaded only here, so whatever a file does to them stays in this process. When the program
//! that started it goes, so does the helper, even part way through a file.

use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::mpsc;

use books_docs::helper::{self, Answer, Request};

use crate::read::Reader;

/// Runs the helper until its input ends.
pub fn run() -> ExitCode {
    // The requests are read on a thread of their own, so that the end of the input, which means
    // the program that started this one is done or gone, ends this process at once.
    let (requests, incoming) = mpsc::sync_channel::<(Request, Vec<u8>)>(1);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let Ok(Some(request)) = helper::read_message::<Request>(&mut input) else {
                std::process::exit(0);
            };
            let Ok(Some(bytes)) = helper::read_frame(&mut input) else {
                std::process::exit(0);
            };
            if requests.send((request, bytes)).is_err() {
                std::process::exit(0);
            }
        }
    });

    let mut output = io::stdout().lock();
    let mut reader = Reader::new(crate::native_folders());
    for (request, bytes) in incoming {
        #[cfg(debug_assertions)]
        test_switches(&bytes);
        let result = {
            let mut progress = |page: u32, pages: u32| {
                let _ = helper::write_message(&mut output, &Answer::Progress { page, pages });
            };
            reader.read(&request.media_type, &bytes, &mut progress)
        };
        let answered = match result {
            Ok((reading, pictures)) => helper::write_message(
                &mut output,
                &Answer::Read {
                    reading: Box::new(reading),
                },
            )
            .and_then(|()| {
                pictures
                    .iter()
                    .try_for_each(|picture| helper::write_frame(&mut output, picture))
            }),
            Err(failure) => helper::write_message(
                &mut output,
                &Answer::Refused {
                    code: failure.code.to_owned(),
                    detail: failure.detail,
                },
            ),
        };
        if answered.and_then(|()| output.flush()).is_err() {
            // Nobody is listening any more.
            return ExitCode::SUCCESS;
        }
    }
    ExitCode::SUCCESS
}

/// Files that make a helper built for testing crash, hang or eat memory, so that tests can
/// show the program carrying on. A release build has none of them.
#[cfg(debug_assertions)]
fn test_switches(bytes: &[u8]) {
    if bytes.starts_with(b"BOOKS-TEST-CRASH") {
        std::process::abort();
    }
    if bytes.starts_with(b"BOOKS-TEST-HANG") {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    if bytes.starts_with(b"BOOKS-TEST-HOG") {
        let mut eaten = Vec::new();
        loop {
            eaten.push(vec![1_u8; 64 * 1024 * 1024]);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
