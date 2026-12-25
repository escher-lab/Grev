//! The application service.
//!
//! Everything that wants something from a book asks here: the desktop app, the command
//! line, and whatever comes later. There are two verbs. [`App::dispatch`] takes a
//! [`Command`] and changes the book; [`App::query`] takes a [`Query`] and reads it.
//!
//! Commands, queries and their results are plain data that can be written as JSON, so
//! the same calls travel unchanged over the desktop app's bridge or a local HTTP port.
//! Their TypeScript definitions are generated from the Rust types in [`api`]; see
//! [`typescript_bindings`].

mod account_changes;
mod accounts;
mod actions;
mod app;
mod bindings;
mod budgets;
mod business;
mod chart;
mod convert;
mod document_proposals;
mod documents;
mod environment;
mod error;
mod filter;
mod history;
mod import;
mod inbox;
mod invest;
mod keeping;
mod learn;
mod overview;
mod print;
mod reading;
mod reconcile;
mod register;
mod reports;
mod rules;
mod sample;
mod sample_business;
mod sample_documents;
mod sample_invest;
mod sample_spread;
mod sample_statement;
mod schedules;
mod statements;
mod watch;

pub mod api;

pub use app::{App, NewBook, commands, known_currencies};
pub use bindings::typescript_bindings;
pub use chart::known_charts;
pub use environment::{Environment, Identity, SystemEnvironment};
pub use error::AppError;
pub use print::{MOST_PRINTED_ROWS, Picture, PrintFailure, PrintReports};
pub use sample::SampleSpec;
pub use sample_business::Country;
pub use sample_documents::{DocumentPlan, DocumentPlans, DocumentsSpec};
pub use sample_spread::SpreadSpec;
pub use sample_statement::{SampleFormat, SampleStatement, StatementSpec};
pub use watch::{Deliver, FolderWatch, FoundFile};
