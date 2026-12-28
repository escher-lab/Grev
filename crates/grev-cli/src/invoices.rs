//! Business documents at a terminal: invoices, credit notes and quotes written, issued,
//! credited, cancelled and marked as sent, and invoices made to repeat; bills, supplier credits
//! and expense vouchers entered and reopened; and lists of each.

use std::fmt::Write as _;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use grev_app::App;
use grev_app::api::{
    CancelInvoice, Command, CommandResult, CostToCharge, CostsQuery, CountryVat, Frequency,
    InvoiceFileQuery, InvoiceFormat, InvoiceKind, InvoiceLineInput, InvoicePage, InvoiceRef,
    InvoiceSide, InvoiceState, InvoiceSummary, InvoicesQuery, InvoicesView, IssueInvoice,
    IssuePreview, MarkSent, Outcome, RepeatInvoice, RepeatView, SaveInvoice, SaveInvoiceFile,
    ScheduleEntryKind, SetTemplate, TemplateFile, TemplateKind, TemplateQuery, TemplateView,
    VatLeftOutWhy, WeekendRule,
};
use jiff::tz::TimeZone;
use serde::Serialize;

use crate::business::{owed_accounts, owed_accounts_made};
use crate::{Failure, day_in, open, print, render_outcome, widest};

fn usage(what: impl Into<String>) -> Failure {
    Failure::Usage(what.into())
}

/// What `grev invoice`, `grev bill` or `grev voucher` was given.
#[derive(Default)]
pub(crate) struct DocumentArguments<'a> {
    pub new: bool,
    /// A supplier's credit, or a credit note, rather than a bill or an invoice.
    pub credit: bool,
    pub contact: Option<&'a str>,
    pub date: Option<&'a str>,
    pub due: Option<&'a str>,
    pub terms: Option<&'a str>,
    pub currency: Option<&'a str>,
    pub prices_include_tax: bool,
    pub their_number: Option<&'a str>,
    pub notes: Option<&'a str>,
    pub lines: &'a [String],
    /// `--issue` or `--enter`: empty with `--new`, or the draft to post.
    pub post: Option<&'a str>,
    pub show: Option<&'a str>,
    pub preview: Option<&'a str>,
    pub delete: Option<&'a str>,
    pub mark_sent: Option<&'a str>,
    pub reopen: Option<&'a str>,
    pub note: Option<&'a str>,
    pub rate: Option<&'a str>,
    /// The job: an invoice's or quote's own, or each line's of a bill or voucher, which may
    /// be a customer's job whose cost it is.
    pub job: Option<&'a str>,
    /// For a bill or voucher: the customer each line's cost is to be charged on to.
    pub charge_to: Option<&'a str>,
    /// For a new invoice: add every cost waiting to be charged on to its customer.
    pub charge_costs: bool,
    /// The markup on costs charged on, as a percentage.
    pub markup: Option<&'a str>,
    /// For an invoice: make it repeat.
    pub repeat: Option<RepeatArguments<'a>>,
}

/// How `--repeat` makes an invoice repeat.
#[derive(Default)]
pub(crate) struct RepeatArguments<'a> {
    /// The invoice, or repeating invoice, to repeat; empty with --new for the new draft.
    pub invoice: &'a str,
    /// daily, weekly, monthly or yearly; monthly when left out.
    pub every: Option<&'a str>,
    pub interval: Option<u16>,
    /// The first date one is made on; one period after the invoice's own date when left out.
    pub starts: Option<&'a str>,
    pub times: Option<u32>,
    pub until: Option<&'a str>,
    /// Leave each as a draft to look over, rather than issuing it.
    pub draft_each: bool,
    /// Make each only when entered from the schedules, rather than when the book opens.
    pub ask: bool,
}

/// A line as typed: `description;quantity;price;account;tax code`. Only the description and
/// price are needed. After the tax code may come `card`, for a voucher's line paid with the
/// company card, and the days it was for: `for 2027-01-04` for one day, `for 2027-01-04 to
/// 2027-01-08`, `from 2027-01-04` or `until 2027-01-08`.
fn line_of(text: &str) -> Result<InvoiceLineInput, Failure> {
    let parts: Vec<&str> = text.split(';').map(str::trim).collect();
    if parts.len() < 3 {
        return Err(usage(format!(
            "`{text}` is not a line: give description;quantity;price;account;tax code"
        )));
    }
    let part = |at: usize| parts.get(at).copied().unwrap_or_default().to_owned();
    let mut line = InvoiceLineInput {
        id: None,
        description: part(0),
        quantity: part(1),
        price: part(2),
        unit: String::new(),
        discount: String::new(),
        account: part(3),
        tax_code: part(4),
        period_from: None,
        period_to: None,
        card: false,
        job: String::new(),
        charge_to: String::new(),
        charges: None,
    };
    for extra in parts.iter().skip(5).filter(|extra| !extra.is_empty()) {
        if extra.eq_ignore_ascii_case("card") {
            line.card = true;
            continue;
        }
        let (from, to) = days_of(extra).map_err(|why| usage(format!("`{text}`: {why}")))?;
        for (end, day) in [(&mut line.period_from, from), (&mut line.period_to, to)] {
            if let Some(day) = day {
                if end.is_some() {
                    return Err(usage(format!("`{text}` gives the days it was for twice")));
                }
                *end = Some(day);
            }
        }
    }
    Ok(line)
}

/// The days a line was for, from what follows its tax code: `for` one day or the days from one
/// to another, `from` its first day, or `until` its last; each day as YYYY-MM-DD. Gives back
/// the first day and the last, either of which may be open.
fn days_of(text: &str) -> Result<(Option<String>, Option<String>), String> {
    let lower = text.to_ascii_lowercase();
    let shape: Vec<&str> = lower.split_whitespace().collect();
    let words: Vec<&str> = text.split_whitespace().collect();
    match (shape.as_slice(), words.as_slice()) {
        (["for", _], [_, day]) => {
            let day = day_of(day)?;
            Ok((Some(day.clone()), Some(day)))
        }
        (["for" | "from", _, "to", _], [_, first, _, last]) => {
            Ok((Some(day_of(first)?), Some(day_of(last)?)))
        }
        (["from", _], [_, first]) => Ok((Some(day_of(first)?), None)),
        (["until", _], [_, last]) => Ok((None, Some(day_of(last)?))),
        _ => Err(format!(
            "`{text}` is neither `card` nor the days it was for: give `for 2027-01-04`, \
             `for 2027-01-04 to 2027-01-08`, `from 2027-01-04` or `until 2027-01-08`"
        )),
    }
}

/// A day as YYYY-MM-DD, written the way the engine keeps it.
fn day_of(text: &str) -> Result<String, String> {
    text.parse::<jiff::civil::Date>()
        .map(|day| day.to_string())
        .map_err(|_| format!("`{text}` is not a day: give it as YYYY-MM-DD"))
}

/// The days a line was for, as `--line` takes them; nothing where it names none.
fn days_words(from: Option<&str>, to: Option<&str>) -> Option<String> {
    match (from, to) {
        (Some(from), Some(to)) if from == to => Some(format!("For {from}")),
        (Some(from), Some(to)) => Some(format!("For {from} to {to}")),
        (Some(from), None) => Some(format!("From {from}")),
        (None, Some(to)) => Some(format!("Until {to}")),
        (None, None) => None,
    }
}

/// Writes, posts, shows or deletes a document of one family: sales (invoices and credit
/// notes), bills (bills and supplier credits), or vouchers.
pub(crate) fn document(
    dir: &Path,
    json: bool,
    family: InvoiceKind,
    given: &DocumentArguments<'_>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let sales = family.side() == InvoiceSide::Sales;
    let purchases = !sales;
    if let Some(reference) = given.show {
        let page = app.invoice_view(&InvoiceRef {
            id: reference.to_owned(),
        })?;
        print(json, &page, || render_page(&page));
        return Ok(());
    }
    if let Some(reference) = given.preview {
        let preview = app.invoice_preview(&IssueInvoice {
            id: reference.to_owned(),
            rate: given.rate.map(str::to_owned),
        })?;
        print(json, &preview, || render_preview(&preview));
        return Ok(());
    }
    if let Some(reference) = given.delete {
        let outcome = app.dispatch(Command::DeleteInvoice(InvoiceRef {
            id: reference.to_owned(),
        }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    if let Some(reference) = given.mark_sent {
        let outcome = app.dispatch(Command::MarkSent(MarkSent {
            id: reference.to_owned(),
            note: given.note.unwrap_or_default().to_owned(),
        }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    if let Some(reference) = given.reopen {
        let outcome = app.dispatch(Command::ReopenBill(InvoiceRef {
            id: reference.to_owned(),
        }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    if given.new {
        let contact = given
            .contact
            .ok_or_else(|| usage("a new document needs a contact: --to, --from or --for"))?;
        let kind = match (family, given.credit) {
            (InvoiceKind::Invoice, true) => InvoiceKind::CreditNote,
            (InvoiceKind::Bill, true) => InvoiceKind::SupplierCredit,
            (family, _) => family,
        };
        let mut lines = given
            .lines
            .iter()
            .map(|line| line_of(line))
            .collect::<Result<Vec<_>, _>>()?;
        // A bill's or voucher's lines carry the job and the customer to charge on to; an
        // invoice or quote names its job itself.
        if purchases {
            for line in &mut lines {
                given.job.unwrap_or_default().clone_into(&mut line.job);
                given
                    .charge_to
                    .unwrap_or_default()
                    .clone_into(&mut line.charge_to);
            }
        } else if given.charge_to.is_some() {
            return Err(usage(
                "only a bill's or voucher's lines are charged on: give --charge-to to `grev bill` or `grev voucher`",
            ));
        }
        let costs = if given.charge_costs {
            if kind != InvoiceKind::Invoice {
                return Err(usage("costs are charged on with an invoice"));
            }
            costs_for(&app, contact, given.currency, given.markup)?
        } else {
            Vec::new()
        };
        let outcome = app.dispatch(Command::SaveInvoice(Box::new(SaveInvoice {
            id: None,
            kind,
            contact: contact.to_owned(),
            date: given.date.map(str::to_owned),
            supply_date: None,
            due_date: given.due.map(str::to_owned),
            currency: given.currency.map(str::to_owned),
            prices_include_tax: given.prices_include_tax.then_some(true),
            terms: given.terms.map(str::to_owned),
            their_number: given.their_number.unwrap_or_default().to_owned(),
            order_ref: String::new(),
            buyer_ref: String::new(),
            notes: given.notes.unwrap_or_default().to_owned(),
            memo: String::new(),
            credits: None,
            lines,
            job: if purchases {
                String::new()
            } else {
                given.job.unwrap_or_default().to_owned()
            },
            costs,
        })))?;
        let CommandResult::InvoiceSaved(made) = &outcome.result else {
            print(json, &outcome, || render_outcome(&outcome));
            return Ok(());
        };
        let made = made.id.clone();
        if given.post.is_none() && given.repeat.is_none() {
            print(json, &outcome, || {
                format!(
                    "{}Its id is {made}; post it with --{} {made}.\n",
                    render_outcome(&outcome),
                    if sales { "issue" } else { "enter" },
                )
            });
            return Ok(());
        }
        // Issued at once, or made to repeat, or both: what each step did is said in turn.
        let mut said = render_outcome(&outcome);
        let mut last = outcome;
        if given.post.is_some() {
            let (outcome, done) = posted(&mut app, sales, &made, given.rate)?;
            last = outcome;
            said.push_str(&done);
        }
        if let Some(repeating) = &given.repeat {
            last = repeat(&mut app, &made, repeating)?;
            said.push_str(&render_outcome(&last));
        }
        print(json, &last, || said);
        return Ok(());
    }
    if let Some(repeating) = &given.repeat {
        if repeating.invoice.is_empty() {
            return Err(usage(
                "say which invoice to repeat: --repeat <number or id>, or --new to write one",
            ));
        }
        let outcome = repeat(&mut app, repeating.invoice, repeating)?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    match given.post {
        Some(reference) if !reference.is_empty() => {
            post(&mut app, json, sales, reference, given.rate)
        }
        _ => Err(usage(
            "say what to do: --new, --show, --preview, --issue or --enter, --delete, --mark-sent, --reopen or --repeat",
        )),
    }
}

fn post(
    app: &mut App,
    json: bool,
    sales: bool,
    reference: &str,
    rate: Option<&str>,
) -> Result<(), Failure> {
    let (outcome, said) = posted(app, sales, reference, rate)?;
    print(json, &outcome, || said);
    Ok(())
}

/// Issues or enters a draft, and says what that did, with any account it made on the way.
fn posted(
    app: &mut App,
    sales: bool,
    reference: &str,
    rate: Option<&str>,
) -> Result<(Outcome, String), Failure> {
    let before = owed_accounts(app)?;
    let request = IssueInvoice {
        id: reference.to_owned(),
        rate: rate.map(str::to_owned),
    };
    let outcome = app.dispatch(if sales {
        Command::IssueInvoice(request)
    } else {
        Command::PostBill(request)
    })?;
    let said = render_outcome(&outcome) + &owed_accounts_made(app, &before)?;
    Ok((outcome, said))
}

/// Makes an invoice repeat, or changes how a repeating invoice repeats. A monthly one falls on
/// the day of the month of its first date.
fn repeat(app: &mut App, reference: &str, given: &RepeatArguments<'_>) -> Result<Outcome, Failure> {
    let every = match given.every.map(str::trim).unwrap_or("monthly") {
        "daily" | "day" => Frequency::Daily,
        "weekly" | "week" => Frequency::Weekly,
        "monthly" | "month" => Frequency::Monthly,
        "yearly" | "year" | "annually" => Frequency::Yearly,
        other => {
            return Err(usage(format!(
                "`{other}` is not how often: say daily, weekly, monthly or yearly"
            )));
        }
    };
    let page = app.invoice_view(&InvoiceRef {
        id: reference.to_owned(),
    })?;
    // The day it falls on each month: the first date's, or else the invoice's own, which a
    // template keeps as its schedule's start.
    let day_of = |date: &str| date.get(8..10).and_then(|day| day.parse::<u8>().ok());
    let month_day = match given.starts {
        Some(starts) => day_of(starts.trim()),
        None => day_of(&page.date),
    };
    let request = RepeatInvoice {
        id: page.id.clone(),
        starts_on: given.starts.unwrap_or_default().trim().to_owned(),
        repeat: RepeatView {
            every,
            interval: given.interval.unwrap_or(1).max(1),
            month_day: (every == Frequency::Monthly).then_some(month_day).flatten(),
            weekend: WeekendRule::Keep,
            times: given.times,
            ends_on: given.until.map(|until| until.trim().to_owned()),
        },
        issue: !given.draft_each,
        entry: if given.ask {
            ScheduleEntryKind::Ask
        } else {
            ScheduleEntryKind::Automatic
        },
        days_ahead: 0,
        enabled: true,
    };
    Ok(app.dispatch(Command::RepeatInvoice(request))?)
}

/// The costs waiting to be charged on to a customer, in one currency: the one given, or the
/// only one they wait in.
fn costs_for(
    app: &App,
    contact: &str,
    currency: Option<&str>,
    markup: Option<&str>,
) -> Result<Vec<CostToCharge>, Failure> {
    let view = app.costs_view(&CostsQuery {
        contact: Some(contact.to_owned()),
        job: None,
        currency: currency.map(str::to_owned),
    })?;
    let mut codes: Vec<&str> = view
        .costs
        .iter()
        .map(|cost| cost.currency.code.as_str())
        .collect();
    codes.sort_unstable();
    codes.dedup();
    if codes.len() > 1 {
        return Err(usage(format!(
            "costs wait to be charged on in {}; say which with --currency",
            codes.join(" and ")
        )));
    }
    if view.costs.is_empty() {
        return Err(usage(format!(
            "no costs wait to be charged on to `{contact}`"
        )));
    }
    Ok(view
        .costs
        .into_iter()
        .map(|cost| CostToCharge {
            line: cost.line,
            markup: markup.unwrap_or_default().to_owned(),
        })
        .collect())
}

/// Writes a draft credit note of an issued invoice, with its lines, and issues it if asked.
pub(crate) fn credit(
    dir: &Path,
    json: bool,
    invoice: &str,
    date: Option<&str>,
    issue: bool,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let credited = app.invoice_view(&InvoiceRef {
        id: invoice.to_owned(),
    })?;
    let kind = match credited.kind {
        InvoiceKind::Invoice => InvoiceKind::CreditNote,
        InvoiceKind::Bill => InvoiceKind::SupplierCredit,
        _ => return Err(usage("only an invoice or a bill can be credited")),
    };
    let outcome = app.dispatch(Command::SaveInvoice(Box::new(SaveInvoice {
        id: None,
        kind,
        contact: credited.contact.id.clone(),
        date: date.map(str::to_owned),
        supply_date: None,
        due_date: None,
        // Left out, both are the credited document's.
        currency: None,
        prices_include_tax: None,
        terms: None,
        their_number: String::new(),
        order_ref: credited.order_ref.clone(),
        buyer_ref: credited.buyer_ref.clone(),
        notes: String::new(),
        memo: String::new(),
        credits: Some(credited.id.clone()),
        lines: Vec::new(),
        job: String::new(),
        costs: Vec::new(),
    })))?;
    let CommandResult::InvoiceSaved(made) = &outcome.result else {
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    };
    if issue {
        return post(
            &mut app,
            json,
            kind == InvoiceKind::CreditNote,
            &made.id,
            None,
        );
    }
    print(json, &outcome, || {
        format!(
            "{}Its id is {}; change its lines in the app, or issue it as it is.\n",
            render_outcome(&outcome),
            made.id
        )
    });
    Ok(())
}

/// Cancels an issued invoice with a credit note for all of it.
pub(crate) fn cancel(
    dir: &Path,
    json: bool,
    invoice: &str,
    date: Option<&str>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    let outcome = app.dispatch(Command::CancelInvoice(CancelInvoice {
        id: invoice.to_owned(),
        date: date.map(str::to_owned),
    }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

/// What `grev invoices` was given.
#[derive(Default)]
pub(crate) struct ListArguments<'a> {
    pub purchases: bool,
    pub kind: Option<&'a str>,
    pub state: Option<&'a str>,
    pub overdue: bool,
    pub due: bool,
    pub contact: Option<&'a str>,
    pub job: Option<&'a str>,
    pub search: Option<&'a str>,
}

/// Lists the documents of one side, or of one kind.
pub(crate) fn invoices(dir: &Path, json: bool, given: &ListArguments<'_>) -> Result<(), Failure> {
    let app = open(dir)?;
    let state = match given.state {
        None => None,
        Some("draft") => Some(InvoiceState::Draft),
        Some("issued" | "entered") => Some(InvoiceState::Issued),
        Some("cancelled") => Some(InvoiceState::Cancelled),
        Some("accepted") => Some(InvoiceState::Accepted),
        Some("declined") => Some(InvoiceState::Declined),
        Some(other) => {
            return Err(usage(format!(
                "`{other}` is not a state: say draft, issued, entered, cancelled, accepted or declined"
            )));
        }
    };
    let kind = match given.kind.map(str::trim) {
        None => None,
        Some("invoice" | "invoices") => Some(InvoiceKind::Invoice),
        Some("credit-note" | "credit-notes") => Some(InvoiceKind::CreditNote),
        Some("quote" | "quotes") => Some(InvoiceKind::Quote),
        Some("bill" | "bills") => Some(InvoiceKind::Bill),
        Some("supplier-credit" | "supplier-credits") => Some(InvoiceKind::SupplierCredit),
        Some("voucher" | "vouchers") => Some(InvoiceKind::Voucher),
        Some(other) => {
            return Err(usage(format!(
                "`{other}` is not a kind: say invoice, credit-note, quote, bill, supplier-credit or voucher"
            )));
        }
    };
    let side = match kind {
        Some(kind) => kind.side(),
        None if given.purchases => InvoiceSide::Purchases,
        None => InvoiceSide::Sales,
    };
    let query = InvoicesQuery {
        side,
        kind,
        state,
        overdue: given.overdue,
        due: given.due,
        contact: given.contact.map(str::to_owned),
        job: given.job.map(str::to_owned),
        search: given.search.unwrap_or_default().to_owned(),
        offset: 0,
        limit: None,
    };
    let view = app.invoices_view(&query)?;
    print(json, &view, || render_list(&view, &query));
    Ok(())
}

pub(crate) fn kind_words(kind: InvoiceKind) -> &'static str {
    match kind {
        InvoiceKind::Invoice => "Invoice",
        InvoiceKind::CreditNote => "Credit note",
        InvoiceKind::Quote => "Quote",
        InvoiceKind::Template => "Repeating invoice",
        InvoiceKind::Bill => "Bill",
        InvoiceKind::SupplierCredit => "Supplier's credit",
        InvoiceKind::Voucher => "Expense voucher",
    }
}

pub(crate) fn state_words(kind: InvoiceKind, state: InvoiceState) -> &'static str {
    match (state, kind) {
        (InvoiceState::Draft, InvoiceKind::Template) => "Repeating",
        (InvoiceState::Draft, _) => "Draft",
        (
            InvoiceState::Issued,
            InvoiceKind::Invoice | InvoiceKind::CreditNote | InvoiceKind::Quote,
        ) => "Issued",
        (InvoiceState::Issued, _) => "Entered",
        (InvoiceState::Cancelled, _) => "Cancelled",
        (InvoiceState::Accepted, _) => "Accepted",
        (InvoiceState::Declined, _) => "Declined",
    }
}

/// A document's number as a list shows it.
fn number_text(invoice: &InvoiceSummary) -> &str {
    if invoice.number.is_empty() {
        "(draft)"
    } else {
        &invoice.number
    }
}

/// The list, under what is owed; quotes alone, which ask for nothing to be paid, under where
/// they stand.
fn render_list(view: &InvoicesView, query: &InvoicesQuery) -> String {
    let code = &view.currency.code;
    let tiles = &view.tiles;
    let quotes = query.kind == Some(InvoiceKind::Quote);
    // An amount is in the book's currency alone, so its count says how many more it leaves out.
    let counted = |count: u32, others: u32| match others {
        0 => count.to_string(),
        others => format!("{count}, not counting {others} in other currencies"),
    };
    // And an amount with no count says so after it.
    let leaving = |others: u32| match others {
        0 => String::new(),
        others => format!(" (not counting {others} in other currencies)"),
    };
    let mut out = match view.side {
        _ if quotes => format!(
            "Waiting for an answer {} {code} on {}; accepted, not yet invoiced {} on {}; expired {}; drafts {}.\n\n",
            tiles.waiting,
            counted(tiles.waiting_count, tiles.waiting_other_currencies),
            tiles.to_invoice,
            counted(tiles.to_invoice_count, tiles.to_invoice_other_currencies),
            tiles.expired_count,
            tiles.drafts
        ),
        InvoiceSide::Sales => format!(
            "Owed to you {} {code}{}; overdue {} on {}; issued this month {}{}; drafts {}.\n\n",
            tiles.open,
            leaving(tiles.open_other_currencies),
            tiles.overdue,
            counted(tiles.overdue_count, tiles.overdue_other_currencies),
            tiles.this_month,
            leaving(tiles.this_month_other_currencies),
            tiles.drafts
        ),
        InvoiceSide::Purchases => format!(
            "You owe {} {code}{}; due within seven days {}{}; to reimburse {}{}; drafts {}.\n\n",
            tiles.open,
            leaving(tiles.open_other_currencies),
            tiles.due_soon,
            leaving(tiles.due_soon_other_currencies),
            tiles.to_reimburse,
            leaving(tiles.to_reimburse_other_currencies),
            tiles.drafts
        ),
    };
    if view.invoices.is_empty() {
        // The line above is of every document, so a list of none need not mean that there are none.
        let narrowed = query.kind.is_some()
            || query.state.is_some()
            || query.overdue
            || query.due
            || query.contact.is_some()
            || query.job.is_some()
            || !query.search.trim().is_empty();
        out.push_str(if narrowed {
            "No document matches.\n"
        } else {
            "No documents yet.\n"
        });
        return out;
    }
    let number = widest(view.invoices.iter().map(number_text)).max(6);
    let name = widest(
        view.invoices
            .iter()
            .map(|invoice| invoice.contact_name.as_str()),
    )
    .max(4);
    let total = widest(view.invoices.iter().map(|invoice| invoice.total.as_str())).max(5);
    let open = widest(view.invoices.iter().map(|invoice| invoice.open.as_str())).max(4);
    // The figures above are in the book's currency; a document's are in its own.
    let currency = widest(
        view.invoices
            .iter()
            .map(|invoice| invoice.currency.code.as_str()),
    );
    // Quotes alone have nothing open on them, and their date is the last day each holds.
    let open_head = if quotes {
        String::new()
    } else {
        format!("  {:>open$}", "Open")
    };
    let _ = writeln!(
        out,
        "{:<number$}  {:<10}  {:<name$}  {:<10}  {:>total$}{open_head} {:<currency$}  State",
        "Number",
        "Date",
        "With",
        if quotes { "Until" } else { "Due" },
        "Total",
        "",
    );
    for invoice in &view.invoices {
        let mut state = state_words(invoice.kind, invoice.state).to_owned();
        if invoice.overdue {
            // A quote past the date it holds until has expired; anything else is overdue.
            state.push_str(if invoice.kind == InvoiceKind::Quote {
                ", expired"
            } else {
                ", overdue"
            });
        }
        if invoice.sent {
            state.push_str(", sent");
        }
        // A draft is owed nothing until it is issued, and a quote nothing at all.
        let open_text = if invoice.state == InvoiceState::Draft || !invoice.kind.posts() {
            "-"
        } else {
            invoice.open.as_str()
        };
        let open_cell = if quotes {
            String::new()
        } else {
            format!("  {open_text:>open$}")
        };
        let _ = writeln!(
            out,
            "{:<number$}  {:<10}  {:<name$}  {:<10}  {:>total$}{open_cell} {:<currency$}  {state}",
            number_text(invoice),
            invoice.date,
            invoice.contact_name,
            invoice.due_date.as_deref().unwrap_or("-"),
            invoice.total,
            invoice.currency.code,
        );
    }
    out
}

fn render_page(page: &InvoicePage) -> String {
    let code = &page.currency.code;
    let number = if page.number.is_empty() {
        "(not yet numbered)"
    } else {
        page.number.as_str()
    };
    let mut out = format!(
        "{} {number} — {}\n{}\nDated {}",
        kind_words(page.kind),
        state_words(page.kind, page.state),
        page.contact.name,
        page.date
    );
    if let Some(due) = &page.due_date {
        let _ = write!(out, ", due {due}");
    }
    out.push('\n');
    if !page.their_number.is_empty() {
        let _ = writeln!(out, "Their number {}", page.their_number);
    }
    if let Some(credits) = &page.credits {
        let _ = writeln!(out, "Credits {}", credits.number);
    }
    for (place, said) in page.memo.lines().enumerate() {
        let head = if place == 0 { "Kept beside it: " } else { "  " };
        let _ = writeln!(out, "{head}{said}");
    }
    out.push('\n');
    let description = widest(page.lines.iter().map(|line| line.description.as_str())).max(4);
    let amount = widest(page.lines.iter().map(|line| line.amount.as_str())).max(6);
    for line in &page.lines {
        let tax = line
            .tax_code
            .as_ref()
            .map(|code| code.code.as_str())
            .unwrap_or("-");
        let card = if line.card { "  paid by card" } else { "" };
        let _ = writeln!(
            out,
            "{:<description$}  {:>8} x {:>10}  {:>amount$}  {tax}{card}",
            line.description, line.quantity, line.price, line.amount
        );
        // The days it was for go under it, in the words `--line` takes them in.
        if let Some(days) = days_words(line.period_from.as_deref(), line.period_to.as_deref()) {
            let _ = writeln!(out, "  {days}");
        }
    }
    out.push('\n');
    for tax in &page.taxes {
        let _ = writeln!(
            out,
            "{} {}% on {}: {}",
            tax.rate_code, tax.rate, tax.base, tax.amount
        );
    }
    let _ = writeln!(out, "Net {}  Tax {}", page.net, page.tax);
    if page.rounding != "0.00" && !page.rounding.is_empty() {
        let _ = writeln!(out, "Rounding {}", page.rounding);
    }
    let _ = writeln!(out, "Total {} {code}", page.total);
    out.push_str(&country_vat_words(page.country_vat.as_ref()));
    if page.state != InvoiceState::Draft {
        let _ = writeln!(out, "Still open {} {code}", page.open);
    }
    if !page.settled_by.is_empty() {
        out.push_str("Settled by:\n");
        for settled in &page.settled_by {
            let number = if settled.number.is_empty() {
                String::new()
            } else {
                format!(" {}", settled.number)
            };
            let _ = writeln!(
                out,
                "  {}{number} of {}: {}  (allocation {})",
                crate::payments::kind_words(settled.kind),
                settled.date,
                settled.amount,
                settled.allocation
            );
        }
    }
    for sent in &page.sends {
        let how = match (sent.how.as_str(), sent.note.trim()) {
            ("saved", _) => format!("saved as {}", sent.format.to_uppercase()),
            (_, "") => "marked as sent".to_owned(),
            (_, note) => format!("marked as sent: {note}"),
        };
        let day = day_in(&sent.at, &TimeZone::system());
        let _ = write!(out, "Sent {day}, {how}");
        match &sent.copy {
            Some(copy) => {
                let _ = writeln!(out, "; the copy sent is kept as {}.", copy.title);
            }
            None => out.push_str(".\n"),
        }
    }
    for problem in &page.problems {
        let _ = writeln!(out, "Cannot be issued yet: {}", problem.message);
    }
    out
}

/// What a document says of its VAT in the currency of the country it is due in, or why it says
/// nothing of it.
fn country_vat_words(vat: Option<&CountryVat>) -> String {
    match vat {
        None => String::new(),
        Some(CountryVat::Stated(vat)) => {
            let rate = vat.rate.as_ref().map_or_else(String::new, |rate| {
                format!(", at 1 {} = {} {}", rate.from, rate.rate, rate.to)
            });
            format!(
                "VAT in {code} {}{rate}\n",
                vat.amount,
                code = vat.currency.code
            )
        }
        Some(CountryVat::LeftOut(out)) => match out.why {
            VatLeftOutWhy::KeptInAnother => format!(
                "Its VAT is due in {due}, but the book keeps it in {}: the document does not give it in {due}, as the law asks.\n",
                out.kept_in,
                due = out.currency
            ),
            VatLeftOutWhy::PostedTogether => format!(
                "Its VAT is posted together with something else, so the book has no figure for it in {due}: the document does not give it in {due}, as the law asks.\n",
                due = out.currency
            ),
            VatLeftOutWhy::CountryUnknown => {
                "Grev cannot tell which country its VAT is due in, so the document gives it only in its own currency. The business's country or VAT number says which.\n".to_owned()
            }
        },
    }
}

fn render_preview(preview: &IssuePreview) -> String {
    if let Some(problem) = &preview.problem {
        return format!("It cannot be issued: {}.\n", problem.message);
    }
    let mut out = format!(
        "It would be {}, dated {}, for {} {}.\n",
        preview.number, preview.date, preview.total, preview.currency.code
    );
    if let Some(latest) = &preview.dated_before {
        let _ = writeln!(
            out,
            "{} is dated {}, after it: the numbers would run out of date order.",
            latest.number, latest.date
        );
    }
    let width = widest(
        preview
            .posting
            .iter()
            .map(|line| line.account.path.as_str()),
    );
    for line in &preview.posting {
        let _ = writeln!(out, "  {:<width$}  {:>12}", line.account.path, line.value);
    }
    if let Some(account) = &preview.makes {
        let _ = writeln!(
            out,
            "It would make the account {} for what is owed in {}.",
            account.path, account.commodity.code
        );
    }
    out.push_str(&country_vat_words(preview.country_vat.as_ref()));
    out
}

/// A document's file as written.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WrittenDocument {
    path: String,
    bytes: usize,
    /// Whether the file was kept with the book as the copy sent, and the send recorded.
    recorded: bool,
}

/// Makes a document into a file of `format` at `out`. An issued invoice or credit note is
/// recorded as sent, with its file kept as the copy sent, unless `preview`; anything else is
/// only written.
pub(crate) fn invoice_file(
    dir: &Path,
    json: bool,
    reference: &str,
    out: &Path,
    format: InvoiceFormat,
    preview: bool,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    app.set_printer(std::sync::Arc::new(grev_print::Printer::new()));
    let page = app.invoice_view(&InvoiceRef {
        id: reference.to_owned(),
    })?;
    let recorded =
        !preview && page.kind.side() == InvoiceSide::Sales && page.state != InvoiceState::Draft;
    let content = if recorded {
        let outcome = app.dispatch(Command::SaveInvoiceFile(SaveInvoiceFile {
            id: page.id.clone(),
            format,
        }))?;
        let CommandResult::InvoiceFileSaved(saved) = &outcome.result else {
            return Err(usage("the file was not kept"));
        };
        app.document_original(&saved.copy)?.content
    } else {
        app.invoice_file(&InvoiceFileQuery {
            id: page.id.clone(),
            format,
        })?
        .content
    };
    let bytes = STANDARD
        .decode(content)
        .map_err(|error| usage(format!("the file could not be read back: {error}")))?;
    std::fs::write(out, &bytes)
        .map_err(|error| usage(format!("could not write {}: {error}", out.display())))?;
    let written = WrittenDocument {
        path: out.display().to_string(),
        bytes: bytes.len(),
        recorded,
    };
    print(json, &written, || {
        let mut text = format!("Wrote {} ({} bytes).\n", written.path, written.bytes);
        if recorded {
            text.push_str(
                "The file is kept with the book as the copy sent, and the send recorded.\n",
            );
        } else {
            text.push_str("Nothing was recorded: the file is only written.\n");
        }
        text
    });
    Ok(())
}

/// What `grev template` was given.
pub(crate) struct TemplateArguments<'a> {
    pub save: Option<&'a Path>,
    pub save_built_in: Option<&'a Path>,
    pub use_file: Option<&'a Path>,
    pub built_in: bool,
}

/// Says which template documents are set with, saves it or the built-in one, uses one from a
/// file, or goes back to the built-in one.
pub(crate) fn template(
    dir: &Path,
    json: bool,
    given: &TemplateArguments<'_>,
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    app.set_printer(std::sync::Arc::new(grev_print::Printer::new()));
    let kind = TemplateKind::Invoice;
    if let Some(file) = given.use_file {
        let content = std::fs::read_to_string(file)
            .map_err(|error| usage(format!("could not read {}: {error}", file.display())))?;
        let file_name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let outcome = app.dispatch(Command::SetTemplate(SetTemplate {
            kind,
            template: Some(TemplateFile { file_name, content }),
        }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    if given.built_in {
        let outcome = app.dispatch(Command::SetTemplate(SetTemplate {
            kind,
            template: None,
        }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let view = app.template_view(&TemplateQuery { kind })?;
    let mut said = String::new();
    for (path, content) in [
        (
            given.save,
            view.own
                .as_ref()
                .map_or(view.built_in.as_str(), |own| own.content.as_str()),
        ),
        (given.save_built_in, view.built_in.as_str()),
    ] {
        if let Some(path) = path {
            std::fs::write(path, content)
                .map_err(|error| usage(format!("could not write {}: {error}", path.display())))?;
            let _ = writeln!(said, "Wrote {}.", path.display());
        }
    }
    print(json, &view, || said + &render_template(&view));
    Ok(())
}

fn render_template(view: &TemplateView) -> String {
    match &view.own {
        Some(own) => format!(
            "Documents are set with the book's own template, {}, kept since {}.\n",
            own.file_name,
            day_in(&own.added_at, &TimeZone::system())
        ),
        None => "Documents are set with the template Grev comes with.\n".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read_from_its_parts() {
        let Ok(line) = line_of("Design work; 10; 85; Income:Services; SEA") else {
            panic!("a line of five parts is read");
        };
        assert_eq!(line.description, "Design work");
        assert_eq!((line.quantity.as_str(), line.price.as_str()), ("10", "85"));
        assert_eq!(
            (line.account.as_str(), line.tax_code.as_str()),
            ("Income:Services", "SEA")
        );
        assert!(!line.card);
        let Ok(card) = line_of("Train;1;40;Expenses:Transport;;card") else {
            panic!("a line paid by card is read");
        };
        assert!(card.card);
        assert!(line_of("Only a description").is_err());
    }

    /// The first day and the last of a line as typed, or what refused it.
    fn days(text: &str) -> Result<(Option<String>, Option<String>), String> {
        line_of(text)
            .map(|line| (line.period_from, line.period_to))
            .map_err(|failure| match failure {
                Failure::Usage(why) => why,
                _ => "not a usage failure".to_owned(),
            })
    }

    fn day(text: &str) -> Option<String> {
        Some(text.to_owned())
    }

    #[test]
    fn the_days_a_line_was_for_follow_its_tax_code() {
        assert_eq!(
            days("Deliveries;20;2;Income:Sales;SEA;for 2027-01-04 to 2027-01-08"),
            Ok((day("2027-01-04"), day("2027-01-08")))
        );
        // One day is both the first and the last.
        assert_eq!(
            days("Deliveries;20;2;;;for 2027-01-04"),
            Ok((day("2027-01-04"), day("2027-01-04")))
        );
        assert_eq!(
            days("Deliveries;20;2;;;from 2027-01-04"),
            Ok((day("2027-01-04"), None))
        );
        assert_eq!(
            days("Deliveries;20;2;;;until 2027-01-08"),
            Ok((None, day("2027-01-08")))
        );
        // As `--show` writes them, and each end on its own.
        assert_eq!(
            days("Deliveries;20;2;;;From 2027-01-04 to 2027-01-08"),
            Ok((day("2027-01-04"), day("2027-01-08")))
        );
        assert_eq!(
            days("Deliveries;20;2;;;from 2027-01-04;until 2027-01-08"),
            Ok((day("2027-01-04"), day("2027-01-08")))
        );
        assert_eq!(days("Deliveries;20;2;Income:Sales;SEA"), Ok((None, None)));

        // Beside a voucher's card, in either order.
        for text in [
            "Train;1;40;Expenses:Transport;;card;for 2027-01-14",
            "Train;1;40;Expenses:Transport;;for 2027-01-14;card",
        ] {
            let Ok(line) = line_of(text) else {
                panic!("{text} is read");
            };
            assert!(line.card, "{text}");
            assert_eq!(line.period_from, day("2027-01-14"), "{text}");
        }
    }

    #[test]
    fn days_that_cannot_be_read_are_refused_saying_why() {
        let refused = |text: &str| days(text).expect_err(text);
        assert!(
            refused("Deliveries;20;2;;;for 2027-13-01").contains("`2027-13-01` is not a day"),
            "an impossible month"
        );
        assert!(
            refused("Deliveries;20;2;;;for 04/01/2027").contains("give it as YYYY-MM-DD"),
            "a day written another way"
        );
        assert!(
            refused("Deliveries;20;2;;;cash").contains("neither `card` nor the days it was for"),
            "a part that is neither"
        );
        assert!(
            refused("Deliveries;20;2;;;for 2027-01-04 2027-01-08")
                .contains("neither `card` nor the days it was for"),
            "two days with no `to` between them"
        );
        assert!(
            refused("Deliveries;20;2;;;for 2027-01-04;from 2027-01-05")
                .contains("gives the days it was for twice"),
            "a first day given twice"
        );
    }

    #[test]
    fn a_document_s_page_says_the_days_each_line_was_for_as_they_are_typed() {
        assert_eq!(
            days_words(Some("2027-01-04"), Some("2027-01-08")).as_deref(),
            Some("For 2027-01-04 to 2027-01-08")
        );
        assert_eq!(
            days_words(Some("2027-01-04"), Some("2027-01-04")).as_deref(),
            Some("For 2027-01-04")
        );
        assert_eq!(
            days_words(Some("2026-12-18"), None).as_deref(),
            Some("From 2026-12-18")
        );
        assert_eq!(
            days_words(None, Some("2027-01-08")).as_deref(),
            Some("Until 2027-01-08")
        );
        assert_eq!(days_words(None, None), None);
        // What the page says reads back as the same days.
        for (from, to) in [("2027-01-04", "2027-01-08"), ("2027-01-04", "2027-01-04")] {
            let said = days_words(Some(from), Some(to)).unwrap_or_default();
            assert_eq!(
                days(&format!("Deliveries;20;2;;;{said}")),
                Ok((day(from), day(to)))
            );
        }
    }
}
