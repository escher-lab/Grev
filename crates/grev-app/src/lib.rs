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
mod backups;
mod bindings;
mod bring_back;
mod budgets;
mod business;
mod chart;
mod check;
mod convert;
mod document_proposals;
mod documents;
mod environment;
mod error;
mod export;
mod filter;
mod history;
mod import;
mod inbox;
mod invest;
mod keeping;
mod learn;
mod log;
mod open_book;
mod overview;
mod place;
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
mod settings;
mod statements;
mod updates;
mod watch;
mod work;

pub mod api;

pub use app::{App, NewBook, commands, known_currencies};
pub use backups::{Backups, GoneBack, Moment, book_trouble, has_book_or_copies, is_second_place};
pub use bindings::typescript_bindings;
pub use bring_back::{BroughtBackBook, bring_back, find_backups, place_to_bring_back_to};
pub use chart::known_charts;
pub use check::BookCheck;
pub use environment::{Environment, Identity, SystemEnvironment};
pub use error::AppError;
pub use export::{AboutList, AboutLists, Export, ListFacts, ListHead, TakeOut, WriteLists};
pub use grev_store::{Cell, Column, CopyReason, Holds};
pub use log::{AboutThisComputer, Log, Version, Word, number_in, number_of};
pub use open_book::{MoveSteps, OpenBook, Prepare};
pub use place::{BOOKS_DIR_VARIABLE, Chosen, books_dir, new_folder, place_of, refuse_unsafe};
pub use print::{MOST_PRINTED_ROWS, Picture, PrintFailure, PrintReports};
pub use reading::ReadingNews;
pub use sample::SampleSpec;
pub use sample_business::Country;
pub use sample_documents::{DocumentPlan, DocumentPlans, DocumentsSpec};
pub use sample_spread::SpreadSpec;
pub use sample_statement::{SampleFormat, SampleStatement, StatementSpec};
pub use settings::{TEXT_SIZES, book_key, folder_name, keep_text_size, key_of_place, text_size};
pub use updates::{Release, Releases, Updates};
pub use watch::{Deliver, FolderWatch, FoundFile};
pub use work::paced;
