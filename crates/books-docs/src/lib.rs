//! Documents: receipts, invoices, statements and other papers.
//!
//! This crate holds what can be worked out about a document without native code: what kind
//! of file it is. Reading a file's text, which needs PDFium and text recognition, happens in a
//! separate helper process, never here.

mod sniff;

pub use sniff::{FileType, sniff};
