//! ISO 20022 cash management messages: CAMT.053 statements, and the CAMT.052 reports and
//! CAMT.054 notifications whose entries are written the same way.
//!
//! Banks send many versions of these messages. They differ in namespace, and in a few
//! places where a name moved one level down (`Pty` around a party's name, `Cd` inside a
//! status), so elements are matched by their local names and both places are looked in.

use books_domain::Date;

use super::text::{self, DecimalMark, Marks};
use super::xml::{self, Element};
use super::{Balance, Format, LineProblem, Note, Statement, StatementError, StatementLine};

pub(super) fn read(text: &str, part: usize) -> Result<Statement, StatementError> {
    let root = xml::parse(text).map_err(|detail| StatementError::Damaged { detail })?;
    let mut found = Vec::new();
    for name in ["Stmt", "Rpt", "Ntfctn"] {
        root.find_all(name, &mut found);
    }
    if found.is_empty() {
        return Err(StatementError::Unrecognised);
    }

    // Daily statements for one account read as one; other accounts are other parts.
    let mut groups: Vec<(Option<String>, Vec<&Element>)> = Vec::new();
    for statement in found {
        let account = statement
            .text_at(&["Acct", "Id", "IBAN"])
            .or_else(|| statement.text_at(&["Acct", "Id", "Othr", "Id"]))
            .map(|id| id.replace(' ', ""));
        match groups.iter_mut().find(|(seen, _)| *seen == account) {
            Some((_, members)) => members.push(statement),
            None => groups.push((account, vec![statement])),
        }
    }
    let statements = groups
        .into_iter()
        .map(|(account, members)| account_statement(account, &members))
        .collect();
    super::choose(statements, part)
}

fn account_statement(account: Option<String>, members: &[&Element]) -> Statement {
    let mut statement = Statement::new(Format::Camt);
    statement.account = account;
    let mut entry = 0_u32;
    let mut pending = 0_u32;
    let mut zero = 0_u32;
    for member in members {
        if statement.currency.is_none() {
            // The account's currency, or failing that the one its figures are given in.
            statement.currency = member
                .text_at(&["Acct", "Ccy"])
                .or_else(|| {
                    member
                        .children_named("Bal")
                        .chain(member.children_named("Ntry"))
                        .find_map(|holder| holder.child("Amt")?.attribute("Ccy"))
                })
                .map(str::to_owned);
        }
        let from = member
            .text_at(&["FrToDt", "FrDtTm"])
            .and_then(text::iso_date);
        let to = member
            .text_at(&["FrToDt", "ToDtTm"])
            .and_then(text::iso_date);
        statement.widen(from, to);

        for balance in member.children_named("Bal") {
            let code = balance
                .text_at(&["Tp", "CdOrPrtry", "Cd"])
                .or_else(|| balance.text_at(&["Tp", "CdOrPrtry", "Prtry"]))
                .unwrap_or_default();
            let Some(amount) = signed(balance) else {
                continue;
            };
            let date = date_of(balance, "Dt");
            let read = Balance { amount, date };
            match code {
                // The opening balance of the earliest statement, and the closing of the
                // latest.
                "OPBD" | "PRCD" if statement.opening.is_none() => statement.opening = Some(read),
                "CLBD" => statement.closing = Some(read),
                _ => {}
            }
        }

        for found in member.children_named("Ntry") {
            entry += 1;
            let status = found
                .text_at(&["Sts", "Cd"])
                .or_else(|| found.text_at(&["Sts"]))
                .unwrap_or("BOOK");
            if status != "BOOK" {
                pending += 1;
                continue;
            }
            match entry_lines(found, entry) {
                Ok(lines) if lines.is_empty() => zero += 1,
                Ok(lines) => statement.lines.extend(lines),
                Err(problem) => statement.problems.push(problem),
            }
        }
    }
    statement.add_note(Note::PENDING_LEFT_OUT, pending);
    statement.add_note(Note::ZERO_LEFT_OUT, zero);
    statement.finish();
    statement
}

/// An entry's lines: one, or one for each of its details when it books several payments
/// together and says how much each was.
fn entry_lines(found: &Element, entry: u32) -> Result<Vec<StatementLine>, LineProblem> {
    let written = found.text_at(&["Amt"]).unwrap_or_default();
    let amount = signed(found).ok_or_else(|| LineProblem::amount(entry, written))?;
    let date = date_of(found, "BookgDt")
        .or_else(|| date_of(found, "ValDt"))
        .ok_or_else(|| {
            LineProblem::date(entry, found.text_at(&["BookgDt", "Dt"]).unwrap_or_default())
        })?;
    let value_date = date_of(found, "ValDt");
    let reference = found
        .text_at(&["AcctSvcrRef"])
        .or_else(|| found.text_at(&["NtryRef"]))
        .map(str::to_owned);
    let kind = bank_code(found);

    let mut details: Vec<&Element> = Vec::new();
    for group in found.children_named("NtryDtls") {
        details.extend(group.children_named("TxDtls"));
    }
    let amounts: Vec<Option<String>> = details
        .iter()
        .map(|detail| {
            let written = detail
                .at(&["AmtDtls", "TxAmt", "Amt"])
                .or_else(|| detail.at(&["Amt"]))?;
            let indicator = detail
                .text_at(&["CdtDbtInd"])
                .or_else(|| found.text_at(&["CdtDbtInd"]))
                .unwrap_or_default();
            direct(written.text.trim(), indicator)
        })
        .collect();
    let split = details.len() > 1 && amounts.iter().all(Option::is_some);

    let base = StatementLine {
        bank_id: reference.clone(),
        date,
        value_date,
        amount: amount.clone(),
        payee: String::new(),
        memo: String::new(),
        number: None,
        kind,
        category: None,
        entry,
    };
    if !split {
        let mut line = base;
        describe(&mut line, details.first().copied(), found);
        return Ok(if text::is_zero(&line.amount) {
            Vec::new()
        } else {
            vec![line]
        });
    }
    let mut lines = Vec::with_capacity(details.len());
    for (index, (detail, amount)) in details.iter().zip(amounts).enumerate() {
        let Some(amount) = amount else { continue };
        if text::is_zero(&amount) {
            continue;
        }
        let own = detail
            .text_at(&["Refs", "AcctSvcrRef"])
            .map(str::to_owned)
            .or_else(|| reference.as_ref().map(|id| format!("{id}/{}", index + 1)));
        let mut line = StatementLine {
            bank_id: own,
            amount,
            ..base.clone()
        };
        describe(&mut line, Some(detail), found);
        lines.push(line);
    }
    Ok(lines)
}

/// Fills in who the payment was to or from, and what for.
fn describe(line: &mut StatementLine, detail: Option<&Element>, found: &Element) {
    let money_out = line.amount.starts_with('-');
    if let Some(detail) = detail {
        let parties = detail.child("RltdPties");
        let other = if money_out { "Cdtr" } else { "Dbtr" };
        let ultimate = if money_out { "UltmtCdtr" } else { "UltmtDbtr" };
        let name = parties.and_then(|parties| {
            [other, ultimate].iter().find_map(|role| {
                parties
                    .text_at(&[role, "Nm"])
                    .or_else(|| parties.text_at(&[role, "Pty", "Nm"]))
            })
        });
        line.payee = text::tidy(name.unwrap_or_default());
        let unstructured: Vec<&str> = detail
            .child("RmtInf")
            .map(|info| {
                info.children_named("Ustrd")
                    .map(|part| part.text.trim())
                    .filter(|part| !part.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let memo = if unstructured.is_empty() {
            detail
                .text_at(&["RmtInf", "Strd", "CdtrRefInf", "Ref"])
                .or_else(|| detail.text_at(&["AddtlTxInf"]))
                .unwrap_or_default()
                .to_owned()
        } else {
            unstructured.join(" ")
        };
        line.memo = text::tidy(&memo);
        line.number = detail.text_at(&["Refs", "ChqNb"]).map(str::to_owned);
    }
    let extra = found.text_at(&["AddtlNtryInf"]).unwrap_or_default();
    if line.payee.is_empty() {
        line.payee = text::tidy(extra);
    } else if line.memo.is_empty() {
        line.memo = text::tidy(extra);
    }
}

/// An amount with the sign its `CdtDbtInd` gives it: money out, `DBIT`, is negative.
fn signed(holder: &Element) -> Option<String> {
    direct(
        holder.text_at(&["Amt"])?,
        holder.text_at(&["CdtDbtInd"]).unwrap_or_default(),
    )
}

fn direct(written: &str, indicator: &str) -> Option<String> {
    let size = text::decimal(written, Marks::Known(DecimalMark::Point))?;
    let size = size.trim_start_matches('-').to_owned();
    Some(if indicator == "DBIT" {
        text::negate(&size)
    } else {
        size
    })
}

/// A date element's date, written as `Dt` or `DtTm` inside it.
fn date_of(holder: &Element, name: &str) -> Option<Date> {
    holder
        .text_at(&[name, "Dt"])
        .or_else(|| holder.text_at(&[name, "DtTm"]))
        .and_then(text::iso_date)
}

/// The bank's code for the kind of entry: domain, family and sub-family, or its own.
fn bank_code(found: &Element) -> Option<String> {
    let code = found.child("BkTxCd")?;
    let parts: Vec<&str> = [
        code.text_at(&["Domn", "Cd"]),
        code.text_at(&["Domn", "Fmly", "Cd"]),
        code.text_at(&["Domn", "Fmly", "SubFmlyCd"]),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        code.text_at(&["Prtry", "Cd"]).map(str::to_owned)
    } else {
        Some(parts.join("/"))
    }
}
