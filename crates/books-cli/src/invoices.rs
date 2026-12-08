//! Business documents at a terminal: invoices and credit notes written, issued, credited,
//! cancelled and marked as sent; bills, supplier credits and expense vouchers entered and
//! reopened; and lists of each.

use std::fmt::Write as _;
use std::path::Path;

use books_app::App;
use books_app::api::{
    CancelInvoice, Command, CommandResult, InvoiceKind, InvoiceLineInput, InvoicePage, InvoiceRef,
    InvoiceSide, InvoiceState, InvoicesQuery, InvoicesView, IssueInvoice, IssuePreview, MarkSent,
    SaveInvoice,
};

use crate::{Failure, open, print, render_outcome, widest};

fn usage(what: impl Into<String>) -> Failure {
    Failure::Usage(what.into())
}

/// What `books invoice`, `books bill` or `books voucher` was given.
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
}

/// A line as typed: `description;quantity;price;account;tax code`, and for a voucher `;card`
/// for a line paid with the company card. Only the description and price are needed.
fn line_of(text: &str) -> Result<InvoiceLineInput, Failure> {
    let parts: Vec<&str> = text.split(';').map(str::trim).collect();
    if parts.len() < 3 {
        return Err(usage(format!(
            "`{text}` is not a line: give description;quantity;price;account;tax code"
        )));
    }
    let part = |at: usize| parts.get(at).copied().unwrap_or_default().to_owned();
    Ok(InvoiceLineInput {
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
        card: part(5).eq_ignore_ascii_case("card"),
    })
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
    let sales = family == InvoiceKind::Invoice;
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
        let lines = given
            .lines
            .iter()
            .map(|line| line_of(line))
            .collect::<Result<Vec<_>, _>>()?;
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
        })))?;
        let CommandResult::InvoiceSaved(made) = &outcome.result else {
            print(json, &outcome, || render_outcome(&outcome));
            return Ok(());
        };
        if given.post.is_none() {
            print(json, &outcome, || {
                format!(
                    "{}Its id is {}; post it with --{} {}.\n",
                    render_outcome(&outcome),
                    made.id,
                    if sales { "issue" } else { "enter" },
                    made.id
                )
            });
            return Ok(());
        }
        return post(&mut app, json, sales, &made.id, given.rate);
    }
    match given.post {
        Some(reference) if !reference.is_empty() => {
            post(&mut app, json, sales, reference, given.rate)
        }
        _ => Err(usage(
            "say what to do: --new, --show, --preview, --issue or --enter, --delete, --mark-sent or --reopen",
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
    let request = IssueInvoice {
        id: reference.to_owned(),
        rate: rate.map(str::to_owned),
    };
    let outcome = app.dispatch(if sales {
        Command::IssueInvoice(request)
    } else {
        Command::PostBill(request)
    })?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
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
        currency: Some(credited.currency.code.clone()),
        prices_include_tax: Some(credited.prices_include_tax),
        terms: None,
        their_number: String::new(),
        order_ref: credited.order_ref.clone(),
        buyer_ref: credited.buyer_ref.clone(),
        notes: String::new(),
        memo: String::new(),
        credits: Some(credited.id.clone()),
        lines: Vec::new(),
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

/// Lists the documents of one side.
pub(crate) fn invoices(
    dir: &Path,
    json: bool,
    purchases: bool,
    state: Option<&str>,
    contact: Option<&str>,
    search: Option<&str>,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let state = match state {
        None => None,
        Some("draft") => Some(InvoiceState::Draft),
        Some("issued" | "entered") => Some(InvoiceState::Issued),
        Some("cancelled") => Some(InvoiceState::Cancelled),
        Some(other) => {
            return Err(usage(format!(
                "`{other}` is not a state: say draft, issued, entered or cancelled"
            )));
        }
    };
    let view = app.invoices_view(&InvoicesQuery {
        side: if purchases {
            InvoiceSide::Purchases
        } else {
            InvoiceSide::Sales
        },
        kind: None,
        state,
        contact: contact.map(str::to_owned),
        search: search.unwrap_or_default().to_owned(),
    })?;
    print(json, &view, || render_list(&view));
    Ok(())
}

fn kind_words(kind: InvoiceKind) -> &'static str {
    match kind {
        InvoiceKind::Invoice => "Invoice",
        InvoiceKind::CreditNote => "Credit note",
        InvoiceKind::Bill => "Bill",
        InvoiceKind::SupplierCredit => "Supplier's credit",
        InvoiceKind::Voucher => "Expense voucher",
    }
}

fn state_words(kind: InvoiceKind, state: InvoiceState) -> &'static str {
    match (state, kind) {
        (InvoiceState::Draft, _) => "Draft",
        (InvoiceState::Issued, InvoiceKind::Invoice | InvoiceKind::CreditNote) => "Issued",
        (InvoiceState::Issued, _) => "Entered",
        (InvoiceState::Cancelled, _) => "Cancelled",
    }
}

fn render_list(view: &InvoicesView) -> String {
    let code = &view.currency.code;
    let tiles = &view.tiles;
    let mut out = match view.side {
        InvoiceSide::Sales => format!(
            "Owed to you {} {code}; overdue {} on {}; issued this month {}; drafts {}.\n\n",
            tiles.open, tiles.overdue, tiles.overdue_count, tiles.this_month, tiles.drafts
        ),
        InvoiceSide::Purchases => format!(
            "You owe {} {code}; due within seven days {}; to reimburse {}; drafts {}.\n\n",
            tiles.open, tiles.due_soon, tiles.to_reimburse, tiles.drafts
        ),
    };
    if view.invoices.is_empty() {
        out.push_str("No documents yet.\n");
        return out;
    }
    let number = widest(view.invoices.iter().map(|invoice| invoice.number.as_str())).max(6);
    let name = widest(
        view.invoices
            .iter()
            .map(|invoice| invoice.contact_name.as_str()),
    )
    .max(4);
    let total = widest(view.invoices.iter().map(|invoice| invoice.total.as_str())).max(5);
    let open = widest(view.invoices.iter().map(|invoice| invoice.open.as_str())).max(4);
    let _ = writeln!(
        out,
        "{:<number$}  {:<10}  {:<name$}  {:<10}  {:>total$}  {:>open$}  State",
        "Number", "Date", "With", "Due", "Total", "Open"
    );
    for invoice in &view.invoices {
        let number_text = if invoice.number.is_empty() {
            "(draft)"
        } else {
            invoice.number.as_str()
        };
        let mut state = state_words(invoice.kind, invoice.state).to_owned();
        if invoice.overdue {
            state.push_str(", overdue");
        }
        if invoice.sent {
            state.push_str(", sent");
        }
        // A draft is owed nothing until it is issued.
        let open_text = if invoice.state == InvoiceState::Draft {
            "-"
        } else {
            invoice.open.as_str()
        };
        let _ = writeln!(
            out,
            "{number_text:<number$}  {:<10}  {:<name$}  {:<10}  {:>total$}  {open_text:>open$}  {state}",
            invoice.date,
            invoice.contact_name,
            invoice.due_date.as_deref().unwrap_or("-"),
            invoice.total,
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
    for problem in &page.problems {
        let _ = writeln!(out, "Cannot be issued yet: {}", problem.message);
    }
    out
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
    out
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
}
