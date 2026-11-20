//! Reading documents: the text of PDFs and pictures with where each word sits, the pictures
//! the viewer shows, and e-invoices' own data.
//!
//! Documents come from outside the book, and the libraries that read them, PDFium above all,
//! are large native code. So reading happens in a helper process: the program started again
//! with a hidden argument, given a file's bytes on standard input and answering on standard
//! output. The helper never sees a path and never opens the book, and the program that started
//! it stops it if it takes too long or uses too much memory.

use std::path::PathBuf;

mod failure;
pub mod helper;
pub mod ocr;
mod parent;
pub mod pdf;
pub mod read;
pub mod samples;

pub use failure::Failure;
pub use parent::{HelperReader, Limits};

/// The folders the native files may be in, in the order they are looked in: the folder named
/// by BOOKS_NATIVE_DIR, then the program's own folder, then where an installed app keeps its
/// resources beside the program on each system.
pub fn native_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(folder) = std::env::var_os("BOOKS_NATIVE_DIR") {
        folders.push(PathBuf::from(folder));
    }
    if let Some(program) = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
    {
        folders.push(program.clone());
        folders.push(program.join("resources"));
        // A macOS app keeps its resources beside the folder its program is in.
        folders.push(program.join("..").join("Resources"));
    }
    folders
}
