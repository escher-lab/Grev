//! Letters to contacts: a statement of their account, and reminders of what is overdue.
//!
//! "Send reminders" lists each customer with overdue invoices, in each currency they owe them
//! in, with the reminder due next: a first reminder, a second, or a final notice. The level due
//! next is one more than the highest of the reminders sent before that listed any of the same
//! invoices, and never more than a final notice. A reminder sent is recorded with what it
//! listed, and its letter kept with the book as a filed document, so that undoing it asks
//! first.
//!
//! A letter is written in the contact's language, from the packs in `packs/invoices`, as an
//! invoice is, and set by the printer from the template Books comes with. The same letter on
//! the same day makes the same file.

use std::collections::HashMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use books_business::days_from;
use books_domain::{Commodity, CommodityId, Date, DocumentId, InvoiceId, PartyId, ReminderId};
use books_store::{
    DocumentKind as StoredKind, DocumentOrigin, DocumentRow, DocumentState, PartyRow, ReminderRow,
    hash_of,
};
use jiff::ToSpan;
use serde::{Deserialize, Serialize};

use super::invoices::{corrupt, link_of, money};
use super::issue::SideSnapshot;
use super::open_items::names_of;
use super::print::{
    LETTER, WordsPack, address_of, bank_of, fill, footer_of, pack_for, return_address_of,
};
use crate::accounts::AccountIndex;
use crate::actions::parse_date;
use crate::api::{
    BusinessReportBody, BusinessReportKind, BusinessReportQuery, CommandResult, CommodityView,
    ContactLink, InvoiceFileView, InvoiceKind, InvoiceSide, LetterPrint, LetterRow, OverdueItem,
    PrintedFact, PrintedParty, PrintedTotal, ReminderDue, ReminderSent, RemindersQuery,
    RemindersView, SendReminder, SentReminder, StatementAccount, StatementLetterQuery,
};
use crate::app::{App, Done, commands};
use crate::error::AppError;
use crate::print::{Picture, PrintFailure};

/// How many days a reminder gives to pay: a first and a second reminder two weeks, a final
/// notice one.
const DAYS_TO_PAY: [i64; 3] = [14, 14, 7];

/// The highest level of reminder: a final notice.
const FINAL: u8 = 3;

/// One overdue invoice, as a reminder lists it.
struct Overdue {
    invoice: InvoiceId,
    number: String,
    date: Date,
    due: Date,
    /// How many days past due it is.
    days: i64,
    /// What is still open on it, in its account's currency.
    open: i64,
}

/// A customer's overdue invoices in one currency.
struct Owing {
    party: PartyId,
    currency: CommodityId,
    /// The longest overdue first.
    items: Vec<Overdue>,
    /// Credits waiting to be set against something, never more than nought.
    credit: i64,
}

impl Owing {
    fn total(&self) -> i64 {
        self.items.iter().map(|item| item.open).sum()
    }

    fn longest(&self) -> i64 {
        self.items.iter().map(|item| item.days).max().unwrap_or(0)
    }
}

/// What a reminder listed, as it is kept: each invoice and what was open on it.
#[derive(Serialize, Deserialize)]
struct Listed {
    invoice: String,
    open: i64,
}

/// A reminder sent, with what it listed.
struct Sent {
    row: ReminderRow,
    listed: Vec<Listed>,
}

/// The level of reminder due next for what `owing` lists, and the latest reminder sent that
/// listed any of the same invoices.
fn level_of<'a>(owing: &Owing, sent: &'a [Sent]) -> (u8, Option<&'a ReminderRow>) {
    let mut highest = 0;
    let mut latest: Option<&ReminderRow> = None;
    for reminder in sent {
        let listed_any = reminder.listed.iter().any(|listed| {
            owing
                .items
                .iter()
                .any(|item| item.invoice.to_string() == listed.invoice)
        });
        if !listed_any || reminder.row.party != owing.party {
            continue;
        }
        highest = highest.max(u8::try_from(reminder.row.level).unwrap_or(FINAL));
        if latest.is_none_or(|latest| {
            (reminder.row.date, reminder.row.sent_at) > (latest.date, latest.sent_at)
        }) {
            latest = Some(&reminder.row);
        }
    }
    ((highest + 1).min(FINAL), latest)
}

/// A name any system can save a file under.
fn file_stem(text: &str) -> String {
    text.trim()
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect()
}

/// A letter to `theirs` from `ours`, its words from `pack`: everything but what it says.
struct Letterhead<'a> {
    pack: &'a WordsPack,
    ours: SideSnapshot,
    theirs: SideSnapshot,
    home: String,
    us: bool,
    logo: Option<Picture>,
}

impl Letterhead<'_> {
    fn date(&self, date: Date) -> String {
        self.pack.date(date, self.us)
    }

    /// How the letter opens: to the person it is for, or to no one by name.
    fn greeting(&self) -> String {
        let words = &self.pack.letters;
        let contact = self.theirs.contact.trim();
        if contact.is_empty() {
            words.greeting_none.clone()
        } else {
            fill(&words.greeting, &[("name", contact)])
        }
    }

    /// The letter, with what it says.
    fn letter(&self, said: Said) -> LetterPrint {
        let seller_address = address_of(&self.ours, &self.home, self.pack);
        LetterPrint {
            id: said.id,
            date: said.date.to_string(),
            language: self.pack.language.clone(),
            kind: said.kind.to_owned(),
            paper: if LETTER.contains(&self.home.as_str()) {
                "us-letter"
            } else {
                "a4"
            }
            .to_owned(),
            title: said.title,
            logo: self
                .logo
                .as_ref()
                .map(|picture| format!("/logo.{}", picture.extension)),
            seller: PrintedParty {
                name: self.ours.name.trim().to_owned(),
                contact: self.ours.contact.trim().to_owned(),
                address: seller_address.clone(),
            },
            buyer: PrintedParty {
                name: self.theirs.name.trim().to_owned(),
                contact: self.theirs.contact.trim().to_owned(),
                address: address_of(&self.theirs, &self.home, self.pack),
            },
            return_address: return_address_of(&self.ours, &seller_address),
            facts: said.facts,
            opening: said.opening,
            heads: said.heads,
            figures: said.figures,
            wide: said.wide,
            rows: said.rows,
            totals: said.totals,
            ageing_title: self.pack.letters.ageing_title.clone(),
            ageing: said.ageing,
            closing: said.closing,
            bank: if said.bank {
                bank_of(&self.ours, self.pack)
            } else {
                Vec::new()
            },
            sign_off: self.pack.letters.sign_off.clone(),
            signer: self.ours.name.trim().to_owned(),
            footer: footer_of(&self.ours, self.pack),
            page: self.pack.sentences.page.clone(),
        }
    }
}

/// What one letter says.
struct Said {
    id: String,
    date: Date,
    kind: &'static str,
    title: String,
    facts: Vec<PrintedFact>,
    opening: Vec<String>,
    heads: Vec<String>,
    figures: Vec<bool>,
    wide: u32,
    rows: Vec<LetterRow>,
    totals: Vec<PrintedTotal>,
    ageing: Vec<PrintedFact>,
    closing: Vec<String>,
    /// Whether it says where to pay.
    bank: bool,
}

/// A reminder, ready to send: its letter, and what to record of it.
struct ReminderPlan {
    print: LetterPrint,
    logo: Option<Picture>,
    party: PartyRow,
    on: Date,
    level: u8,
    currency: CommodityId,
    listed: Vec<Listed>,
    total: i64,
    file_name: String,
}

fn fact(label: &str, value: String) -> PrintedFact {
    PrintedFact {
        label: label.to_owned(),
        value,
    }
}

impl App {
    /// The letterhead of a letter from the business to `party`, in their language.
    fn letterhead(&self, party: &PartyRow, role: &str) -> Result<Letterhead<'static>, AppError> {
        let business = self
            .store
            .read()
            .business()?
            .ok_or(AppError::BusinessNotSetUp)?;
        let ours = SideSnapshot::of_business(&business);
        let theirs = SideSnapshot::of_party(party, role, &business);
        let language = if theirs.language.trim().is_empty() {
            business.language.clone()
        } else {
            theirs.language.clone()
        };
        let home = ours.country.trim().to_uppercase();
        Ok(Letterhead {
            pack: pack_for(&language),
            us: home == "US",
            home,
            ours,
            theirs,
            logo: self.logo_picture(&business)?,
        })
    }

    /// Each customer's overdue invoices at the end of `on`, in each currency they owe them in;
    /// or only one customer's.
    fn owing_on(&self, on: Date, only: Option<PartyId>) -> Result<Vec<Owing>, AppError> {
        let book = self.open_book()?;
        let open = book.open_at(Some(on));
        let index = AccountIndex::load(self.store.read())?;
        let mut found: HashMap<(PartyId, CommodityId), Owing> = HashMap::new();
        for part in &book.parts {
            if book.side_of(part.account) != Some(InvoiceSide::Sales) {
                continue;
            }
            let Some(party) = part.party else {
                continue;
            };
            if only.is_some_and(|only| only != party) {
                continue;
            }
            // Items posted after the day are not among what was open on it.
            let Some(left) = open.get(&(part.txn, part.account)).copied() else {
                continue;
            };
            let owed = left.saturating_mul(book.sign(part.account));
            if owed == 0 {
                continue;
            }
            let currency = index.commodity_of(part.account)?.id;
            let owing = found.entry((party, currency)).or_insert_with(|| Owing {
                party,
                currency,
                items: Vec::new(),
                credit: 0,
            });
            if owed < 0 {
                owing.credit += owed;
                continue;
            }
            let Some((posted, InvoiceKind::Invoice)) = book.document_of(part.txn) else {
                continue;
            };
            let due = posted.due.unwrap_or(part.date);
            let days = days_from(due, on);
            if days > 0 {
                owing.items.push(Overdue {
                    invoice: posted.invoice,
                    number: posted.number.clone(),
                    date: part.date,
                    due,
                    days,
                    open: owed,
                });
            }
        }
        let mut owing: Vec<Owing> = found
            .into_values()
            .filter(|owing| !owing.items.is_empty())
            .collect();
        for one in &mut owing {
            one.items
                .sort_by(|a, b| b.days.cmp(&a.days).then_with(|| a.number.cmp(&b.number)));
        }
        Ok(owing)
    }

    /// Every reminder sent, or those sent to one customer, with what each listed.
    fn sent_reminders(&self, party: Option<PartyId>) -> Result<Vec<Sent>, AppError> {
        self.store
            .read()
            .reminders(party)?
            .into_iter()
            .map(|row| {
                let listed: Vec<Listed> = serde_json::from_str(&row.items).map_err(|error| {
                    corrupt(format!(
                        "reminder {} lists what cannot be read: {error}",
                        row.id
                    ))
                })?;
                Ok(Sent { row, listed })
            })
            .collect()
    }

    fn sent_view(
        &self,
        sent: &Sent,
        index: &AccountIndex,
        names: &HashMap<PartyId, String>,
    ) -> Result<ReminderSent, AppError> {
        let currency = index.commodity(sent.row.currency)?;
        Ok(ReminderSent {
            id: sent.row.id.to_string(),
            contact: ContactLink {
                id: sent.row.party.to_string(),
                name: names.get(&sent.row.party).cloned().unwrap_or_default(),
            },
            date: sent.row.date.to_string(),
            level: u8::try_from(sent.row.level).unwrap_or(FINAL),
            currency: CommodityView::from(currency),
            total: money(sent.row.total, currency.scale),
            items: u32::try_from(sent.listed.len()).unwrap_or(u32::MAX),
            letter: sent.row.document.map(|id| id.to_string()),
        })
    }

    /// Who is owed a reminder on a day, and every reminder sent.
    pub fn reminders_view(&self, query: &RemindersQuery) -> Result<RemindersView, AppError> {
        let on = match query.on.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text)?,
            _ => self.local_today(),
        };
        let read = self.store.read();
        let index = AccountIndex::load(read)?;
        let names = names_of(&read)?;
        let sent = self.sent_reminders(None)?;
        let mut owing = self.owing_on(on, None)?;
        owing.sort_by(|a, b| {
            b.longest().cmp(&a.longest()).then_with(|| {
                let name = |party| names.get(&party).map(|name| name.to_lowercase());
                name(a.party).cmp(&name(b.party))
            })
        });
        let mut due = Vec::with_capacity(owing.len());
        for one in &owing {
            let currency = index.commodity(one.currency)?;
            let scale = currency.scale;
            let (level, last) = level_of(one, &sent);
            let mut items = Vec::with_capacity(one.items.len());
            for item in &one.items {
                let invoice = read
                    .invoice(item.invoice)?
                    .ok_or_else(|| corrupt(format!("document {} is missing", item.invoice)))?;
                items.push(OverdueItem {
                    invoice: link_of(&index, &invoice)?,
                    due: item.due.to_string(),
                    // Only what is past due is listed, so a day at least.
                    days: u32::try_from(item.days).unwrap_or(u32::MAX),
                    open: money(item.open, scale),
                });
            }
            let last = last
                .and_then(|last| sent.iter().find(|sent| sent.row.id == last.id))
                .map(|last| self.sent_view(last, &index, &names))
                .transpose()?;
            due.push(ReminderDue {
                contact: ContactLink {
                    id: one.party.to_string(),
                    name: names.get(&one.party).cloned().unwrap_or_default(),
                },
                currency: CommodityView::from(currency),
                items,
                total: money(one.total(), scale),
                credit: money(one.credit, scale),
                level,
                last,
            });
        }
        let mut sent_views = Vec::with_capacity(sent.len());
        for one in sent.iter().rev() {
            sent_views.push(self.sent_view(one, &index, &names)?);
        }
        Ok(RemindersView {
            on: on.to_string(),
            due,
            sent: sent_views,
        })
    }

    /// The reminder a customer would be sent: its letter, and what sending it records.
    fn reminder_plan(&self, request: &SendReminder) -> Result<ReminderPlan, AppError> {
        let party = self.find_party(&request.contact)?;
        let on = match request.on.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => parse_date(text)?,
            _ => self.local_today(),
        };
        let index = AccountIndex::load(self.store.read())?;
        let base = self.book()?.base_currency;
        let wanted: Option<Commodity> = request
            .currency
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty())
            .map(|code| self.commodity_named(code))
            .transpose()?;
        let mut owing = self.owing_on(on, Some(party.id))?;
        let own = party.currency.unwrap_or(base);
        owing.sort_by_key(|one| {
            (
                one.currency != own,
                one.currency != base,
                index
                    .commodity(one.currency)
                    .map(|currency| currency.code.clone())
                    .unwrap_or_default(),
            )
        });
        let chosen = match &wanted {
            Some(currency) => owing.into_iter().find(|one| one.currency == currency.id),
            None => owing.into_iter().next(),
        };
        let Some(owing) = chosen else {
            return Err(AppError::NothingOverdue {
                contact: party.name.clone(),
                currency: wanted.map(|currency| currency.code).unwrap_or_default(),
                on: on.to_string(),
            });
        };
        let sent = self.sent_reminders(Some(party.id))?;
        let (level, last) = level_of(&owing, &sent);
        let currency = index.commodity(owing.currency)?.clone();
        let scale = currency.scale;
        let head = self.letterhead(&party, "customer")?;
        let pack = head.pack;
        let words = &pack.letters;
        let step = usize::from(level - 1);
        let total = owing.total();

        let mut facts = vec![fact(&words.letter_date, head.date(on))];
        if !head.theirs.number.trim().is_empty() {
            facts.push(fact(
                &pack.words.customer_number,
                head.theirs.number.trim().to_owned(),
            ));
        }
        let one = owing.items.len() == 1;
        let (opened, last_wrote, closed) = if one {
            (
                &words.reminder_opening_one,
                &words.reminder_last_one,
                &words.reminder_closing_one,
            )
        } else {
            (
                &words.reminder_opening,
                &words.reminder_last,
                &words.reminder_closing,
            )
        };
        let mut opening = vec![head.greeting(), opened[step].clone()];
        if let Some(last) = last
            && level > 1
        {
            opening.push(fill(last_wrote, &[("date", &head.date(last.date))]));
        }
        let rows = owing
            .items
            .iter()
            .map(|item| LetterRow {
                cells: vec![
                    item.number.clone(),
                    head.date(item.date),
                    head.date(item.due),
                    item.days.to_string(),
                    pack.figure(item.open, scale),
                ],
                strong: false,
            })
            .collect();
        let pay_by = on.saturating_add(DAYS_TO_PAY[step].days());
        let mut closing = vec![
            fill(
                &words.reminder_pay,
                &[
                    ("amount", &pack.money(total, scale, &currency.code)),
                    ("date", &head.date(pay_by)),
                ],
            ),
            closed[step].clone(),
        ];
        if !head.ours.payment_words.trim().is_empty() {
            closing.push(head.ours.payment_words.trim().to_owned());
        }
        let title = words.reminders[step].clone();
        let file_name = format!(
            "{}.pdf",
            file_stem(&format!("{title} {} {on}", party.name.trim()))
        );
        let print = head.letter(Said {
            id: format!("{}-reminder-{on}-{level}-{}", party.id, currency.code),
            date: on,
            kind: ["reminder", "second_reminder", "final_notice"][step],
            title,
            facts,
            opening,
            heads: vec![
                words.invoice.clone(),
                words.date.clone(),
                words.due.clone(),
                words.days_overdue.clone(),
                words.open.clone(),
            ],
            figures: vec![false, false, false, true, true],
            wide: 0,
            rows,
            totals: vec![PrintedTotal {
                label: words.overdue_total.clone(),
                value: pack.money(total, scale, &currency.code),
                strong: true,
            }],
            ageing: Vec::new(),
            closing,
            bank: true,
        });
        Ok(ReminderPlan {
            print,
            logo: head.logo,
            on,
            level,
            currency: currency.id,
            listed: owing
                .items
                .iter()
                .map(|item| Listed {
                    invoice: item.invoice.to_string(),
                    open: item.open,
                })
                .collect(),
            total,
            file_name,
            party,
        })
    }

    /// A letter set by the printer.
    fn set_letter(&self, print: &LetterPrint, logo: Option<&Picture>) -> Result<Vec<u8>, AppError> {
        self.printer
            .as_ref()
            .ok_or(AppError::PrinterMissing)?
            .letter(print, logo)
            .map_err(|failure: PrintFailure| AppError::PrintTemplate {
                detail: failure.detail,
            })
    }

    /// The reminder a customer would be sent, made into a PDF, with nothing recorded: the name
    /// to offer it under, and the file.
    pub fn reminder_letter_bytes(
        &self,
        request: &SendReminder,
    ) -> Result<(String, Vec<u8>), AppError> {
        let plan = self.reminder_plan(request)?;
        let bytes = self.set_letter(&plan.print, plan.logo.as_ref())?;
        Ok((plan.file_name, bytes))
    }

    /// The reminder a customer would be sent, as a file, with nothing recorded.
    pub fn reminder_letter(&self, request: &SendReminder) -> Result<InvoiceFileView, AppError> {
        let (file_name, bytes) = self.reminder_letter_bytes(request)?;
        Ok(InvoiceFileView {
            file_name,
            media_type: "application/pdf".to_owned(),
            content: STANDARD.encode(bytes),
        })
    }

    /// Sends a customer a reminder of what is overdue: its letter is kept with the book as a
    /// filed document, unless the very same letter was kept before, and the reminder is
    /// recorded with what it listed.
    pub(crate) fn send_reminder(&mut self, request: &SendReminder) -> Result<Done, AppError> {
        let plan = self.reminder_plan(request)?;
        let bytes = self.set_letter(&plan.print, plan.logo.as_ref())?;
        let media_type = "application/pdf";
        let hash = hash_of(&bytes);
        let read = self.store.read();
        let earlier = read.document_with_hash(&hash)?;
        let new_copy = match &earlier {
            Some(_) => None,
            None => {
                self.store.originals().keep(&hash, media_type, &bytes)?;
                Some(DocumentRow {
                    id: DocumentId::from_uuid(self.environment.new_uuid()),
                    kind: StoredKind::Other,
                    state: DocumentState::Filed,
                    title: plan.print.title.clone(),
                    file_name: plan.file_name.clone(),
                    media_type: media_type.to_owned(),
                    size: bytes.len() as u64,
                    hash,
                    issued_on: Some(plan.on),
                    due_on: None,
                    supplier: plan.print.seller.name.clone(),
                    number: None,
                    currency: Some(plan.currency),
                    total: Some(books_domain::Amount::from_minor(plan.total)),
                    tax: None,
                    notes: String::new(),
                    origin: DocumentOrigin::Added,
                    // Set from the change set's own moment below.
                    added_at: jiff::Timestamp::UNIX_EPOCH,
                    added_by: self.identity.actor.clone(),
                    superseded_by: None,
                })
            }
        };
        let copy = match (&earlier, &new_copy) {
            (Some(row), _) | (None, Some(row)) => row.id,
            (None, None) => unreachable!("a copy is either kept already or made"),
        };
        let items = serde_json::to_string(&plan.listed).map_err(|error| {
            corrupt(format!(
                "what a reminder lists could not be written: {error}"
            ))
        })?;
        let reminder = ReminderRow {
            id: ReminderId::from_uuid(self.environment.new_uuid()),
            party: plan.party.id,
            date: plan.on,
            level: i64::from(plan.level),
            currency: plan.currency,
            items,
            total: plan.total,
            document: Some(copy),
            sent_at: self.environment.now(),
        };
        let new = self.change(commands::REMINDER_SEND, &plan.party.name);
        let added_at = new.stamp.at;
        let committed = self.store.write(&new, |writer| {
            if let Some(row) = &new_copy {
                writer.insert_document(&DocumentRow {
                    added_at,
                    ..row.clone()
                })?;
            }
            writer.insert_reminder(&reminder)
        })?;
        if let Some(row) = &new_copy {
            self.queue_unread(std::slice::from_ref(row));
        }
        Ok((
            CommandResult::ReminderSent(SentReminder {
                id: reminder.id.to_string(),
                copy: copy.to_string(),
                file_name: plan.file_name,
                media_type: media_type.to_owned(),
                level: plan.level,
            }),
            committed.change_set,
            committed.tables,
        ))
    }

    /// A contact's statement of account as a letter: the name to offer it under, and the PDF.
    pub fn statement_letter_bytes(
        &self,
        query: &StatementLetterQuery,
    ) -> Result<(String, Vec<u8>), AppError> {
        let view = self.business_report_view(&BusinessReportQuery {
            report: BusinessReportKind::ContactStatement,
            preset: query.preset,
            from: query.from.clone(),
            to: query.to.clone(),
            contact: Some(query.contact.clone()),
            side: query.side,
            today: query.today.clone(),
            ..BusinessReportQuery::default()
        })?;
        let BusinessReportBody::Statement(statement) = view.body else {
            return Err(AppError::ContactNotFound {
                reference: query.contact.clone(),
            });
        };
        let party = self.find_party(&query.contact)?;
        let today = self.today(&crate::api::ScheduleDay {
            today: query.today.clone(),
        })?;
        let from: Date = view
            .from
            .as_deref()
            .map(parse_date)
            .transpose()?
            .unwrap_or(today);
        let to: Date = parse_date(&view.to)?;
        let wanted = query
            .currency
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty());
        let account: Option<&StatementAccount> = match wanted {
            Some(code) => statement
                .accounts
                .iter()
                .find(|account| account.currency.code.eq_ignore_ascii_case(code)),
            None => statement.accounts.first(),
        };
        let role = match statement.side {
            InvoiceSide::Sales => "customer",
            InvoiceSide::Purchases if party.supplier => "supplier",
            InvoiceSide::Purchases => "employee",
        };
        let head = self.letterhead(&party, role)?;
        let print = statement_print(&head, &party, statement.side, account, from, to, today)?;
        let bytes = self.set_letter(&print, head.logo.as_ref())?;
        let file_name = format!(
            "{}.pdf",
            file_stem(&format!("{} {} {to}", print.title, party.name.trim()))
        );
        Ok((file_name, bytes))
    }

    /// A contact's statement of account as a letter, made into a PDF, with nothing recorded.
    pub fn statement_letter(
        &self,
        query: &StatementLetterQuery,
    ) -> Result<InvoiceFileView, AppError> {
        let (file_name, bytes) = self.statement_letter_bytes(query)?;
        Ok(InvoiceFileView {
            file_name,
            media_type: "application/pdf".to_owned(),
            content: STANDARD.encode(bytes),
        })
    }
}

/// What a statement letter says: the account's items from `from` to `to`, what was owed before
/// and after, and how long what is owed has waited. A contact with nothing in the account says
/// that nothing is owed.
fn statement_print(
    head: &Letterhead<'_>,
    party: &PartyRow,
    side: InvoiceSide,
    account: Option<&StatementAccount>,
    from: Date,
    to: Date,
    today: Date,
) -> Result<LetterPrint, AppError> {
    let pack = head.pack;
    let words = &pack.letters;
    // Decimal text, as the statement gives it, written the letter's way.
    let figure = |text: &str| pack.decimal(text);
    // The dates it covers are its first sentence's.
    let mut facts = vec![fact(&words.letter_date, head.date(today))];
    if side == InvoiceSide::Sales && !head.theirs.number.trim().is_empty() {
        facts.push(fact(
            &pack.words.customer_number,
            head.theirs.number.trim().to_owned(),
        ));
    }
    let opening = vec![
        head.greeting(),
        fill(
            match side {
                InvoiceSide::Sales => &words.statement_sales,
                InvoiceSide::Purchases => &words.statement_purchases,
            },
            &[("from", &head.date(from)), ("to", &head.date(to))],
        ),
    ];

    let mut rows = Vec::new();
    let mut totals = Vec::new();
    let mut ageing = Vec::new();
    let mut closing = Vec::new();
    let mut bank = false;
    match account {
        Some(account) => {
            let code = &account.currency.code;
            let scale = books_domain::Scale::new(account.currency.scale)?;
            let minor = |text: &str| -> Result<i64, AppError> {
                Ok(books_domain::Amount::parse_decimal(text, scale)?.minor())
            };
            rows.push(LetterRow {
                cells: vec![
                    head.date(from),
                    words.brought_forward.clone(),
                    String::new(),
                    String::new(),
                    figure(&account.before),
                ],
                strong: true,
            });
            for line in &account.lines {
                let date: Date = parse_date(&line.date)?;
                // What comes to less than nothing asks for nothing, so there is no day to pay it
                // by, as an invoice's own paper has it.
                let due = match line.due.as_deref() {
                    Some(due) if minor(&line.amount)? >= 0 => head.date(parse_date(due)?),
                    _ => String::new(),
                };
                let item = format!("{} {}", words.kinds.of(line.kind), line.number)
                    .trim()
                    .to_owned();
                rows.push(LetterRow {
                    cells: vec![
                        head.date(date),
                        item,
                        due,
                        figure(&line.amount),
                        figure(&line.balance),
                    ],
                    strong: false,
                });
            }
            let after = minor(&account.after)?;
            totals.push(PrintedTotal {
                label: fill(&words.balance_on, &[("date", &head.date(to))]),
                value: pack.money(after, scale, code),
                strong: true,
            });
            for (label, bucket) in words.ageing.iter().zip(&account.buckets) {
                ageing.push(fact(label, figure(bucket)));
            }
            if minor(&account.credit)? != 0 {
                ageing.push(fact(&words.credit, figure(&account.credit)));
            }
            let overdue: i64 = account
                .buckets
                .iter()
                .skip(1)
                .map(|bucket| minor(bucket))
                .sum::<Result<i64, AppError>>()?;
            let amount = |minor: i64| pack.money(minor.abs(), scale, code);
            match (side, after.signum()) {
                (InvoiceSide::Sales, 1) => {
                    closing.push(fill(&words.statement_owed, &[("amount", &amount(after))]));
                    if overdue > 0 {
                        // Part of the balance, so never more than it: a credit waiting to be
                        // used leaves less owed than the invoices past due come to.
                        closing.push(fill(
                            &words.statement_overdue,
                            &[("amount", &amount(overdue.min(after)))],
                        ));
                    }
                    if !head.ours.payment_words.trim().is_empty() {
                        closing.push(head.ours.payment_words.trim().to_owned());
                    }
                    bank = true;
                }
                (InvoiceSide::Sales, -1) => closing.push(fill(
                    &words.statement_in_credit,
                    &[("amount", &amount(after))],
                )),
                (InvoiceSide::Purchases, 1) => {
                    closing.push(fill(&words.statement_we_owe, &[("amount", &amount(after))]))
                }
                (InvoiceSide::Purchases, -1) => closing.push(fill(
                    &words.statement_they_owe,
                    &[("amount", &amount(after))],
                )),
                _ => closing.push(words.statement_settled.clone()),
            }
        }
        None => closing.push(words.statement_settled.clone()),
    }
    Ok(head.letter(Said {
        id: format!(
            "{}-statement-{from}-{to}-{}",
            party.id,
            account.map_or("", |account| account.currency.code.as_str())
        ),
        date: today,
        kind: "statement",
        title: words.statement.clone(),
        facts,
        opening,
        heads: vec![
            words.date.clone(),
            words.item.clone(),
            words.due.clone(),
            words.amount.clone(),
            words.balance.clone(),
        ],
        figures: vec![false, false, false, true, true],
        wide: 1,
        rows,
        totals,
        ageing,
        closing,
        bank,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_any_system_can_save() {
        assert_eq!(
            file_stem(" Payment reminder A/B: Co. 2027-03-01 "),
            "Payment reminder A-B- Co. 2027-03-01"
        );
    }
}
