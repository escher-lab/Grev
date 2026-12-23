//! Payments and open items at a terminal: money received and paid, and refunds, settling what
//! they pay for; credits set against what they settle, and taken apart again; what is still
//! open; and ageing.

use std::fmt::Write as _;
use std::path::Path;

use books_app::api::{
    AccountRef, AgeBasis, AgeingQuery, AgeingRow, AgeingView, Allocate, BusinessSort, Command,
    InvoiceSide, OpenItemKind, OpenItemView, OpenItemsQuery, OpenItemsView, PaymentDraftQuery,
    PaymentKind, PaymentOwed, PaymentShare, RecordPayment, Unallocate,
};
use books_domain::{Amount, Scale};

use crate::business::{owed_accounts, owed_accounts_made};
use crate::{Failure, open, print, render_outcome, widest};

fn usage(what: impl Into<String>) -> Failure {
    Failure::Usage(what.into())
}

/// What `books pay` was given.
pub(crate) struct PayArguments<'a> {
    /// Who the money came from, or went to.
    pub from: Option<&'a str>,
    pub to: Option<&'a str>,
    /// Money paid back: by a supplier, or to a customer.
    pub refund: bool,
    pub amount: &'a str,
    pub account: Option<&'a str>,
    pub date: Option<&'a str>,
    /// What it settles, each as `reference[:amount[:discount]]`.
    pub settles: &'a [String],
    /// Leave it all on account.
    pub on_account: bool,
    pub write_off: Option<&'a str>,
    pub rate: Option<&'a str>,
    pub number: Option<&'a str>,
    pub description: Option<&'a str>,
}

/// An item asked for: a document's number or a transaction's id, with how much of it, and of
/// that the discount taken, where given.
struct Wanted {
    reference: String,
    amount: Option<String>,
    discount: Option<String>,
}

fn wanted_of(text: &str) -> Result<Wanted, Failure> {
    let mut parts = text.split(':').map(str::trim);
    let reference = parts.next().unwrap_or_default().to_owned();
    if reference.is_empty() {
        return Err(usage(format!(
            "`{text}` names nothing: give a number or a transaction's id, then :amount"
        )));
    }
    let mut next = || {
        parts
            .next()
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
    };
    let amount = next();
    let discount = next();
    Ok(Wanted {
        reference,
        amount,
        discount,
    })
}

/// Whether an item is the one a reference names: by its transaction, its document or its
/// number.
fn names(item: &OpenItemView, reference: &str) -> bool {
    item.transaction == reference
        || item.invoice.as_deref() == Some(reference)
        || (!item.number.is_empty() && item.number.eq_ignore_ascii_case(reference))
}

/// The one item a reference names among those given.
fn one_named<'a>(
    items: impl IntoIterator<Item = &'a OpenItemView>,
    reference: &str,
    whose: &str,
) -> Result<&'a OpenItemView, Failure> {
    let found: Vec<&OpenItemView> = items
        .into_iter()
        .filter(|item| names(item, reference))
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(usage(format!(
            "nothing open{whose} is numbered `{reference}`"
        ))),
        _ => Err(usage(format!(
            "`{reference}` names more than one open item{whose}: give its transaction's id"
        ))),
    }
}

/// What tells an account from the others a payment could go through: its currency, or its path
/// where another is in the same one.
fn told_apart(account: &AccountRef, among: &[PaymentOwed]) -> String {
    let alike = among
        .iter()
        .filter(|owed| owed.account.commodity.id == account.commodity.id)
        .count();
    if alike > 1 {
        account.path.clone()
    } else {
        account.commodity.code.clone()
    }
}

/// Records a payment or refund, settling what it is for: the items asked for, or as the app
/// proposes, or nothing.
pub(crate) fn pay(dir: &Path, json: bool, given: &PayArguments<'_>) -> Result<(), Failure> {
    let (contact, kind) = match (given.from, given.to, given.refund) {
        (Some(contact), None, false) => (contact, PaymentKind::Received),
        (Some(contact), None, true) => (contact, PaymentKind::RefundFromThem),
        (None, Some(contact), false) => (contact, PaymentKind::Paid),
        (None, Some(contact), true) => (contact, PaymentKind::RefundToThem),
        _ => {
            return Err(usage(
                "say who the money came from, with --from, or went to, with --to",
            ));
        }
    };
    if given.on_account && !given.settles.is_empty() {
        return Err(usage(
            "--on-account settles nothing yet: leave out --for, or --on-account",
        ));
    }
    let wanted = given
        .settles
        .iter()
        .map(|text| wanted_of(text))
        .collect::<Result<Vec<_>, _>>()?;
    let mut app = open(dir)?;
    let query = |through: Option<&AccountRef>, items: Vec<String>| PaymentDraftQuery {
        contact: contact.to_owned(),
        kind,
        date: given.date.map(str::to_owned),
        amount: Some(given.amount.to_owned()),
        account: given.account.map(str::to_owned),
        owed_account: through.map(|account| account.id.clone()),
        transaction: None,
        line: None,
        items,
        rate: given.rate.map(str::to_owned),
        write_off: given.write_off.map(str::to_owned),
    };
    let draft = app.payment_draft(&query(None, Vec::new()))?;
    // The day given, or today.
    let date = draft.date.clone();
    let account = given
        .account
        .map(str::to_owned)
        .or_else(|| draft.account.as_ref().map(|account| account.path.clone()))
        .ok_or_else(|| usage("say which account the money went through: --account"))?;

    // What was asked for may be open in any account the payment could go through. Where there
    // is none, recording it says what is wrong.
    let mut open_with: Vec<OpenItemView> = Vec::new();
    if !wanted.is_empty() {
        for owed in &draft.owed_accounts {
            let there = app.payment_draft(&query(Some(&owed.account), Vec::new()))?;
            open_with.extend(there.items.into_iter().map(|item| item.item));
        }
    }
    let mut asked: Vec<&OpenItemView> = Vec::new();
    if !draft.owed_accounts.is_empty() {
        let whose = format!(" with {}", draft.contact.name);
        for want in &wanted {
            let item = one_named(&open_with, &want.reference, &whose)?;
            if let Some(first) = asked.first()
                && first.account.id != item.account.id
            {
                return Err(usage(format!(
                    "one payment cannot settle both `{}`, in {}, and `{}`, in {}: record a \
                     payment for each",
                    wanted[0].reference,
                    told_apart(&first.account, &draft.owed_accounts),
                    want.reference,
                    told_apart(&item.account, &draft.owed_accounts),
                )));
            }
            asked.push(item);
        }
    }
    let proposed = match asked.first() {
        Some(first) => {
            let items = asked.iter().map(|item| item.transaction.clone()).collect();
            app.payment_draft(&query(Some(&first.account), items))?
        }
        None => draft,
    };

    // What it settles: nothing; what was asked for, the app's shares where no amount was
    // given; or everything the app proposes. Each is in the currency it is owed in, with what
    // the item goes by.
    let called = |item: &OpenItemView| item.kind.named(&item.number, &item.date);
    let mut shares: Vec<(String, PaymentShare)> = Vec::new();
    if proposed.problem.is_none() && !given.on_account {
        let share_of = |txn: &str| {
            proposed
                .items
                .iter()
                .find(|item| item.item.transaction == txn)
        };
        if asked.is_empty() {
            for item in proposed.items.iter().filter(|item| !item.share.is_empty()) {
                shares.push((
                    called(&item.item),
                    PaymentShare {
                        item: item.item.transaction.clone(),
                        amount: item.share.clone(),
                        discount: if item.take_discount {
                            item.discount.clone()
                        } else {
                            String::new()
                        },
                    },
                ));
            }
        }
        for (want, txn) in wanted
            .iter()
            .zip(asked.iter().map(|item| &item.transaction))
        {
            let Some(item) = share_of(txn) else {
                continue;
            };
            // Figures typed are written the currency's way, where they can be read.
            let written = |text: &str| {
                Scale::new(item.item.currency.scale)
                    .ok()
                    .and_then(|scale| {
                        Amount::parse_decimal(text, scale)
                            .ok()
                            .map(|amount| amount.to_decimal(scale))
                    })
                    .unwrap_or_else(|| text.to_owned())
            };
            let share = match &want.amount {
                Some(amount) => PaymentShare {
                    item: txn.clone(),
                    amount: written(amount),
                    discount: want.discount.as_deref().map(written).unwrap_or_default(),
                },
                None if item.share.is_empty() => {
                    return Err(usage(format!(
                        "the money is all shared out before `{}`: give it an amount",
                        want.reference
                    )));
                }
                None => PaymentShare {
                    item: txn.clone(),
                    amount: item.share.clone(),
                    discount: if item.take_discount {
                        item.discount.clone()
                    } else {
                        String::new()
                    },
                },
            };
            shares.push((called(&item.item), share));
        }
    }

    // Money on account goes to the account in the contact's own currency.
    let through = proposed.owed_account.as_ref().filter(|_| !given.on_account);
    let before = owed_accounts(&app)?;
    let outcome = app.dispatch(Command::RecordPayment(Box::new(RecordPayment {
        contact: contact.to_owned(),
        kind,
        date,
        account: account.clone(),
        amount: given.amount.to_owned(),
        owed_account: through.map(|account| account.id.clone()),
        shares: shares.iter().map(|(_, share)| share.clone()).collect(),
        write_off: given.write_off.unwrap_or_default().to_owned(),
        rate: given.rate.map(str::to_owned),
        number: given.number.unwrap_or_default().to_owned(),
        description: given.description.unwrap_or_default().to_owned(),
        line: None,
    })))?;
    let made = owed_accounts_made(&app, &before)?;
    print(json, &outcome, || {
        let mut text = render_outcome(&outcome);
        let _ = writeln!(text, "Through {account}.");
        text.push_str(&made);
        if shares.is_empty() {
            text.push_str("It settles nothing yet: all of it waits on account.\n");
        }
        let code = proposed
            .currency
            .as_ref()
            .map_or("", |currency| currency.code.as_str());
        for (item, share) in &shares {
            let _ = write!(text, "  Settles {item}: {} {code}", share.amount);
            if !share.discount.is_empty() {
                let _ = write!(text, ", a discount of {} {code} taken", share.discount);
            }
            text.push('\n');
        }
        // What the app could not weigh up: it proposes for one account at a time.
        let beside: Vec<String> = proposed
            .owed_accounts
            .iter()
            .filter(|owed| owed.items > 0 && Some(&owed.account) != through)
            .map(|owed| {
                let items = if owed.items == 1 { "item" } else { "items" };
                let place = told_apart(&owed.account, &proposed.owed_accounts);
                format!("{} {items} in {place}", owed.items)
            })
            .collect();
        if through.is_some() && wanted.is_empty() && !beside.is_empty() {
            let _ = writeln!(
                text,
                "Also open with them: {}. Say with --for what a payment is for.",
                beside.join(", ")
            );
        }
        text
    });
    Ok(())
}

/// Sets a credit or payment against what it settles, or takes allocations apart by id.
pub(crate) fn allocate(
    dir: &Path,
    json: bool,
    from: Option<&str>,
    to: &[String],
    release: &[String],
) -> Result<(), Failure> {
    let mut app = open(dir)?;
    if !release.is_empty() {
        if from.is_some() || !to.is_empty() {
            return Err(usage(
                "--release takes allocations apart by id: give nothing else with it",
            ));
        }
        let outcome = app.dispatch(Command::Unallocate(Unallocate {
            ids: release.to_vec(),
        }))?;
        print(json, &outcome, || render_outcome(&outcome));
        return Ok(());
    }
    let from = from.ok_or_else(|| {
        usage("say what to set against others: a credit's or payment's number, or its transaction")
    })?;
    if to.is_empty() {
        return Err(usage("say what it settles with --to, once for each"));
    }
    let open = app.open_items_view(&OpenItemsQuery {
        contact: None,
        side: None,
        on: None,
        settled: false,
    })?;
    let source = one_named(&open.items, from, "")?;
    let scale = Scale::new(source.currency.scale).map_err(|error| usage(error.to_string()))?;
    let minor = |text: &str| {
        Amount::parse_decimal(text, scale)
            .map(|amount| amount.minor().abs())
            .map_err(|error| usage(format!("`{text}`: {error}")))
    };
    let credit = source.open.starts_with('-');
    let whose = format!(" with {} to set it against", source.contact_name);
    let mut left = minor(&source.open)?;
    let mut shares = Vec::with_capacity(to.len());
    for text in to {
        let want = wanted_of(text)?;
        let target = one_named(
            open.items.iter().filter(|item| {
                item.contact == source.contact
                    && item.account.id == source.account.id
                    && item.open.starts_with('-') != credit
            }),
            &want.reference,
            &whose,
        )?;
        let amount = match want.amount {
            Some(amount) => amount,
            None => {
                let share = minor(&target.open)?.min(left);
                if share == 0 {
                    return Err(usage(format!(
                        "nothing of {from} is left to set against `{}`",
                        want.reference
                    )));
                }
                Amount::from_minor(share).to_decimal(scale)
            }
        };
        left -= minor(&amount)?.min(left);
        shares.push(PaymentShare {
            item: target.transaction.clone(),
            amount,
            discount: String::new(),
        });
    }
    let outcome = app.dispatch(Command::Allocate(Allocate {
        from: source.transaction.clone(),
        account: None,
        to: shares,
    }))?;
    print(json, &outcome, || render_outcome(&outcome));
    Ok(())
}

pub(crate) fn kind_words(kind: OpenItemKind) -> &'static str {
    match kind {
        OpenItemKind::Invoice => "Invoice",
        OpenItemKind::CreditNote => "Credit note",
        OpenItemKind::Bill => "Bill",
        OpenItemKind::SupplierCredit => "Supplier's credit",
        OpenItemKind::Voucher => "Expense voucher",
        OpenItemKind::Payment => "Payment",
        OpenItemKind::Refund => "Refund",
        OpenItemKind::Other => "Other",
    }
}

/// Lists what is still open: everyone's or one contact's, on one side or both.
pub(crate) fn open_items(
    dir: &Path,
    json: bool,
    contact: Option<&str>,
    side: Option<InvoiceSide>,
    on: Option<&str>,
    settled: bool,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.open_items_view(&OpenItemsQuery {
        contact: contact.map(str::to_owned),
        side,
        on: on.map(str::to_owned),
        settled,
    })?;
    print(json, &view, || render_open_items(&view));
    Ok(())
}

fn render_open_items(view: &OpenItemsView) -> String {
    if view.items.is_empty() {
        return format!("Nothing is open on {}.\n", view.on);
    }
    let mut out = format!("Open on {}\n\n", view.on);
    let name = widest(view.items.iter().map(|item| item.contact_name.as_str())).max(4);
    let kind = widest(view.items.iter().map(|item| kind_words(item.kind))).max(4);
    let number = widest(view.items.iter().map(|item| item.number.as_str())).max(6);
    let amount = widest(view.items.iter().map(|item| item.amount.as_str())).max(6);
    let open = widest(view.items.iter().map(|item| item.open.as_str())).max(4);
    let _ = writeln!(
        out,
        "{:<name$}  {:<kind$}  {:<number$}  {:<10}  {:<10}  {:>amount$}  {:>open$}",
        "With", "Kind", "Number", "Date", "Due", "Amount", "Open"
    );
    for item in &view.items {
        let late = if item.overdue {
            format!("  {} days overdue", item.days_overdue)
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "{:<name$}  {:<kind$}  {:<number$}  {:<10}  {:<10}  {:>amount$}  {:>open$} {}{late}",
            item.contact_name,
            kind_words(item.kind),
            item.number,
            item.date,
            item.due_date.as_deref().unwrap_or("-"),
            item.amount,
            item.open,
            item.currency.code,
        );
    }
    out
}

/// What is open on a day, by contact, in buckets of days past due or since issued.
pub(crate) fn ageing(
    dir: &Path,
    json: bool,
    purchases: bool,
    on: Option<&str>,
    by_date: bool,
) -> Result<(), Failure> {
    let app = open(dir)?;
    let view = app.ageing_view(&AgeingQuery {
        side: if purchases {
            InvoiceSide::Purchases
        } else {
            InvoiceSide::Sales
        },
        on: on.map(str::to_owned),
        basis: if by_date {
            AgeBasis::Issued
        } else {
            AgeBasis::Due
        },
        sort: BusinessSort::Name,
    })?;
    print(json, &view, || render_ageing(&view));
    Ok(())
}

fn render_ageing(view: &AgeingView) -> String {
    let what = match view.side {
        InvoiceSide::Sales => "Owed to you",
        InvoiceSide::Purchases => "You owe",
    };
    let basis = match view.basis {
        AgeBasis::Due => "days past due",
        AgeBasis::Issued => "days since issued",
    };
    let mut out = format!("{what} on {}, by {basis}\n", view.on);
    if view.groups.is_empty() {
        out.push_str("\nNothing is open.\n");
        return out;
    }
    let headings = [
        match view.basis {
            AgeBasis::Due => "Not yet due",
            AgeBasis::Issued => "Today",
        },
        "1 to 30",
        "31 to 60",
        "61 to 90",
        "Over 90",
        "Credit",
        "Total",
    ];
    for group in &view.groups {
        let label = |row: &AgeingRow| {
            if row.contact_name.is_empty() {
                "(no contact)".to_owned()
            } else {
                row.contact_name.clone()
            }
        };
        let mut rows: Vec<(String, &AgeingRow)> =
            group.rows.iter().map(|row| (label(row), row)).collect();
        rows.push(("Total".to_owned(), &group.total));
        let name = widest(rows.iter().map(|(label, _)| label.as_str())).max(4);
        let figures = |row: &AgeingRow| -> Vec<String> {
            row.buckets
                .iter()
                .cloned()
                .chain([row.credit.clone(), row.total.clone()])
                .collect()
        };
        let widths: Vec<usize> = headings
            .iter()
            .enumerate()
            .map(|(place, heading)| {
                rows.iter()
                    .map(|(_, row)| figures(row).get(place).map_or(0, String::len))
                    .max()
                    .unwrap_or(0)
                    .max(heading.len())
            })
            .collect();
        let _ = writeln!(out, "\nIn {}", group.currency.code);
        let mut line = format!("{:<name$}", "With");
        for (heading, width) in headings.iter().zip(&widths) {
            let _ = write!(line, "  {heading:>width$}");
        }
        let _ = writeln!(out, "{line}");
        for (label, row) in &rows {
            let mut line = format!("{label:<name$}");
            for (figure, width) in figures(row).iter().zip(&widths) {
                let _ = write!(line, "  {figure:>width$}");
            }
            let _ = writeln!(out, "{line}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_asked_for_is_read_from_its_parts() {
        let Ok(whole) = wanted_of("INV-2027-0012") else {
            panic!("a number alone is read");
        };
        assert_eq!(whole.reference, "INV-2027-0012");
        assert!(whole.amount.is_none() && whole.discount.is_none());
        let Ok(part) = wanted_of(" INV-2027-0012 : 500 : 10 ") else {
            panic!("a number with an amount and a discount is read");
        };
        assert_eq!(
            (part.amount.as_deref(), part.discount.as_deref()),
            (Some("500"), Some("10"))
        );
        assert!(wanted_of(":500").is_err());
    }
}
