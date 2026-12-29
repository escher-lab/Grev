//! Reading documents: the text of PDFs and pictures with where each word sits, the pictures
//! the viewer shows, and e-invoices' own data.
//!
//! Documents come from outside the book, and the libraries that read them, PDFium above all,
//! are large native code. So reading happens in a helper process: the program started again
//! with a hidden argument, given a file's bytes on standard input and answering on standard
//! output. `grev-sandbox` locks the helper in, so that whatever a file does to those libraries,
//! it can open none of the person's files, reach no network and start no program. The helper
//! never sees a path and never opens the book, and the program that started it stops it if it
//! takes too long or uses too much memory. Where it cannot be locked in, nothing is read.

use std::path::{Path, PathBuf};

mod failure;
pub mod helper;
pub mod ocr;
mod parent;
pub mod pdf;
pub mod read;
pub mod samples;

pub use failure::Failure;
pub use parent::{HelperReader, Limits};

/// The variable that names a folder for the native files, to be looked in first.
const NATIVE_DIR: &str = "GREV_NATIVE_DIR";

/// The folder that GREV_NATIVE_DIR names, if it is set. It is given in full, since the helper is
/// started in another folder.
fn named_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os(NATIVE_DIR)?);
    Some(std::path::absolute(&folder).unwrap_or(folder))
}

/// The folders the native files may be in, in the order they are looked in: the folder named
/// by GREV_NATIVE_DIR, then the program's own folder, then where an installed app keeps its
/// resources beside the program on each system.
pub fn native_folders() -> Vec<PathBuf> {
    folders_of(std::env::current_exe().ok().as_deref())
}

/// The folders for the native files of a program, which need not be the one that asks.
fn folders_of(program: Option<&Path>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = named_folder().into_iter().collect();
    if let Some(folder) = program.and_then(Path::parent) {
        folders.push(folder.to_path_buf());
        folders.push(folder.join("resources"));
        // A macOS app keeps its resources beside the folder its program is in.
        folders.push(folder.join("..").join("Resources"));
    }
    folders
}

/// PDFium and the models, as far as they are there: each in the first of `folders` that has it,
/// which is where the helper looks for it.
fn native_files(folders: &[PathBuf]) -> Vec<PathBuf> {
    use ocr::paddle::{ALPHABET, DETECTOR, READER};
    [
        pdf::library(),
        DETECTOR.into(),
        READER.into(),
        ALPHABET.into(),
    ]
    .iter()
    .filter_map(|name| {
        folders
            .iter()
            .map(|folder| folder.join(name))
            .find(|file| file.is_file())
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_native_file_is_the_first_there_is() {
        let folder = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|name| folder.path().join(name));
        let (library, detector) = (pdf::library(), ocr::paddle::DETECTOR);
        for file in [
            first.join(detector),
            second.join(detector),
            second.join(&library),
        ] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        assert_eq!(
            native_files(&[first.clone(), second.clone()]),
            [second.join(library), first.join(detector)]
        );
        assert!(native_files(&[folder.path().to_path_buf()]).is_empty());
    }

    #[test]
    fn a_program_s_native_files_are_looked_for_beside_it() {
        let folder = Path::new("apps").join("grev");
        let folders = folders_of(Some(&folder.join("grev.exe")));
        assert!(folders.contains(&folder));
        assert!(folders.contains(&folder.join("resources")));
    }
}
