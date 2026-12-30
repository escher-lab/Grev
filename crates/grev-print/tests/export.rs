//! Everything in a book, taken out of it and read again. The ledger file goes through a small reader
//! here that is strict about its format, and adds up to the book's own balances. The lists say what
//! the documented views say, and the workbook says what the lists do. Every name and figure is made
//! up.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use grev_app::api::{
    AddDocuments, Command, CommandResult, CreateAccount, DocumentFile, DocumentKind, DocumentLink,
    DocumentOrigin, DocumentTargetRef, EditDocument, ExportedView, NewSplit, PostTransaction,
    TargetId,
};
use grev_app::{
    App, Country, Environment, Export, Identity, Moment, NewBook, OpenBook, SampleSpec, SpreadSpec,
    TakeOut,
};
use grev_domain::{Date, ErrorCode};
use grev_print::Printer;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;

#[derive(Default)]
struct TestEnvironment {
    ticks: AtomicU64,
}

impl Environment for TestEnvironment {
    fn now(&self) -> Timestamp {
        let tick = self.ticks.fetch_add(1, Ordering::Relaxed) + 1;
        Timestamp::from_second(1_800_000_000 + tick as i64).unwrap()
    }

    fn new_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.ticks.fetch_add(1, Ordering::Relaxed) + 1))
    }
}

fn environment() -> Box<dyn Environment> {
    Box::<TestEnvironment>::default()
}

fn identity() -> Identity {
    Identity {
        device_id: "device-a".into(),
        actor: "tester".into(),
    }
}

const UNTIL: Date = Date::constant(2026, 11, 17);

/// A folder of a test's own, with a book in it and a place for what is taken out of the book.
struct Desk {
    work: tempfile::TempDir,
}

impl Desk {
    fn new() -> Self {
        let work = tempfile::tempdir().unwrap();
        fs::create_dir(work.path().join("out")).unwrap();
        Self { work }
    }

    fn book(&self) -> PathBuf {
        self.work.path().join("book")
    }

    fn out(&self) -> PathBuf {
        self.work.path().join("out")
    }

    /// Takes everything out with `export`, as the book in `dir` is.
    fn run(
        &self,
        export: &Export,
        into: &Path,
        went: &mut (dyn FnMut(u32, u32) + Send),
    ) -> Result<Option<ExportedView>, grev_app::AppError> {
        let zone = TimeZone::get("America/Toronto").unwrap();
        let wanted = TakeOut {
            book: &self.book(),
            identity: &identity(),
            printer: &Printer::new(),
            into,
            now: &Moment {
                at: "2026-12-27T17:05:00Z".parse().unwrap(),
                zone,
            },
        };
        export.run(&wanted, went)
    }

    fn take_out(&self) -> Taken {
        let before = digest(&self.book());
        let mut heard = Vec::new();
        let view = self
            .run(&Export::default(), &self.out(), &mut |done, all| {
                heard.push((done, all));
            })
            .unwrap()
            .expect("nobody stopped it");
        assert_eq!(digest(&self.book()), before, "the book is as it was");
        assert!(heard.is_sorted(), "it never goes back");
        let (done, all) = heard.last().unwrap();
        assert_eq!(done, all);
        assert!(heard.iter().all(|(_, each)| each == all));
        Taken::read(view)
    }
}

/// All that a book holds.
fn digest(book: &Path) -> String {
    App::open_with(book, identity(), environment())
        .unwrap()
        .content_digest()
        .unwrap()
}

fn read_only(book: &Path) -> Connection {
    Connection::open_with_flags(book.join("book.db"), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

/// The names in a folder.
fn names_in(folder: &Path) -> BTreeSet<String> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

// ---------------------------------------------------------------------------------------
// Reading what was taken out
// ---------------------------------------------------------------------------------------

struct Taken {
    view: ExportedView,
    folder: PathBuf,
    note: String,
    ledger: Ledger,
    /// Each list by its file's name, its heads first.
    lists: BTreeMap<String, Vec<Vec<String>>>,
    /// Each sheet by its name.
    sheets: BTreeMap<String, Vec<Vec<SheetCell>>>,
}

impl Taken {
    fn read(view: ExportedView) -> Self {
        let folder = PathBuf::from(&view.folder);
        let text = |path: PathBuf| fs::read_to_string(path).unwrap();
        let lists = names_in(&folder.join("lists"))
            .into_iter()
            .map(|name| {
                let rows = csv_rows(&text(folder.join("lists").join(&name)));
                (name.trim_end_matches(".csv").to_owned(), rows)
            })
            .collect();
        let workbook = names_in(&folder)
            .into_iter()
            .find(|name| name.ends_with(".xlsx"))
            .unwrap();
        Self {
            note: text(folder.join("Read me.txt")),
            ledger: Ledger::read(&text(folder.join("ledger.journal"))),
            sheets: sheets(&folder.join(workbook)),
            lists,
            folder,
            view,
        }
    }

    /// One column of a list.
    fn column(&self, list: &str, name: &str) -> Vec<&str> {
        let rows = &self.lists[list];
        let at = rows[0].iter().position(|head| head == name).unwrap();
        rows[1..].iter().map(|row| row[at].as_str()).collect()
    }
}

/// A CSV file's rows, each with as many fields as the first.
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![vec![String::new()]];
    let mut letters = text.chars().peekable();
    let mut quoted = false;
    while let Some(letter) = letters.next() {
        let field = rows.last_mut().unwrap().last_mut().unwrap();
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            letter if quoted => field.push(letter),
            ',' => rows.last_mut().unwrap().push(String::new()),
            '\r' => {
                assert_eq!(letters.next(), Some('\n'));
                rows.push(vec![String::new()]);
            }
            '\n' => panic!("a line ends in the middle of a row"),
            letter => field.push(letter),
        }
    }
    assert!(!quoted);
    assert_eq!(rows.pop().unwrap(), [""], "the last line is ended");
    assert!(rows.iter().all(|row| row.len() == rows[0].len()));
    rows
}

#[derive(Clone, PartialEq, Debug)]
enum SheetCell {
    Nothing,
    Text(String),
    Number(f64),
}

/// The sheets of a workbook by their names, a row at a time.
fn sheets(path: &Path) -> BTreeMap<String, Vec<Vec<SheetCell>>> {
    let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut part = |name: &str| {
        let mut text = String::new();
        let mut file = archive.by_name(name).unwrap();
        file.read_to_string(&mut text).unwrap();
        text
    };
    let shared: Vec<String> = between(&part("xl/sharedStrings.xml"), "<si>", "</si>")
        .into_iter()
        .map(|item| {
            let (_, text) = item.split_once('>').unwrap();
            plain(text.rsplit_once("</t>").unwrap().0)
        })
        .collect();
    let book = part("xl/workbook.xml");
    let named = between(&book, "<sheet ", "/>");
    let named = named.iter().map(|sheet| between(sheet, "name=\"", "\"")[0]);
    named
        .enumerate()
        .map(|(index, name)| {
            let xml = part(&format!("xl/worksheets/sheet{}.xml", index + 1));
            let rows = between(&xml, "<row ", "</row>")
                .into_iter()
                .map(|row| sheet_row(row, &shared))
                .collect();
            (plain(name), rows)
        })
        .collect()
}

fn sheet_row(row: &str, shared: &[String]) -> Vec<SheetCell> {
    let mut cells = Vec::new();
    for cell in row.split("<c r=\"").skip(1) {
        let (at, rest) = cell.split_once('"').unwrap();
        // One that only has a look has nothing in it.
        let Some(value) = between(rest, "<v>", "</v>").first().copied() else {
            continue;
        };
        let letters = at.bytes().take_while(u8::is_ascii_uppercase);
        let index = letters.fold(0, |sum, letter| sum * 26 + usize::from(letter - b'A') + 1);
        cells.resize(index - 1, SheetCell::Nothing);
        cells.push(if rest.contains("t=\"s\"") {
            SheetCell::Text(shared[value.parse::<usize>().unwrap()].clone())
        } else {
            SheetCell::Number(value.parse().unwrap())
        });
    }
    cells
}

/// What stands between each `from` and the next `to`.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Vec<&'a str> {
    text.split(from)
        .skip(1)
        .map(|rest| rest.split_once(to).map_or(rest, |(within, _)| within))
        .collect()
}

/// Text out of XML.
fn plain(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

/// A figure exactly, in units of ten to the minus eighteenth.
fn figure(text: &str) -> i128 {
    let (sign, digits) = text.strip_prefix('-').map_or((1, text), |rest| (-1, rest));
    let (whole, rest) = digits.split_once('.').unwrap_or((digits, ""));
    let is_figure = |digits: &str| digits.bytes().all(|byte| byte.is_ascii_digit());
    assert!(
        !whole.is_empty() && is_figure(whole) && is_figure(rest) && rest.len() <= 18,
        "`{text}` is a figure"
    );
    let units = format!("{whole}{rest:0<18}");
    sign * units.parse::<i128>().unwrap()
}

/// So many units of something with so many decimal places, as [`figure`] has them.
fn units(minor: i64, places: i64) -> i128 {
    i128::from(minor) * 10_i128.pow(18 - u32::try_from(places).unwrap())
}

/// What a ledger file says, read as its format has it. Anything else in it is a failure.
#[derive(Default)]
struct Ledger {
    /// The accounts it declares, each with its type.
    accounts: Vec<(String, String)>,
    commodities: Vec<String>,
    /// Day, thing and currency of each price, and the price.
    prices: BTreeMap<(String, String, String), i128>,
    entries: Vec<Entry>,
    /// What each account holds of each thing, but for those that hold nothing.
    balances: BTreeMap<(String, String), i128>,
    /// What each account's splits cost, by currency.
    costs: BTreeMap<(String, String), i128>,
}

#[derive(Default, Debug)]
struct Entry {
    date: String,
    mark: String,
    number: String,
    description: String,
    comments: Vec<String>,
    postings: Vec<Posting>,
}

#[derive(Debug)]
struct Posting {
    mark: String,
    account: String,
    amount: i128,
    symbol: String,
    comment: String,
    /// The lines below it that belong to it.
    comments: Vec<String>,
}

/// What the lines set in belong to.
enum Under {
    Nothing,
    Commodity,
    Account,
    Transaction,
}

impl Ledger {
    fn read(text: &str) -> Self {
        assert!(text.ends_with('\n'));
        let mut ledger = Self::default();
        let mut under = Under::Nothing;
        for (index, line) in text.lines().enumerate() {
            let odd = format!("line {}: {line:?}", index + 1);
            let is_plain = |c: char| !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}');
            assert!(line.chars().all(is_plain), "{odd}");
            assert!(!line.ends_with(' '), "{odd}");
            if line.is_empty() {
                under = Under::Nothing;
            } else if let Some(line) = line.strip_prefix("    ") {
                assert!(!line.starts_with(' '), "{odd}");
                match under {
                    Under::Nothing => panic!("{odd} belongs to nothing"),
                    Under::Commodity => ledger.of_commodity(line, &odd),
                    Under::Account => ledger.of_account(line, &odd),
                    Under::Transaction => ledger.of_transaction(line, &odd),
                }
            } else {
                assert!(matches!(under, Under::Nothing), "{odd} is set in");
                if line.starts_with("; ") {
                    // A remark of its own.
                } else if let Some(symbol) = line.strip_prefix("commodity ") {
                    ledger.commodities.push(whole_symbol(symbol, &odd));
                    under = Under::Commodity;
                } else if let Some(name) = line.strip_prefix("account ") {
                    account_name(name, &odd);
                    ledger.accounts.push((name.to_owned(), String::new()));
                    under = Under::Account;
                } else if let Some(price) = line.strip_prefix("P ") {
                    ledger.price(price, &odd);
                    continue;
                } else {
                    ledger.entries.push(first_line(line, &odd));
                    under = Under::Transaction;
                }
            }
        }
        ledger.add_up();
        ledger
    }

    fn of_commodity(&mut self, line: &str, odd: &str) {
        let symbol = self.commodities.last().unwrap();
        if let Some(format) = line.strip_prefix("format ") {
            let (digits, own) = format.split_once(' ').unwrap();
            assert!(digits.contains('.'), "{odd}");
            assert_eq!(
                (figure(digits), &whole_symbol(own, odd)),
                (ONE * 1000, symbol)
            );
        } else {
            assert!(line.starts_with("note "), "{odd}");
        }
    }

    fn of_account(&mut self, line: &str, odd: &str) {
        if let Some(kind) = line.strip_prefix("; type: ") {
            assert!(["A", "L", "E", "R", "X"].contains(&kind), "{odd}");
            self.accounts.last_mut().unwrap().1 = kind.to_owned();
        } else if let Some(code) = line.strip_prefix("; code: ") {
            comment(code, odd);
        } else {
            assert!(line.starts_with("note "), "{odd}");
        }
    }

    fn price(&mut self, line: &str, odd: &str) {
        let (day, rest) = line.split_once(' ').unwrap();
        date(day, odd);
        let (thing, rest) = symbol(rest, odd);
        let (price, currency, rest) = amount(rest.strip_prefix(' ').unwrap(), odd);
        assert_eq!(rest, "", "{odd}");
        for each in [&thing, &currency] {
            assert!(self.commodities.contains(each), "{odd}");
        }
        let before = self.prices.insert((day.to_owned(), thing, currency), price);
        assert_eq!(before, None, "{odd} is the only one of its day");
    }

    fn of_transaction(&mut self, line: &str, odd: &str) {
        let entry = self.entries.last_mut().unwrap();
        if let Some(words) = line.strip_prefix("; ") {
            comment(words, odd);
            match entry.postings.last_mut() {
                Some(posting) => posting.comments.push(words.to_owned()),
                None => entry.comments.push(words.to_owned()),
            }
            return;
        }
        let (mark, line) = mark(line);
        let (account, rest) = line.split_once("  ").expect("two spaces end a name");
        account_name(account, odd);
        assert!(
            self.accounts.iter().any(|(name, _)| name == account),
            "{odd}"
        );
        let (units, symbol, mut rest) = amount(rest.trim_start(), odd);
        assert!(self.commodities.contains(&symbol), "{odd}");
        let (mut cost, mut currency) = (units, symbol.clone());
        if let Some(costs) = rest.strip_prefix(" @@ ") {
            let (total, money, after) = amount(costs, odd);
            assert!(total >= 0 && money != symbol, "{odd}");
            (cost, currency, rest) = (total * units.signum(), money, after);
        }
        let words = rest.strip_prefix("  ; ").unwrap_or_else(|| {
            assert_eq!(rest, "", "{odd}");
            ""
        });
        comment(words, odd);
        let key = |symbol: &str| (account.to_owned(), symbol.to_owned());
        *self.balances.entry(key(&symbol)).or_default() += units;
        *self.costs.entry(key(&currency)).or_default() += cost;
        entry.postings.push(Posting {
            mark,
            account: account.to_owned(),
            amount: cost,
            symbol: currency,
            comment: words.to_owned(),
            comments: Vec::new(),
        });
    }

    /// Every transaction comes to nothing, in every currency.
    fn add_up(&mut self) {
        for entry in &self.entries {
            assert!(!entry.postings.is_empty(), "{entry:?}");
            let mut sums: BTreeMap<&str, i128> = BTreeMap::new();
            for posting in &entry.postings {
                *sums.entry(&posting.symbol).or_default() += posting.amount;
            }
            assert!(sums.values().all(|sum| *sum == 0), "{entry:?}");
        }
        self.balances.retain(|_, units| *units != 0);
        self.costs.retain(|_, units| *units != 0);
        let kinds = self.accounts.iter().all(|(_, kind)| !kind.is_empty());
        assert!(kinds, "every account has a type");
        for names in [
            self.accounts.iter().map(|(name, _)| name).collect(),
            self.commodities.iter().collect::<Vec<_>>(),
        ] {
            let different: BTreeSet<_> = names.iter().collect();
            assert_eq!(different.len(), names.len(), "no name is there twice");
        }
    }
}

const ONE: i128 = 10_i128.pow(18);

/// `DATE [MARK] [(NUMBER)] DESCRIPTION`
fn first_line(line: &str, odd: &str) -> Entry {
    let (day, rest) = line.split_once(' ').unwrap_or((line, ""));
    date(day, odd);
    let (mark, rest) = mark(rest);
    let (number, description) = match rest.strip_prefix('(') {
        Some(rest) => {
            let (number, rest) = rest.split_once(')').unwrap();
            (number, rest.strip_prefix(' ').unwrap_or(rest))
        }
        None => ("", rest),
    };
    assert!(!description.contains(';'), "{odd}");
    Entry {
        date: day.to_owned(),
        mark,
        number: number.to_owned(),
        description: description.to_owned(),
        ..Entry::default()
    }
}

/// A mark before a space, and what comes after.
fn mark(line: &str) -> (String, &str) {
    for mark in ["*", "!"] {
        if line == mark {
            return (mark.to_owned(), "");
        }
        if let Some(rest) = line
            .strip_prefix(mark)
            .and_then(|rest| rest.strip_prefix(' '))
        {
            return (mark.to_owned(), rest);
        }
    }
    assert!(!line.starts_with(['*', '!']), "{line:?} begins like a mark");
    (String::new(), line)
}

fn date(text: &str, odd: &str) {
    let day: Date = text.parse().unwrap_or_else(|_| panic!("{odd}"));
    assert_eq!(day.to_string(), text, "{odd}");
}

fn account_name(name: &str, odd: &str) {
    assert!(
        !name.contains("  ") && !name.contains([';', '{', '}']),
        "{odd}"
    );
    assert!(
        !name.starts_with(['(', '[', '*', '!', '"', '=', '~']),
        "{odd}"
    );
    assert!(
        name.split(':')
            .all(|part| part.trim() == part && !part.is_empty()),
        "{odd}"
    );
}

/// The words of a comment, in which nothing is acted on.
fn comment(words: &str, odd: &str) {
    assert!(!words.contains("::"), "{odd}");
    for (place, _) in words.match_indices(':') {
        let before = words[..place].rsplit(|c: char| c == ':' || c.is_whitespace());
        let name = before.into_iter().next().unwrap().to_lowercase();
        let acted_on = [
            "date", "date2", "type", "payee", "value", "uuid", "assert", "t",
        ];
        assert!(!acted_on.contains(&name.trim_start_matches('_')), "{odd}");
    }
    for (place, _) in words.match_indices('[') {
        let next = words[place + 1..].chars().next();
        assert!(
            !next.is_some_and(|c| c.is_ascii_digit() || "/-.=".contains(c)),
            "{odd}"
        );
    }
}

/// `FIGURE SYMBOL`, and what comes after.
fn amount<'a>(text: &'a str, odd: &str) -> (i128, String, &'a str) {
    let (digits, rest) = text.split_once(' ').unwrap_or_else(|| panic!("{odd}"));
    let (symbol, rest) = symbol(rest, odd);
    (figure(digits), symbol, rest)
}

/// Letters, or anything in quotes, and what comes after.
fn symbol<'a>(text: &'a str, odd: &str) -> (String, &'a str) {
    let (symbol, rest) = match text.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or_else(|| panic!("{odd}")),
        None => {
            let end = text.find(|c: char| !c.is_ascii_alphabetic());
            text.split_at(end.unwrap_or(text.len()))
        }
    };
    assert!(!symbol.is_empty() && !symbol.contains(';'), "{odd}");
    (symbol.to_owned(), rest)
}

fn whole_symbol(text: &str, odd: &str) -> String {
    let (symbol, rest) = symbol(text, odd);
    assert_eq!(rest, "", "{odd}");
    symbol
}

// ---------------------------------------------------------------------------------------
// What was taken out, beside the book
// ---------------------------------------------------------------------------------------

/// The account for gains that are kept without shares.
const GAINS: &str = "Gains without shares";

/// Everything that is the same for every book.
fn is_the_book(desk: &Desk, taken: &Taken) {
    let conn = read_only(&desk.book());
    ledger_is_the_book(&conn, &taken.ledger);
    lists_are_the_views(&conn, &taken.lists);
    workbook_is_the_lists(taken);
    let counts = |sql| conn.query_row(sql, [], |row| row.get::<_, u32>(0)).unwrap();
    assert_eq!(taken.view.transactions, counts("SELECT COUNT(*) FROM txn"));
    assert_eq!(names_in(&desk.out()).len(), 1);
    let mut files = BTreeSet::from(["Read me.txt", "ledger.journal", "lists", "documents"]);
    if taken.view.documents == 0 {
        files.remove("documents");
    }
    let mut found = names_in(&taken.folder);
    found.retain(|name| !name.ends_with(".xlsx"));
    assert_eq!(found, files.into_iter().map(str::to_owned).collect());
}

/// The file has every account, transaction and price of a book, and adds up to its balances. For
/// books with names that the format can take as they are.
fn ledger_is_the_book(conn: &Connection, ledger: &Ledger) {
    // The book's balances, but for the accounts that hold nothing.
    let mut accounts = Vec::new();
    let mut balances = BTreeMap::new();
    let mut rows = conn
        .prepare(
            "SELECT r.path, r.commodity, r.places, COALESCE(b.quantity, 0), r.kind
               FROM report_accounts r LEFT JOIN account_balance b ON b.account_id = r.id",
        )
        .unwrap();
    let mut rows = rows.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let path: String = row.get(0).unwrap();
        let units = units(row.get(3).unwrap(), row.get(2).unwrap());
        if units != 0 {
            balances.insert((path.clone(), row.get::<_, String>(1).unwrap()), units);
        }
        let kind = match row.get::<_, String>(4).unwrap().as_str() {
            "asset" => "A",
            "liability" => "L",
            "equity" => "E",
            "income" => "R",
            "expense" => "X",
            other => panic!("no such kind: {other}"),
        };
        accounts.push((path, kind.to_owned()));
    }

    // What accounts of shares carry as money goes to an account of its own, and nothing else does.
    let is_gain = "s.quantity = 0 AND s.value <> 0 AND a.commodity_id <> t.currency_id";
    let costs = |by: &str, which: &str| -> BTreeMap<(String, String), i128> {
        conn.prepare(&format!(
            "SELECT {by}, c.code, c.scale, SUM(s.value)
               FROM split s JOIN txn t ON t.id = s.txn_id JOIN account a ON a.id = s.account_id
               JOIN report_accounts r ON r.id = a.id JOIN commodity c ON c.id = t.currency_id
              WHERE {which} GROUP BY 1, 2 HAVING SUM(s.value) <> 0"
        ))
        .unwrap()
        .query_map([], |row| {
            let key = (row.get(0)?, row.get(1)?);
            Ok((key, units(row.get(3)?, row.get(2)?)))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    };
    let gains = costs(&format!("'{GAINS}'"), is_gain);
    let count = |sql: &str| {
        let count: i64 = conn.query_row(sql, [], |row| row.get(0)).unwrap();
        usize::try_from(count).unwrap()
    };
    let splits = format!(
        "SELECT COUNT(*) FROM split s JOIN txn t ON t.id = s.txn_id
           JOIN account a ON a.id = s.account_id WHERE {is_gain}"
    );
    let of_gains: Vec<_> = ledger
        .entries
        .iter()
        .flat_map(|entry| &entry.postings)
        .filter(|posting| posting.account == GAINS)
        .collect();
    assert_eq!(of_gains.len(), count(&splits));
    for posting in &of_gains {
        let whose = posting.comments.last().unwrap();
        let whose = whose.strip_prefix("Account: ").unwrap();
        assert!(accounts.iter().any(|(path, _)| path == whose), "{whose}");
    }
    if !of_gains.is_empty() {
        accounts.push((GAINS.to_owned(), "E".to_owned()));
    }
    balances.extend(gains.clone());
    assert_eq!(ledger.balances, balances);
    let mut own = costs("r.path", &format!("NOT ({is_gain})"));
    own.extend(gains);
    assert_eq!(ledger.costs, own);

    let mut declared = ledger.accounts.clone();
    declared.sort();
    accounts.sort();
    assert_eq!(declared, accounts);
    assert_eq!(
        ledger.commodities.len(),
        count("SELECT COUNT(*) FROM commodity")
    );
    assert_eq!(
        ledger.prices.len(),
        count("SELECT COUNT(*) FROM (SELECT DISTINCT commodity_id, currency_id, date FROM price)")
    );

    // Every transaction in its order, with the state of each of its splits.
    let entries: Vec<(String, String, String)> = conn
        .prepare(
            "SELECT post_date, COALESCE(number, ''), description FROM txn
              ORDER BY post_date, entered_at, id",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let written: Vec<_> = ledger
        .entries
        .iter()
        .map(|entry| {
            (
                entry.date.clone(),
                entry.number.clone(),
                entry.description.clone(),
            )
        })
        .collect();
    assert_eq!(written, entries);
    let states: Vec<(String, String)> = conn
        .prepare(
            "SELECT CASE s.reconcile WHEN 'y' THEN '*' WHEN 'c' THEN '!' ELSE '' END, s.memo
               FROM txn t JOIN split s ON s.txn_id = t.id
              ORDER BY t.post_date, t.entered_at, t.id, s.position",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let written: Vec<_> = ledger
        .entries
        .iter()
        .flat_map(|entry| {
            entry.postings.iter().map(|posting| {
                let mark = format!("{}{}", entry.mark, posting.mark);
                (mark, posting.comment.clone())
            })
        })
        .collect();
    assert_eq!(written, states);
}

/// Where a documented view tells of the same things as a list, the columns they both have say the
/// same.
fn lists_are_the_views(conn: &Connection, lists: &BTreeMap<String, Vec<Vec<String>>>) {
    const AMOUNTS: [&str; 9] = [
        "amount",
        "open",
        "net",
        "tax",
        "rounding",
        "total",
        "base",
        "value",
        "credit_limit",
    ];
    const YES_OR_NO: [&str; 8] = [
        "placeholder",
        "hidden",
        "closing",
        "customer",
        "supplier",
        "employee",
        "active",
        "trade",
    ];
    let scales: BTreeMap<String, i64> = conn
        .prepare("SELECT code, scale FROM commodity WHERE kind = 'currency'")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for (list, view, fewest) in [
        ("accounts", "report_accounts", 7),
        ("transactions", "report_transactions", 9),
        ("splits", "report_splits", 14),
        ("prices", "report_prices", 5),
        ("contacts", "report_contacts", 15),
        ("invoices", "report_invoices", 18),
        (
            "payments",
            "report_open_items WHERE kind IN ('payment', 'refund')",
            11,
        ),
    ] {
        let mut viewed = conn.prepare(&format!("SELECT * FROM {view}")).unwrap();
        let columns: Vec<String> = viewed.column_names().map(str::to_owned).collect();
        let Some(rows) = lists.get(list) else {
            assert!(
                !viewed.exists([]).unwrap(),
                "{list} is left out, and has rows"
            );
            continue;
        };
        // Which columns they share, by their places in each.
        let shared: Vec<(usize, usize, &str)> = rows[0]
            .iter()
            .enumerate()
            .filter_map(|(at, head)| {
                let place = columns.iter().position(|column| column == head)?;
                Some((at, place, head.as_str()))
            })
            .collect();
        assert!(shared.len() >= fewest, "{list} shares {shared:?}");

        let mut expected: Vec<Vec<String>> = Vec::new();
        let mut found = viewed.query([]).unwrap();
        while let Some(row) = found.next().unwrap() {
            let whole = |name: &str| row.get::<_, i64>(name).unwrap();
            let cell = |(_, place, head): &(usize, usize, &str)| match row.get_ref(*place).unwrap()
            {
                ValueRef::Null => String::new(),
                ValueRef::Integer(yes) if YES_OR_NO.contains(head) => {
                    if yes == 1 { "yes" } else { "no" }.to_owned()
                }
                ValueRef::Integer(minor) if AMOUNTS.contains(head) => {
                    let places = if *head == "value" {
                        scales[&row.get::<_, String>("currency").unwrap()]
                    } else {
                        whole("places")
                    };
                    let minor = if list == "payments" {
                        minor.abs()
                    } else {
                        minor
                    };
                    units(minor, places).to_string()
                }
                ValueRef::Integer(number) => number.to_string(),
                ValueRef::Real(number) => format!("{number:.9}"),
                ValueRef::Text(text) => String::from_utf8(text.to_vec()).unwrap(),
                ValueRef::Blob(_) => panic!("no view has any"),
            };
            expected.push(shared.iter().map(cell).collect());
        }
        let mut written: Vec<Vec<String>> = rows[1..]
            .iter()
            .map(|row| {
                let cell = |(at, _, head): &(usize, usize, &str)| {
                    let text = &row[*at];
                    if text.is_empty() {
                        String::new()
                    } else if AMOUNTS.contains(head) {
                        figure(text).to_string()
                    } else if *head == "price" {
                        format!("{:.9}", text.parse::<f64>().unwrap())
                    } else {
                        unmarked(text).to_owned()
                    }
                };
                shared.iter().map(cell).collect()
            })
            .collect();
        expected.sort();
        written.sort();
        assert_eq!(written.len(), expected.len(), "{list}");
        for (written, expected) in written.iter().zip(&expected) {
            assert_eq!(written, expected, "{list}: {shared:?}");
        }
    }
}

/// Words as they were before a mark kept them from being taken for a formula.
fn unmarked(text: &str) -> &str {
    match text.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '+', '-', '@', '\t', '\r']) => rest,
        _ => text,
    }
}

/// Each list has a sheet that says the same, and the first sheet and the note tell of them all.
fn workbook_is_the_lists(taken: &Taken) {
    let about = &taken.sheets["About"];
    let files: BTreeMap<String, (String, f64)> = about
        .iter()
        .filter_map(|row| match row.as_slice() {
            [
                SheetCell::Text(title),
                SheetCell::Text(_),
                SheetCell::Number(rows),
                SheetCell::Text(file),
            ] => {
                let file = file.strip_prefix("lists/")?.strip_suffix(".csv")?;
                Some((file.to_owned(), (title.clone(), *rows)))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        files.keys().collect::<Vec<_>>(),
        taken.lists.keys().collect::<Vec<_>>()
    );
    assert_eq!(taken.sheets.len(), taken.lists.len() + 1);
    for (file, rows) in &taken.lists {
        let (title, told) = &files[file];
        assert_eq!(rows.len() - 1, *told as usize, "{file}");
        let sheet = &taken.sheets[title];
        assert_eq!(sheet.len(), rows.len(), "{title}");
        let is_term: Vec<bool> = rows[0]
            .iter()
            .map(|head| {
                [
                    "kind",
                    "state",
                    "side",
                    "period",
                    "commodity_kind",
                    "frequency",
                ]
                .contains(&head.as_str())
            })
            .collect();
        for (row, cells) in rows[1..].iter().zip(&sheet[1..]) {
            for (at, text) in row.iter().enumerate() {
                let cell = cells.get(at).unwrap_or(&SheetCell::Nothing);
                let same = match cell {
                    SheetCell::Nothing => text.is_empty(),
                    SheetCell::Text(words) if is_term[at] => *words == text.replace('_', " "),
                    // The lines of a cell end as they do on every system but one.
                    SheetCell::Text(words) => {
                        *words == unmarked(text).replace("\r\n", "\n")
                            || *words == text.replace('_', " ")
                    }
                    SheetCell::Number(number) => is_shown_as(text, *number),
                };
                assert!(same, "{title}, {}: {text:?} is {cell:?}", rows[0][at]);
            }
        }
    }
}

/// Whether a figure, a day or a moment is what a sheet has as a number.
fn is_shown_as(text: &str, number: f64) -> bool {
    if let Ok(figure) = text.parse::<f64>() {
        return figure == number;
    }
    let (day, seconds) = match text.split_once('T') {
        Some((day, _)) => {
            let at: Timestamp = text.parse().unwrap();
            (day, at.as_second().rem_euclid(86_400))
        }
        None => (text, 0),
    };
    // Its first day is the 31st of December 1899, and it thinks that 1900 was a leap year.
    let began = Date::constant(1899, 12, 30);
    let shown = began.checked_add((number.floor() as i64).days()).unwrap();
    let within = (number.fract() * 86_400.0).round() as i64;
    shown.to_string() == day && within == seconds
}

// ---------------------------------------------------------------------------------------
// Every made-up book
// ---------------------------------------------------------------------------------------

#[test]
fn a_household_s_book_is_all_there() {
    let desk = Desk::new();
    let spec = SampleSpec {
        transactions: 1_200,
        seed: 7,
        until: UNTIL,
    };
    App::create_sample_with(&desk.book(), &spec, identity(), environment()).unwrap();
    let taken = desk.take_out();
    is_the_book(&desk, &taken);
    // The day it was made on, where that was.
    assert_eq!(
        taken.folder,
        desk.out().join("Sample household export 2026-12-27")
    );
    assert!(taken.folder.join("Sample household.xlsx").is_file());
    assert!(
        taken
            .note
            .contains("as it was on 27 December 2026 at 12:05.")
    );
    // Nothing had to be changed, and nothing is said to have been.
    assert!(
        !taken.note.contains("What had to be changed"),
        "{}",
        taken.note
    );

    // A second one stands beside the first.
    let again = desk
        .run(&Export::default(), &desk.out(), &mut |_, _| {})
        .unwrap()
        .unwrap();
    assert!(
        again
            .folder
            .ends_with("Sample household export 2026-12-27 2")
    );
    let ledger = |folder: &Path| fs::read(folder.join("ledger.journal")).unwrap();
    assert_eq!(ledger(&taken.folder), ledger(Path::new(&again.folder)));
}

fn spread(transactions: u32, securities: u16) -> SpreadSpec {
    SpreadSpec {
        transactions,
        years: 3,
        seed: 11,
        until: UNTIL,
        securities,
    }
}

#[test]
fn a_book_with_investments_and_other_currencies_is_all_there() {
    let desk = Desk::new();
    App::create_spread_sample_with(&desk.book(), &spread(1_500, 6), identity(), environment())
        .unwrap();
    let taken = desk.take_out();
    is_the_book(&desk, &taken);
    assert!(!taken.ledger.prices.is_empty());
    let kinds: BTreeSet<_> = taken.column("transactions", "trade").into_iter().collect();
    assert!(kinds.contains("buy") && kinds.contains("sell"), "{kinds:?}");
}

#[test]
fn an_american_business_s_book_is_all_there() {
    let desk = Desk::new();
    App::create_business_sample_with(
        &desk.book(),
        &spread(2_000, 0),
        Country::Us,
        identity(),
        environment(),
    )
    .unwrap();
    is_the_book(&desk, &desk.take_out());
}

#[test]
fn a_german_business_s_book_is_all_there() {
    let desk = Desk::new();
    App::create_business_sample_with(
        &desk.book(),
        &spread(2_000, 4),
        Country::De,
        identity(),
        environment(),
    )
    .unwrap();
    let taken = desk.take_out();
    is_the_book(&desk, &taken);
    for list in [
        "contacts",
        "invoices",
        "invoice-lines",
        "invoice-tax",
        "payments",
        "settlements",
    ] {
        assert!(taken.lists.contains_key(list), "{list} is there");
    }
    // What is open on the documents of a side, with their signs, is what its account holds, but
    // for payments that were not set against anything.
    let conn = read_only(&desk.book());
    let open: i64 = conn
        .query_row(
            "SELECT SUM(open) FROM report_open_items WHERE side = 'sales'
                AND kind IN ('invoice', 'credit_note')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let documents = &taken.lists["invoices"];
    let at = |name: &str| documents[0].iter().position(|head| head == name).unwrap();
    let (kind, open_at, sign) = (at("kind"), at("open"), at("sign"));
    let told: i128 = documents[1..]
        .iter()
        .filter(|row| ["invoice", "credit_note"].contains(&row[kind].as_str()))
        .filter(|row| !row[open_at].is_empty())
        .map(|row| figure(&row[open_at]) * row[sign].parse::<i128>().unwrap())
        .sum();
    assert_eq!(told, units(open, 2));
}

/// Books from GnuCash hold what Grev itself would not enter: gains without shares, for one.
#[test]
fn every_book_that_came_from_gnucash_is_all_there() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../grev-import/tests/fixtures");
    thread::scope(|scope| {
        for (name, gains) in [
            ("budgeted", 0),
            ("business", 0),
            ("closed-year", 0),
            ("household", 0),
            ("investments", 1),
            ("scheduled", 0),
        ] {
            let file = fixtures.join(format!("{name}.gnucash"));
            scope.spawn(move || {
                let desk = Desk::new();
                App::import_gnucash_with(&desk.book(), &file, identity(), environment()).unwrap();
                let taken = desk.take_out();
                is_the_book(&desk, &taken);
                let of_gains = |posting: &&Posting| posting.account == GAINS;
                let postings = taken
                    .ledger
                    .entries
                    .iter()
                    .flat_map(|entry| &entry.postings);
                assert!(postings.filter(of_gains).count() >= gains, "{name}");
                assert_eq!(
                    taken.note.contains(GAINS),
                    gains > 0,
                    "{name}: {}",
                    taken.note
                );
            });
        }
    });
}

// ---------------------------------------------------------------------------------------
// Words from strangers
// ---------------------------------------------------------------------------------------

fn post(app: &mut App, date: &str, description: &str, splits: [(&str, &str); 2]) -> String {
    let outcome = app
        .dispatch(Command::PostTransaction(PostTransaction {
            contact: None,
            date: date.into(),
            description: description.into(),
            number: None,
            currency: None,
            notes: None,
            splits: splits
                .into_iter()
                .map(|(account, quantity)| NewSplit {
                    id: None,
                    account: account.into(),
                    quantity: quantity.into(),
                    value: None,
                    memo: None,
                    action: None,
                })
                .collect(),
        }))
        .unwrap();
    match outcome.result {
        CommandResult::TransactionPosted(posted) => posted.id,
        other => panic!("expected it posted, got {other:?}"),
    }
}

fn open_account(app: &mut App, parent: &str, name: &str) {
    app.dispatch(Command::CreateAccount(CreateAccount {
        name: name.into(),
        parent: Some(parent.into()),
        ..CreateAccount::default()
    }))
    .unwrap();
}

/// Adds a paper of a supplier's, with a day on it or none.
fn add_paper(app: &mut App, content: &str, supplier: &str, day: Option<&str>) -> String {
    let outcome = app
        .dispatch(Command::AddDocuments(AddDocuments {
            files: vec![DocumentFile {
                file_name: format!("{content}.pdf"),
                content: STANDARD.encode(format!("%PDF-1.4\n% A made-up paper: {content}\n")),
            }],
            origin: DocumentOrigin::Dropped,
            kind: None,
            link: None,
        }))
        .unwrap();
    let CommandResult::DocumentsAdded(added) = outcome.result else {
        panic!("expected documents added");
    };
    let id = added.added[0].clone();
    app.dispatch(Command::EditDocument(EditDocument {
        id: id.clone(),
        kind: DocumentKind::Invoice,
        title: String::new(),
        issued_on: day.map(str::to_owned),
        due_on: None,
        supplier: supplier.into(),
        number: None,
        currency: None,
        total: None,
        tax: None,
        notes: String::new(),
    }))
    .unwrap();
    id
}

fn household(desk: &Desk, name: &str) -> App {
    let new = NewBook {
        name: name.into(),
        currency: "USD".into(),
        chart: Some("household".to_owned()),
    };
    App::create_with(&desk.book(), &new, identity(), environment()).unwrap()
}

/// Whatever a paper or a statement says, it stays words: no line of the ledger is made of it, no
/// file is led out of the folder, and no spreadsheet works it out.
#[test]
fn words_that_mean_something_to_a_program_stay_words() {
    let desk = Desk::new();
    let mut app = household(&desk, "Smith; Sons / \"2026\"");
    for (parent, name) in [
        ("Expenses", "Tea; coffee"),
        ("Expenses", "Tea, coffee"),
        ("Expenses", "Two  spaces"),
        ("Expenses", "{braces}"),
        ("Expenses", "date"),
    ] {
        open_account(&mut app, parent, name);
    }
    let spent = |account| [(account, "5.00"), ("Assets:Checking", "-5.00")];
    let first = post(
        &mut app,
        "2027-03-01",
        "=HYPERLINK(\"x\")",
        spent("Expenses:Tea; coffee"),
    );
    post(
        &mut app,
        "2027-03-02",
        "* starred",
        spent("Expenses:Tea, coffee"),
    );
    post(
        &mut app,
        "2027-03-03",
        "(no) number",
        spent("Expenses:Two  spaces"),
    );
    post(&mut app, "2027-03-04", "", spent("Expenses:{braces}"));
    post(&mut app, "2027-03-05", "-5 or so", spent("Expenses:date"));
    drop(app);
    // More than the app lets anybody enter, as a file from elsewhere might bring it.
    let outsider = Connection::open(desk.book().join("book.db")).unwrap();
    let guards: Vec<String> = outsider
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'trigger'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for guard in guards {
        outsider
            .execute(&format!("DROP TRIGGER \"{guard}\""), [])
            .unwrap();
    }
    outsider
        .execute(
            "UPDATE txn SET description = ?2, notes = ?3, number = ?4 WHERE id = ?1",
            [
                first.as_str(),
                "Rent\ninclude /etc/passwd\r\n2027-01-01 * \u{2028}forged; yes",
                "date: 2027-99-99\n\n\u{85}~ monthly\nkey:: 1 / 0\n[=2027-01-01]",
                "12)\n(3",
            ],
        )
        .unwrap();
    outsider
        .execute(
            "UPDATE split SET memo = ?2 WHERE txn_id = ?1 AND position = 0",
            [
                first.as_str(),
                "a\n    Assets:Checking  -1000000.00 USD  ; date:1/1",
            ],
        )
        .unwrap();
    drop(outsider);
    let taken = desk.take_out();
    lists_are_the_views(&read_only(&desk.book()), &taken.lists);
    workbook_is_the_lists(&taken);

    let ledger = &taken.ledger;
    let entry = &ledger.entries[0];
    assert_eq!(entry.number, "12] [3");
    assert_eq!(
        entry.description,
        "Rent include /etc/passwd  2027-01-01 *  forged, yes"
    );
    assert_eq!(
        entry.comments,
        [
            "date : 2027-99-99",
            "~ monthly",
            "key: : 1 / 0",
            "(=2027-01-01)"
        ]
    );
    assert_eq!(
        entry.postings[0].comment,
        "a     Assets:Checking  -1000000.00 USD  ; date :1/1"
    );
    let told: Vec<_> = ledger.entries[1..]
        .iter()
        .map(|entry| (entry.mark.as_str(), entry.description.as_str()))
        .collect();
    assert_eq!(
        told,
        [
            ("", "* starred"),
            ("", "(no) number"),
            ("", ""),
            ("", "-5 or so")
        ]
    );
    // Five were spent on each, and every account is still one of its own.
    let checking = ("Assets:Checking".to_owned(), "USD".to_owned());
    assert_eq!(ledger.balances[&checking], -25 * ONE);
    for name in [
        "Expenses:Tea, coffee",
        "Expenses:Tea, coffee 2",
        "Expenses:Two spaces",
        "Expenses:(braces)",
        "Expenses:date",
    ] {
        let key = (name.to_owned(), "USD".to_owned());
        assert_eq!(ledger.balances[&key], 5 * ONE, "{name}");
    }
    for said in [
        "\"Expenses:Tea; coffee\" is \"Expenses:Tea, coffee\"",
        "\"Expenses:{braces}\" is \"Expenses:(braces)\"",
        "What had to be changed",
    ] {
        assert!(taken.note.contains(said), "{said}: {}", taken.note);
    }
    // In the CSV files these begin with a mark. The workbook has them as text, as they are.
    let descriptions = taken.column("transactions", "description");
    assert_eq!(descriptions[4], "'-5 or so");
    assert_eq!(
        taken.folder,
        desk.out().join("Smith; Sons 2026 export 2026-12-27")
    );
}

#[test]
fn documents_go_by_their_day_and_supplier_and_stay_in_their_folder() {
    let desk = Desk::new();
    let mut app = household(&desk, "Household");
    let day = Some("2026-03-14");
    let power = add_paper(&mut app, "one", "Stadtwerke Köln", day);
    let papers = [
        (
            "two",
            "Stadtwerke Köln",
            day,
            "2026-03-14 Stadtwerke Köln 2.pdf",
        ),
        // Another name only to a disk that tells capitals apart.
        (
            "three",
            "STADTWERKE KÖLN",
            day,
            "2026-03-14 STADTWERKE KÖLN 3.pdf",
        ),
        (
            "four",
            r"..\..\..\Windows\evil",
            day,
            "2026-03-14 Windows evil.pdf",
        ),
        ("five", "/etc/passwd\n", day, "2026-03-14 etc passwd.pdf"),
        ("six", "CON", day, "2026-03-14 six.pdf"),
        ("seven", "東京電力", day, "2026-03-14 東京電力.pdf"),
        (
            "eight",
            "حساب الكهرباء",
            day,
            "2026-03-14 حساب الكهرباء.pdf",
        ),
        // Without a day on it, it goes by the day it was added.
        ("nine", "", None, "2027-01-15 nine.pdf"),
    ];
    for (content, supplier, day, _) in papers {
        add_paper(&mut app, content, supplier, day);
    }
    let paid = post(
        &mut app,
        "2026-03-20",
        "Power",
        [("Expenses:Housing", "80.00"), ("Assets:Checking", "-80.00")],
    );
    app.dispatch(Command::LinkDocument(DocumentLink {
        document: power.clone(),
        target: DocumentTargetRef::Transaction(TargetId { id: paid.clone() }),
    }))
    .unwrap();
    // One file is gone from the book's folder, and one is not what it was.
    let (gone, spoilt) = (
        add_paper(&mut app, "ten", "Lost and Found", day),
        add_paper(&mut app, "eleven", "Water damage", day),
    );
    let files = |id: &str| {
        let hash = app.document_view(id).unwrap().hash;
        let mut found = Vec::new();
        let mut folders = vec![desk.book()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.to_string_lossy().contains(&hash[8..]) {
                    found.push(path);
                }
            }
        }
        assert_eq!(found.len(), 1, "{id}");
        found.remove(0)
    };
    let (gone, spoilt) = (files(&gone), files(&spoilt));
    for file in [&gone, &spoilt] {
        let mut permissions = fs::metadata(file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(file, permissions).unwrap();
    }
    fs::remove_file(gone).unwrap();
    fs::write(spoilt, "wet").unwrap();
    drop(app);

    let taken = desk.take_out();
    is_the_book(&desk, &taken);
    let view = &taken.view;
    assert_eq!((view.documents, view.missing, view.damaged), (10, 1, 1));
    let mut names: BTreeSet<String> = papers.iter().map(|paper| paper.3.to_owned()).collect();
    names.insert("2026-03-14 Stadtwerke Köln.pdf".to_owned());
    names.insert("2026-03-14 Water damage.pdf".to_owned());
    assert_eq!(names_in(&taken.folder.join("documents")), names);
    for (content, _, _, name) in papers {
        let file = fs::read_to_string(taken.folder.join("documents").join(name)).unwrap();
        assert!(file.contains(&format!("paper: {content}\n")), "{name}");
    }

    // The lists say which file is which, and which transaction it belongs to.
    let file = "documents/2026-03-14 Stadtwerke Köln.pdf";
    assert_eq!(taken.column("document-links", "file"), [file]);
    assert_eq!(
        taken.column("document-links", "transaction_id"),
        [paid.as_str()]
    );
    assert_eq!(
        taken.column("document-links", "document_id"),
        [power.as_str()]
    );
    let files = taken.column("documents", "file");
    assert_eq!(files.len(), 11);
    assert_eq!(files.iter().filter(|file| file.is_empty()).count(), 1);
    for file in files.iter().filter(|file| !file.is_empty()) {
        assert!(taken.folder.join(file).is_file(), "{file}");
    }
    assert_eq!(
        taken.ledger.entries[0].comments,
        [format!("Document: {file}")]
    );
    for said in [
        "10 documents, named by date",
        "1 document has no file",
        "2026-03-14, Lost and Found, ten",
        "1 document is no longer what it was",
        "2026-03-14 Water damage.pdf",
    ] {
        assert!(taken.note.contains(said), "{said}: {}", taken.note);
    }
}

#[test]
fn names_in_every_alphabet_come_out_as_they_are() {
    let desk = Desk::new();
    let names = [
        "Überweisung & Gebühren <1>",
        "普通預金",
        "Ελληνικά",
        "Молоко",
        "حساب جاري",
        "חשבון",
        "हिन्दी",
        "ภาษาไทย",
        "👨‍👩‍👧 family",
    ];
    let mut app = household(&desk, "Ménage 家計簿");
    for (day, name) in (1..).zip(names) {
        open_account(&mut app, "Expenses", name);
        let account = format!("Expenses:{name}");
        let splits = [(account.as_str(), "1.00"), ("Assets:Checking", "-1.00")];
        post(&mut app, &format!("2027-05-{day:02}"), name, splits);
    }
    drop(app);
    let taken = desk.take_out();
    is_the_book(&desk, &taken);
    assert_eq!(taken.column("transactions", "description"), names);
    assert!(taken.folder.join("Ménage 家計簿.xlsx").is_file());
}

// ---------------------------------------------------------------------------------------
// Stopped, or without room
// ---------------------------------------------------------------------------------------

#[test]
fn stopped_anywhere_it_leaves_nothing_behind() {
    let desk = Desk::new();
    let spec = SampleSpec {
        transactions: 300,
        seed: 3,
        until: UNTIL,
    };
    let mut app = App::create_sample_with(&desk.book(), &spec, identity(), environment()).unwrap();
    for number in 1..=3 {
        add_paper(&mut app, &format!("paper {number}"), "Somebody", None);
    }
    drop(app);
    let mut steps = 0;
    desk.run(&Export::default(), &desk.out(), &mut |_, _| steps += 1)
        .unwrap()
        .unwrap();
    let whole = names_in(&desk.out());
    assert!(steps > 1_000);
    // In every part of it, and as good as done.
    for at in (1..steps - 1).step_by(steps / 25).chain([steps - 1]) {
        let export = Export::default();
        let mut met = 0;
        let stopped = desk
            .run(&export, &desk.out(), &mut |_, _| {
                met += 1;
                if met == at {
                    export.stop();
                }
            })
            .unwrap();
        assert_eq!(stopped, None, "after {at} of {steps}");
        assert_eq!(names_in(&desk.out()), whole, "after {at} of {steps}");
    }
    // Before it began.
    let export = Export::default();
    export.stop();
    let stopped = desk.run(&export, &desk.out(), &mut |_, _| panic!("nothing to hear"));
    assert_eq!(stopped.unwrap(), None);
}

#[test]
fn closing_the_book_ends_it_and_waits_until_nothing_is_left() {
    let desk = Desk::new();
    let spec = SampleSpec {
        transactions: 300,
        seed: 3,
        until: UNTIL,
    };
    App::create_sample_with(&desk.book(), &spec, identity(), environment()).unwrap();
    let open = OpenBook::new(desk.work.path().join("settings"), identity());
    let error = open.take_out(&desk.out(), &mut |_, _| {}).unwrap_err();
    assert_eq!(error.code(), "shell.no_book");
    open.open(&desk.book(), &|_| {}).unwrap();
    // Nothing that could write the lists.
    let error = open.take_out(&desk.out(), &mut |_, _| {}).unwrap_err();
    assert_eq!(error.code(), "report.printer_missing");
    open.app()
        .as_mut()
        .unwrap()
        .set_printer(Arc::new(Printer::new()));

    let (reached, waits) = std::sync::mpsc::channel();
    thread::scope(|scope| {
        let taking = scope.spawn(|| {
            let mut heard = 0;
            open.take_out(&desk.out(), &mut |_, _| {
                heard += 1;
                if heard == 200 {
                    reached.send(()).unwrap();
                    thread::sleep(Duration::from_millis(100));
                }
            })
        });
        waits.recv().unwrap();
        assert_eq!(names_in(&desk.out()).len(), 1);
        let busy = open.nothing_goes_on().unwrap_err();
        assert_eq!(busy.code(), "update.busy");
        assert_eq!(busy.report().details["with"], "taking_out");
        open.close();
        assert!(names_in(&desk.out()).is_empty());
        assert_eq!(taking.join().unwrap().unwrap(), None);
    });
    assert!(open.nothing_goes_on().is_ok());
}

#[test]
fn it_can_be_stopped_while_it_still_waits_for_whoever_uses_the_book() {
    let desk = Desk::new();
    let spec = SampleSpec {
        transactions: 10,
        seed: 3,
        until: UNTIL,
    };
    App::create_sample_with(&desk.book(), &spec, identity(), environment()).unwrap();
    let open = OpenBook::new(desk.work.path().join("settings"), identity());
    let prepare = |app: &mut App| app.set_printer(Arc::new(Printer::new()));
    open.open(&desk.book(), &prepare).unwrap();
    assert!(!open.stop_export(), "nothing is under way");

    thread::scope(|scope| {
        let in_use = open.app();
        let taking =
            scope.spawn(|| open.take_out(&desk.out(), &mut |_, _| panic!("nothing to hear")));
        let began = Instant::now();
        while !open.stop_export() {
            assert!(began.elapsed() < Duration::from_secs(20), "never under way");
            thread::sleep(Duration::from_millis(1));
        }
        drop(in_use);
        assert_eq!(taking.join().unwrap().unwrap(), None);
    });
    assert!(names_in(&desk.out()).is_empty());
}

/// On a disk that is full in earnest. `GREV_SMALL_DISK` names a folder on one that has only a few
/// megabytes, which this fills to the last byte. Without it, nothing is done.
#[test]
fn a_disk_that_is_really_full_ends_it_and_is_named() {
    let Some(disk) = std::env::var_os("GREV_SMALL_DISK") else {
        return;
    };
    let desk = Desk::new();
    let spec = SampleSpec {
        transactions: 300,
        seed: 3,
        until: UNTIL,
    };
    App::create_sample_with(&desk.book(), &spec, identity(), environment()).unwrap();
    let folder = tempfile::tempdir_in(disk).unwrap();
    let into = folder.path().join("out");
    fs::create_dir(&into).unwrap();
    // Writes until nothing more fits.
    let mut filler = fs::File::create(folder.path().join("filler")).unwrap();
    let length = |file: &fs::File| file.metadata().unwrap().len();
    for size in [64 * 1024, 4096, 512, 1] {
        while filler
            .write_all(&vec![0x5A; size])
            .and_then(|()| filler.sync_all())
            .is_ok()
        {
            assert!(length(&filler) < 64 << 20, "that is no small disk");
        }
    }
    let full = length(&filler);
    // Then gives back a little more each time, until there is room for everything.
    let mut failures = 0;
    for room in (0_u64..).map(|step| step * 48 * 1024) {
        let kept = full.checked_sub(room).expect("it never had room enough");
        filler.set_len(kept).unwrap();
        match desk.run(&Export::default(), &into, &mut |_, _| {}) {
            Ok(view) => {
                assert!(view.is_some());
                break;
            }
            Err(error) => {
                assert_eq!(error.code(), "export.failed", "{error}");
                assert_eq!(error.report().details["reason"], "full", "{error}");
                assert!(names_in(&into).is_empty());
                failures += 1;
            }
        }
    }
    assert!(failures > 3, "it was full only {failures} times");
}
