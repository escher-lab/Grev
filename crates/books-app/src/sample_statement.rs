//! A made-up bank statement for an account of a book, for showing the inbox and measuring
//! it.
//!
//! The statement covers the weeks before a day, and holds a fixed mix of lines: some for
//! transactions already in the book, as a bank shows what was typed in by hand; some from
//! shops the book already knows, for the inbox to learn from; some from places it has
//! never seen; and transfers to savings. The same seed always makes the same file.

use books_domain::{AccountId, Amount, Date};
use jiff::ToSpan;

use crate::accounts::AccountIndex;
use crate::app::App;
use crate::error::AppError;
use crate::sample::{Random, shops};

/// The forms a made-up statement can take.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SampleFormat {
    Ofx,
    Qif,
    Csv,
    Camt,
    Mt940,
}

/// What to make.
#[derive(Clone, Debug)]
pub struct StatementSpec {
    pub format: SampleFormat,
    /// How many lines.
    pub lines: u32,
    /// The same seed makes the same file.
    pub seed: u64,
    /// The account the statement is for, by path.
    pub account: String,
    /// The last day it covers.
    pub until: Date,
}

/// A statement file, and what went into it.
#[derive(Clone, Debug)]
pub struct SampleStatement {
    pub bytes: Vec<u8>,
    /// Lines for transactions already in the book.
    pub matching: u32,
    /// Lines from shops the book knows.
    pub known: u32,
    /// Lines from places the book has never seen.
    pub unknown: u32,
    pub transfers: u32,
}

/// Places a book has never seen.
const STRANGERS: &[&str] = &[
    "HARBOUR KITE SHOP",
    "LANTERN TEA ROOMS",
    "NORTHERN LIGHTS GALLERY",
    "PEBBLE BEACH SURF",
    "QUIET PINE CAMPING",
    "WILLOW BOOKBINDERS",
];

/// How many days back the statement reaches.
const DAYS: i64 = 60;

struct Line {
    date: Date,
    /// Money in positive, in cents.
    amount: i64,
    payee: String,
    id: String,
}

impl App {
    /// Makes a statement for one of the book's accounts.
    pub fn sample_statement(&self, spec: &StatementSpec) -> Result<SampleStatement, AppError> {
        let index = AccountIndex::load(self.store.read())?;
        let account: AccountId = index.resolve(&spec.account)?.account.id;
        let first = spec.until.checked_sub(DAYS.days()).unwrap_or(spec.until);

        // What the book already has in the account in those weeks, not yet reconciled.
        let entries: Vec<_> = self
            .store
            .read()
            .register(account)?
            .into_iter()
            .filter(|entry| entry.post_date >= first && entry.post_date <= spec.until)
            .filter(|entry| entry.state != books_domain::ReconcileState::Reconciled)
            .collect();

        let known = shops();
        let mut random = Random::new(spec.seed);
        let mut lines = Vec::with_capacity(spec.lines as usize);
        let mut made = SampleStatement {
            bytes: Vec::new(),
            matching: 0,
            known: 0,
            unknown: 0,
            transfers: 0,
        };
        let mut used = std::collections::HashSet::new();
        for number in 0..spec.lines {
            let roll = random.below(100);
            let date = first
                .checked_add(
                    i64::try_from(random.below(DAYS as u64 + 1))
                        .unwrap_or(0)
                        .days(),
                )
                .unwrap_or(spec.until);
            let id = format!("S{}-{number:06}", spec.seed);
            if roll < 40 && !entries.is_empty() {
                let at = random.below(entries.len() as u64) as usize;
                if used.insert(at) {
                    let entry = &entries[at];
                    made.matching += 1;
                    lines.push(Line {
                        date: entry.post_date,
                        amount: entry.quantity.minor(),
                        payee: entry.description.to_uppercase(),
                        id,
                    });
                    continue;
                }
            }
            if roll >= 95 {
                made.transfers += 1;
                lines.push(Line {
                    date,
                    amount: -random.between(10, 80) * 1_000,
                    payee: "TRANSFER TO SAVINGS".to_owned(),
                    id,
                });
            } else if roll >= 85 {
                made.unknown += 1;
                let place = STRANGERS[random.below(STRANGERS.len() as u64) as usize];
                lines.push(Line {
                    date,
                    amount: -random.between(500, 9_000),
                    payee: place.to_owned(),
                    id,
                });
            } else {
                made.known += 1;
                let shop = known[random.below(known.len() as u64) as usize];
                lines.push(Line {
                    date,
                    amount: -random.between(300, 12_000),
                    payee: shop.to_uppercase(),
                    id,
                });
            }
        }
        lines.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));

        let text = match spec.format {
            SampleFormat::Ofx => ofx(&lines, first, spec.until),
            SampleFormat::Qif => qif(&lines),
            SampleFormat::Csv => csv(&lines),
            SampleFormat::Camt => camt(&lines, first, spec.until),
            SampleFormat::Mt940 => mt940(&lines),
        };
        made.bytes = text.into_bytes();
        Ok(made)
    }
}

fn decimal(cents: i64) -> String {
    Amount::from_minor(cents)
        .to_decimal(books_domain::Scale::new(2).unwrap_or(books_domain::Scale::ZERO))
}

fn compact(date: Date) -> String {
    date.strftime("%Y%m%d").to_string()
}

fn ofx(lines: &[Line], first: Date, last: Date) -> String {
    let mut out = String::from(
        "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nSECURITY:NONE\nENCODING:USASCII\nCHARSET:1252\n\
         COMPRESSION:NONE\nOLDFILEUID:NONE\nNEWFILEUID:NONE\n\n<OFX>\n<BANKMSGSRSV1>\n<STMTTRNRS>\n\
         <TRNUID>1\n<STMTRS>\n<CURDEF>USD\n<BANKACCTFROM>\n<BANKID>999999999\n<ACCTID>SAMPLE-CHECKING\n\
         <ACCTTYPE>CHECKING\n</BANKACCTFROM>\n<BANKTRANLIST>\n",
    );
    out.push_str(&format!(
        "<DTSTART>{}\n<DTEND>{}\n",
        compact(first),
        compact(last)
    ));
    for line in lines {
        let kind = if line.amount < 0 { "DEBIT" } else { "CREDIT" };
        out.push_str(&format!(
            "<STMTTRN>\n<TRNTYPE>{kind}\n<DTPOSTED>{}\n<TRNAMT>{}\n<FITID>{}\n<NAME>{}\n</STMTTRN>\n",
            compact(line.date),
            decimal(line.amount),
            line.id,
            line.payee.replace('&', "&amp;")
        ));
    }
    out.push_str("</BANKTRANLIST>\n</STMTRS>\n</STMTTRNRS>\n</BANKMSGSRSV1>\n</OFX>\n");
    out
}

fn qif(lines: &[Line]) -> String {
    let mut out = String::from("!Type:Bank\n");
    for line in lines {
        out.push_str(&format!(
            "D{}\nT{}\nP{}\n^\n",
            line.date.strftime("%m/%d/%Y"),
            decimal(line.amount),
            line.payee
        ));
    }
    out
}

fn csv(lines: &[Line]) -> String {
    let mut out = String::from("Date,Description,Amount,Transaction ID\n");
    for line in lines {
        out.push_str(&format!(
            "{},\"{}\",{},{}\n",
            line.date,
            line.payee.replace('"', "\"\""),
            decimal(line.amount),
            line.id
        ));
    }
    out
}

fn camt(lines: &[Line], first: Date, last: Date) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt>\
         <GrpHdr><MsgId>SAMPLE</MsgId></GrpHdr><Stmt><Id>SAMPLE</Id>\
         <FrToDt><FrDtTm>{first}T00:00:00Z</FrDtTm><ToDtTm>{last}T23:59:59Z</ToDtTm></FrToDt>\
         <Acct><Id><Othr><Id>SAMPLE-CHECKING</Id></Othr></Id><Ccy>USD</Ccy></Acct>\n"
    );
    for line in lines {
        let (indicator, party) = if line.amount < 0 {
            ("DBIT", "Cdtr")
        } else {
            ("CRDT", "Dbtr")
        };
        out.push_str(&format!(
            "<Ntry><Amt Ccy=\"USD\">{}</Amt><CdtDbtInd>{indicator}</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts>\
             <BookgDt><Dt>{}</Dt></BookgDt><AcctSvcrRef>{}</AcctSvcrRef><NtryDtls><TxDtls>\
             <RltdPties><{party}><Pty><Nm>{}</Nm></Pty></{party}></RltdPties></TxDtls></NtryDtls></Ntry>\n",
            decimal(line.amount.saturating_abs()),
            line.date,
            line.id,
            line.payee.replace('&', "&amp;")
        ));
    }
    out.push_str("</Stmt></BkToCstmrStmt></Document>\n");
    out
}

fn mt940(lines: &[Line]) -> String {
    let mut out = String::from(":20:SAMPLE\n:25:SAMPLE-CHECKING\n:28C:1/1\n");
    if let Some(first) = lines.first() {
        out.push_str(&format!(":60F:C{}USD0,00\n", first.date.strftime("%y%m%d")));
    }
    let mut total = 0_i64;
    for line in lines {
        total += line.amount;
        let mark = if line.amount < 0 { "D" } else { "C" };
        out.push_str(&format!(
            ":61:{}{}{}{}NTRFNONREF//{}\n:86:{}\n",
            line.date.strftime("%y%m%d"),
            line.date.strftime("%m%d"),
            mark,
            decimal(line.amount.saturating_abs()).replace('.', ","),
            line.id,
            line.payee
        ));
    }
    if let Some(last) = lines.last() {
        let mark = if total < 0 { "D" } else { "C" };
        out.push_str(&format!(
            ":62F:{mark}{}USD{}\n",
            last.date.strftime("%y%m%d"),
            decimal(total.saturating_abs()).replace('.', ",")
        ));
    }
    out.push_str("-\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use books_import::statement::{self, ReadOptions};

    #[test]
    fn every_form_reads_back_with_the_same_lines() {
        let lines = vec![
            Line {
                date: Date::constant(2026, 11, 3),
                amount: -5_420,
                payee: "CORNER GROCER".into(),
                id: "A1".into(),
            },
            Line {
                date: Date::constant(2026, 11, 13),
                amount: 240_000,
                payee: "PAYROLL & CO".into(),
                id: "A2".into(),
            },
        ];
        let (first, last) = (Date::constant(2026, 11, 1), Date::constant(2026, 11, 30));
        for (name, text) in [
            ("a.ofx", ofx(&lines, first, last)),
            ("a.qif", qif(&lines)),
            ("a.csv", csv(&lines)),
            ("a.xml", camt(&lines, first, last)),
            ("a.sta", mt940(&lines)),
        ] {
            let read = statement::read(text.as_bytes(), name, &ReadOptions::default()).unwrap();
            let amounts: Vec<&str> = read.lines.iter().map(|line| line.amount.as_str()).collect();
            assert_eq!(amounts, ["-54.2", "2400"], "{name}");
            assert_eq!(read.lines[1].payee, "PAYROLL & CO", "{name}");
            assert_eq!(read.lines[1].date, Date::constant(2026, 11, 13), "{name}");
        }
    }
}
