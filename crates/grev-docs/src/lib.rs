//! Documents: receipts, invoices, statements and other papers.
//!
//! This crate holds what can be worked out about a document without native code: what kind
//! of file it is, what reading it found, and how words and lines are put together from
//! characters and boxes. Reading a file's text, which needs PDFium and text recognition,
//! happens in a separate helper process, never here.

pub mod cache;
pub mod einvoice;
pub mod fields;
pub mod helper;
pub mod invoice;
pub mod layout;
pub mod reading;
mod sniff;
mod xml;

pub use invoice::read_invoice;
pub use sniff::{FileType, sniff};
