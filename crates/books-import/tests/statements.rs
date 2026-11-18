//! Reading bank statements in every form the readers know, from invented files.

use std::path::PathBuf;

use books_domain::Date;
use books_import::statement::{
    self, AmountColumns, CsvLayout, DateOrder, DecimalMark, Format, LineProblem, Note, ReadOptions,
    Statement, StatementError,
};
use proptest::prelude::*;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/statements")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn read(name: &str) -> Statement {
    read_with(&fixture(name), name, &ReadOptions::default())
}

fn read_with(bytes: &[u8], name: &str, options: &ReadOptions) -> Statement {
    statement::read(bytes, name, options).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn day(y: i16, m: i8, d: i8) -> Date {
    Date::constant(y, m, d)
}

fn amounts(statement: &Statement) -> Vec<&str> {
    statement
        .lines
        .iter()
        .map(|line| line.amount.as_str())
        .collect()
}

fn payees(statement: &Statement) -> Vec<&str> {
    statement
        .lines
        .iter()
        .map(|line| line.payee.as_str())
        .collect()
}

fn balance(statement: &Statement) -> (Option<&str>, Option<&str>) {
    (
        statement
            .opening
            .as_ref()
            .map(|balance| balance.amount.as_str()),
        statement
            .closing
            .as_ref()
            .map(|balance| balance.amount.as_str()),
    )
}

// ---------------------------------------------------------------------------------------
// OFX and QFX
// ---------------------------------------------------------------------------------------

#[test]
fn an_ofx_1_statement_reads_with_its_values_left_open() {
    let statement = read("checking.ofx");
    assert_eq!(statement.format, Format::Ofx);
    assert_eq!(statement.account.as_deref(), Some("000123456789"));
    assert_eq!(statement.currency.as_deref(), Some("USD"));
    assert_eq!(statement.starts_on, Some(day(2026, 11, 1)));
    assert_eq!(statement.ends_on, Some(day(2026, 11, 30)));
    assert_eq!(
        amounts(&statement),
        ["2400", "-850", "-54.2", "-100", "-500", "-12.75"]
    );
    assert_eq!(
        payees(&statement),
        [
            "PAYROLL HARBOUR TOOLS",
            "CHECK 1042",
            "CORNER GROCER",
            "ATM WITHDRAWAL",
            "TRANSFER TO SAVINGS",
            "SMITH & SONS CAFE",
        ]
    );
    let check = &statement.lines[1];
    assert_eq!(check.number.as_deref(), Some("1042"));
    assert_eq!(check.kind.as_deref(), Some("CHECK"));
    assert_eq!(check.bank_id.as_deref(), Some("202611020001"));
    let grocer = &statement.lines[2];
    assert_eq!(grocer.memo, "CARD 4321 CORNER GROCER");
    assert_eq!(grocer.date, day(2026, 11, 3));
    assert_eq!(grocer.value_date, Some(day(2026, 11, 4)));
    assert_eq!(balance(&statement), (None, Some("3483.05")));
    assert_eq!(
        statement.notes,
        [Note {
            code: Note::ZERO_LEFT_OUT,
            count: 1
        }]
    );
    assert!(statement.problems.is_empty());
}

#[test]
fn windows_line_ends_and_windows_1252_text_read_the_same() {
    let text = String::from_utf8(fixture("checking.ofx"))
        .unwrap()
        .replace("SMITH &amp; SONS CAFE", "SMITH &amp; SONS CAFÉ")
        .replace('\n', "\r\n");
    let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(&text);
    assert!(
        std::str::from_utf8(&bytes).is_err(),
        "the test needs bytes that are not UTF-8"
    );
    let statement = read_with(&bytes, "checking.ofx", &ReadOptions::default());
    assert_eq!(statement.lines.len(), 6);
    assert_eq!(statement.lines[5].payee, "SMITH & SONS CAFÉ");
}

#[test]
fn an_ofx_2_statement_reads_as_xml() {
    let statement = read("savings.ofx");
    assert_eq!(statement.account.as_deref(), Some("000987654321"));
    assert_eq!(amounts(&statement), ["500", "3.12"]);
    assert_eq!(statement.lines[1].memo, "Interest & bonus");
    assert_eq!(statement.starts_on, Some(day(2026, 11, 1)));
    assert_eq!(balance(&statement), (None, Some("10503.12")));
}

#[test]
fn a_card_statement_from_qfx_counts_charges_as_money_out() {
    let statement = read("card.qfx");
    assert_eq!(statement.account.as_deref(), Some("XXXXXXXXXXXX4321"));
    assert_eq!(amounts(&statement), ["-23.4", "-61", "300"]);
    assert_eq!(payees(&statement)[2], "PAYMENT THANK YOU");
    assert_eq!(balance(&statement), (None, Some("-1284.5")));
}

#[test]
fn a_file_with_two_accounts_offers_each() {
    let first = read("two-accounts.ofx");
    assert_eq!(first.account.as_deref(), Some("111"));
    assert_eq!(first.parts.len(), 2);
    assert_eq!(first.parts[1].account.as_deref(), Some("222"));
    assert_eq!(first.parts[1].lines, 2);

    let options = ReadOptions {
        part: 1,
        ..ReadOptions::default()
    };
    let second = read_with(&fixture("two-accounts.ofx"), "two-accounts.ofx", &options);
    assert_eq!(second.account.as_deref(), Some("222"));
    assert_eq!(amounts(&second), ["7", "8"]);

    let options = ReadOptions {
        part: 2,
        ..ReadOptions::default()
    };
    assert_eq!(
        statement::read(&fixture("two-accounts.ofx"), "two-accounts.ofx", &options),
        Err(StatementError::NoSuchPart { part: 2, parts: 2 })
    );
}

#[test]
fn an_investment_statement_is_refused_for_now() {
    let file = b"OFXHEADER:100\n\n<OFX><INVSTMTMSGSRSV1><INVSTMTTRNRS><INVSTMTRS><CURDEF>USD</INVSTMTRS></INVSTMTTRNRS></INVSTMTMSGSRSV1></OFX>";
    assert_eq!(
        statement::read(file, "brokerage.ofx", &ReadOptions::default()),
        Err(StatementError::Investment)
    );
}

#[test]
fn an_unreadable_line_is_reported_and_the_rest_come_through() {
    let text = String::from_utf8(fixture("checking.ofx"))
        .unwrap()
        .replace("<TRNAMT>-54.20", "<TRNAMT>lots")
        .replace("<DTPOSTED>20261105", "<DTPOSTED>soon");
    let statement = read_with(text.as_bytes(), "checking.ofx", &ReadOptions::default());
    assert_eq!(statement.lines.len(), 4);
    let problems: Vec<(u32, &str, &str)> = statement
        .problems
        .iter()
        .map(|problem| (problem.entry, problem.code, problem.text.as_str()))
        .collect();
    assert_eq!(
        problems,
        [
            (3, LineProblem::AMOUNT, "lots"),
            (4, LineProblem::DATE, "soon")
        ]
    );
}

// ---------------------------------------------------------------------------------------
// QIF
// ---------------------------------------------------------------------------------------

#[test]
fn a_qif_file_settles_its_date_order_from_any_date_that_only_one_order_reads() {
    let statement = read("checking.qif");
    assert_eq!(statement.format, Format::Qif);
    let choice = statement.date_order.unwrap();
    assert_eq!((choice.order, choice.certain), (DateOrder::Mdy, true));
    assert_eq!(
        amounts(&statement),
        ["2400", "-850", "-54.2", "-100", "-500", "-120"]
    );
    let dates: Vec<Date> = statement.lines.iter().map(|line| line.date).collect();
    assert_eq!(dates[0], day(2026, 11, 1));
    assert_eq!(dates[5], day(2026, 11, 14));
    let categories: Vec<Option<&str>> = statement
        .lines
        .iter()
        .map(|line| line.category.as_deref())
        .collect();
    assert_eq!(
        categories,
        [
            Some("Salary"),
            Some("Housing:Rent"),
            Some("Groceries"),
            None,
            Some("[Savings]"),
            // Split across categories, so none stands for it.
            None,
        ]
    );
    assert_eq!(statement.lines[1].number.as_deref(), Some("1042"));
    assert_eq!(statement.lines[3].kind.as_deref(), Some("ATM"));
    assert_eq!(statement.lines[2].memo, "Weekly shop");
}

#[test]
fn a_european_qif_file_reads_day_first_with_decimal_commas() {
    let statement = read("european.qif");
    assert_eq!(statement.account.as_deref(), Some("Girokonto"));
    let choice = statement.date_order.unwrap();
    assert_eq!((choice.order, choice.certain), (DateOrder::Dmy, true));
    assert_eq!(amounts(&statement), ["-1234.56", "2500"]);
    assert_eq!(statement.lines[0].payee, "Möbelhaus Nord");
}

#[test]
fn qif_dates_that_could_go_either_way_follow_the_person_s_choice() {
    let file = b"!Type:Bank\nD01/02/2026\nT-5.00\nPOne\n^\nD03/04/2026\nT-6.00\nPTwo\n^\n";
    let guessed = read_with(file, "a.qif", &ReadOptions::default());
    let choice = guessed.date_order.unwrap();
    assert_eq!((choice.order, choice.certain), (DateOrder::Mdy, false));
    assert_eq!(guessed.lines[0].date, day(2026, 1, 2));

    let usual = ReadOptions {
        usual_date_order: Some(DateOrder::Dmy),
        ..ReadOptions::default()
    };
    assert_eq!(
        read_with(file, "a.qif", &usual).lines[0].date,
        day(2026, 2, 1)
    );

    let chosen = ReadOptions {
        date_order: Some(DateOrder::Dmy),
        ..ReadOptions::default()
    };
    let statement = read_with(file, "a.qif", &chosen);
    assert_eq!(statement.lines[0].date, day(2026, 2, 1));
    assert!(statement.date_order.unwrap().certain);
}

// ---------------------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------------------

#[test]
fn a_simple_csv_file_gets_a_layout_proposed_and_its_balances_read() {
    let statement = read("newest-first.csv");
    assert_eq!(statement.format, Format::Csv);
    let reading = statement.csv.as_ref().unwrap();
    assert!(reading.complete);
    let layout = &reading.layout;
    assert_eq!(layout.delimiter, ',');
    assert!(layout.header);
    assert_eq!(layout.skip, 0);
    assert_eq!(layout.date, Some(0));
    assert_eq!(layout.date_order, DateOrder::Ymd);
    assert_eq!(layout.amount, AmountColumns::Signed { column: 2 });
    assert_eq!(layout.payee, [1]);
    assert_eq!(layout.balance, Some(3));
    assert_eq!(layout.decimal, DecimalMark::Point);
    assert_eq!(
        reading.table.header,
        ["Date", "Description", "Amount", "Balance"]
    );
    assert_eq!(reading.table.total, 6);

    assert_eq!(
        amounts(&statement),
        ["-12.75", "-500", "-100", "-54.2", "-850", "2400"]
    );
    assert_eq!(payees(&statement)[3], "CORNER GROCER, LONDON");
    // Newest first: the top row's balance closes the statement, the bottom row's opens it.
    assert_eq!(balance(&statement), (Some("2600"), Some("3483.05")));
    assert_eq!(
        statement.closing.as_ref().unwrap().date,
        Some(day(2026, 11, 12))
    );
    assert_eq!(statement.starts_on, Some(day(2026, 11, 1)));
}

#[test]
fn a_german_csv_file_with_title_lines_semicolons_and_decimal_commas() {
    let statement = read("girokonto.csv");
    let reading = statement.csv.as_ref().unwrap();
    let layout = &reading.layout;
    assert!(reading.complete, "{layout:?}");
    assert_eq!(layout.delimiter, ';');
    assert_eq!(layout.skip, 4);
    assert_eq!(layout.date, Some(0), "the booking date, not the value date");
    assert_eq!(layout.date_order, DateOrder::Dmy);
    assert_eq!(layout.decimal, DecimalMark::Comma);
    assert_eq!(layout.amount, AmountColumns::Signed { column: 4 });
    assert_eq!(layout.payee, [2]);
    assert_eq!(layout.memo, [3]);
    assert_eq!(amounts(&statement), ["-1234.56", "2500", "-86"]);
    assert_eq!(statement.lines[0].payee, "Möbelhaus Nord");
    assert_eq!(statement.lines[0].memo, "Rechnung 4471");

    // The same file as a German bank's software writes it, in Windows-1252.
    let text = String::from_utf8(fixture("girokonto.csv")).unwrap();
    let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(&text);
    let statement = read_with(&bytes, "girokonto.csv", &ReadOptions::default());
    assert_eq!(statement.lines[0].payee, "Möbelhaus Nord");
}

#[test]
fn money_in_and_out_in_columns_of_their_own() {
    let statement = read("money-in-out.csv");
    let layout = &statement.csv.as_ref().unwrap().layout;
    assert_eq!(
        layout.amount,
        AmountColumns::InOut {
            money_in: 3,
            money_out: 2
        }
    );
    assert_eq!(layout.date_order, DateOrder::Dmy);
    assert_eq!(amounts(&statement), ["2400", "-54.2", "-23.4"]);
    assert_eq!(balance(&statement), (Some("2600"), Some("4922.4")));
}

#[test]
fn a_column_saying_which_way_each_amount_went() {
    let statement = read("marked.csv");
    let layout = &statement.csv.as_ref().unwrap().layout;
    assert_eq!(
        layout.amount,
        AmountColumns::Marked {
            column: 2,
            marker: 3,
            out: vec!["DR".to_owned()]
        }
    );
    assert_eq!(layout.date_order, DateOrder::Mdy);
    assert_eq!(amounts(&statement), ["-54.2", "19.99", "-8.5"]);
}

#[test]
fn a_saved_layout_reads_the_bank_s_next_file_and_recognises_it_by_its_header() {
    let first = read("girokonto.csv");
    let layout = first.csv.unwrap().layout;
    let mut next = String::from_utf8(fixture("girokonto.csv")).unwrap();
    next.push_str("28.11.2026;28.11.2026;Bäckerei Holm;Brot;-4,80;EUR\n");
    assert_eq!(
        statement::csv_header(next.as_bytes(), &layout),
        statement::csv_header(&fixture("girokonto.csv"), &layout)
    );
    assert!(
        statement::csv_header(&fixture("newest-first.csv"), &layout)
            != statement::csv_header(&fixture("girokonto.csv"), &layout)
    );
    let options = ReadOptions {
        layout: Some(layout),
        ..ReadOptions::default()
    };
    let statement = read_with(next.as_bytes(), "next.csv", &options);
    assert_eq!(statement.lines.len(), 4);
    assert_eq!(statement.lines[3].amount, "-4.8");
}

#[test]
fn a_layout_that_does_not_say_where_the_amounts_are_reads_no_lines() {
    let mut layout = CsvLayout::empty(',');
    layout.date = Some(0);
    let options = ReadOptions {
        layout: Some(layout),
        ..ReadOptions::default()
    };
    let statement = read_with(&fixture("newest-first.csv"), "a.csv", &options);
    let reading = statement.csv.unwrap();
    assert!(!reading.complete);
    assert!(statement.lines.is_empty());
    assert_eq!(reading.table.rows.len(), 6);
}

#[test]
fn charges_written_as_positive_are_turned_round() {
    let first = read("newest-first.csv");
    let mut layout = first.csv.unwrap().layout;
    layout.negate = true;
    let options = ReadOptions {
        layout: Some(layout),
        ..ReadOptions::default()
    };
    let statement = read_with(&fixture("newest-first.csv"), "a.csv", &options);
    assert_eq!(statement.lines[0].amount, "12.75");
    assert_eq!(statement.lines[5].amount, "-2400");
}

#[test]
fn a_byte_order_mark_and_a_row_that_cannot_be_read() {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend_from_slice(
        b"Date,Payee,Amount\n2026-11-01,Caf\xC3\xA9,-3.50\n2026-11-02,Bakery,-2.00\n\
          2026-11-03,Grocer,-10.00\n2026-11-31,Nowhere,-1.00\nTotal,,-16.50\n",
    );
    let statement = read_with(&bytes, "a.csv", &ReadOptions::default());
    assert_eq!(payees(&statement), ["Café", "Bakery", "Grocer"]);
    let codes: Vec<(u32, &str)> = statement
        .problems
        .iter()
        .map(|problem| (problem.entry, problem.text.as_str()))
        .collect();
    assert_eq!(codes, [(4, "2026-11-31"), (5, "Total")]);
}

// ---------------------------------------------------------------------------------------
// CAMT
// ---------------------------------------------------------------------------------------

#[test]
fn a_camt_053_statement_splits_batches_and_leaves_out_what_is_pending() {
    let statement = read("camt053-v02.xml");
    assert_eq!(statement.format, Format::Camt);
    assert_eq!(statement.account.as_deref(), Some("DE39999999990012345678"));
    assert_eq!(statement.currency.as_deref(), Some("EUR"));
    assert_eq!(statement.starts_on, Some(day(2026, 11, 1)));
    assert_eq!(statement.ends_on, Some(day(2026, 11, 30)));
    assert_eq!(
        amounts(&statement),
        ["-1234.56", "2500", "-100", "-50", "50"]
    );
    assert_eq!(
        payees(&statement),
        [
            "Möbelhaus Nord",
            "Harbour Tools GmbH",
            "Stadtwerke",
            "Wasserwerk",
            "Wasserwerk"
        ]
    );
    let memos: Vec<&str> = statement
        .lines
        .iter()
        .map(|line| line.memo.as_str())
        .collect();
    assert_eq!(
        memos,
        [
            "Rechnung 4471",
            "Gehalt November",
            "Strom",
            "Wasser",
            "Rücklastschrift"
        ]
    );
    let ids: Vec<Option<&str>> = statement
        .lines
        .iter()
        .map(|line| line.bank_id.as_deref())
        .collect();
    assert_eq!(
        ids,
        [
            Some("REF-0001"),
            Some("REF-0002"),
            Some("REF-0003/1"),
            Some("REF-0003/2"),
            Some("REF-0004")
        ]
    );
    assert_eq!(statement.lines[0].kind.as_deref(), Some("PMNT/ICDT/ESCT"));
    assert_eq!(balance(&statement), (Some("1000"), Some("2165.44")));
    assert_eq!(
        statement.notes,
        [Note {
            code: Note::PENDING_LEFT_OUT,
            count: 1
        }]
    );
}

#[test]
fn a_later_camt_version_with_daily_statements_reads_as_one() {
    let statement = read("camt053-v08.xml");
    assert_eq!(statement.account.as_deref(), Some("GB21TEST00000012345678"));
    assert!(statement.parts.is_empty(), "both days are the same account");
    assert_eq!(statement.currency.as_deref(), Some("GBP"));
    assert_eq!(amounts(&statement), ["-23.4", "1200"]);
    assert_eq!(payees(&statement), ["Noodle Bar", "Harbour Tools Ltd"]);
    assert_eq!(statement.lines[0].date, day(2026, 11, 4));
    assert_eq!(statement.lines[0].kind.as_deref(), Some("CARD"));
    assert_eq!(statement.lines[1].memo, "SALARY NOV");
    assert_eq!(statement.lines[1].bank_id.as_deref(), Some("N-2"));
    assert_eq!(balance(&statement), (Some("200"), Some("1376.6")));
}

// ---------------------------------------------------------------------------------------
// MT940
// ---------------------------------------------------------------------------------------

#[test]
fn an_mt940_file_of_daily_statements_reads_as_one() {
    let statement = read("statement.sta");
    assert_eq!(statement.format, Format::Mt940);
    assert_eq!(statement.account.as_deref(), Some("NL13TEST0123456789"));
    assert_eq!(statement.currency.as_deref(), Some("EUR"));
    assert_eq!(amounts(&statement), ["-54.2", "2400", "-12.75", "20"]);
    assert_eq!(
        payees(&statement),
        [
            "Corner Grocer",
            "Harbour Tools BV",
            "Cafe am Markt",
            "Storno Lastschrift"
        ]
    );
    assert_eq!(statement.lines[0].memo, "Weekly shop");
    assert_eq!(statement.lines[2].memo, "Cafe am Markt Rechnung 77");
    assert_eq!(statement.lines[2].number.as_deref(), Some("1234"));
    assert_eq!(statement.lines[2].kind.as_deref(), Some("NMSC"));
    assert_eq!(statement.lines[0].number, None, "NONREF is no reference");
    let ids: Vec<Option<&str>> = statement
        .lines
        .iter()
        .map(|line| line.bank_id.as_deref())
        .collect();
    assert_eq!(
        ids,
        [
            Some("B2K02X1"),
            Some("B2K02X2"),
            Some("B2K03X1"),
            Some("B2K03X2")
        ]
    );
    assert_eq!(statement.lines[2].date, day(2026, 11, 3));
    assert_eq!(balance(&statement), (Some("1000"), Some("3353.05")));
}

#[test]
fn an_mt940_booking_date_across_the_new_year_takes_the_nearer_year() {
    let file = ":20:X\n:25:ACC\n:60F:C261231EUR0,00\n:61:2701011231D5,00NTRF//R1\n:86:Late\n:62F:D270101EUR5,00\n";
    let statement = read_with(file.as_bytes(), "a.sta", &ReadOptions::default());
    assert_eq!(statement.lines[0].date, day(2026, 12, 31));
    assert_eq!(statement.lines[0].value_date, Some(day(2027, 1, 1)));
    assert_eq!(balance(&statement), (Some("0"), Some("-5")));
}

// ---------------------------------------------------------------------------------------
// Telling forms apart, and surviving anything
// ---------------------------------------------------------------------------------------

const FIXTURES: &[(&str, Format)] = &[
    ("checking.ofx", Format::Ofx),
    ("savings.ofx", Format::Ofx),
    ("card.qfx", Format::Ofx),
    ("two-accounts.ofx", Format::Ofx),
    ("checking.qif", Format::Qif),
    ("european.qif", Format::Qif),
    ("newest-first.csv", Format::Csv),
    ("girokonto.csv", Format::Csv),
    ("money-in-out.csv", Format::Csv),
    ("marked.csv", Format::Csv),
    ("camt053-v02.xml", Format::Camt),
    ("camt053-v08.xml", Format::Camt),
    ("statement.sta", Format::Mt940),
];

#[test]
fn each_form_is_told_by_its_content_not_its_name() {
    for (name, format) in FIXTURES {
        assert_eq!(
            statement::detect(&fixture(name), "download.dat"),
            Some(*format),
            "{name}"
        );
    }
    assert_eq!(statement::detect(b"\x00\x01\x02\x03binary", "x.bin"), None);
    assert_eq!(statement::detect(b"just some words", "notes.txt"), None);
    assert_eq!(
        statement::read(b"just some words", "notes.txt", &ReadOptions::default()),
        Err(StatementError::Unrecognised)
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn any_bytes_at_all_give_a_statement_or_an_error_never_a_panic(
        bytes in proptest::collection::vec(any::<u8>(), 0..600),
    ) {
        let _ = statement::read(&bytes, "file", &ReadOptions::default());
    }

    #[test]
    fn a_fixture_cut_short_or_scribbled_on_never_causes_a_panic(
        which in 0..FIXTURES.len(),
        cut in any::<proptest::sample::Index>(),
        scribble in proptest::collection::vec((any::<proptest::sample::Index>(), any::<u8>()), 0..8),
    ) {
        let (name, _) = FIXTURES[which];
        let mut bytes = fixture(name);
        for (at, byte) in scribble {
            let at = at.index(bytes.len());
            bytes[at] = byte;
        }
        let end = cut.index(bytes.len() + 1);
        bytes.truncate(end);
        let _ = statement::read(&bytes, name, &ReadOptions::default());
    }
}
