//! OFX, the Open Financial Exchange format, and Quicken's QFX, which is OFX with a few
//! extra elements.
//!
//! OFX 1 is SGML: an element holding a value usually has no closing tag, so `<TRNAMT>-5.00`
//! simply runs on to the next tag. OFX 2 is XML, with every tag closed. One reader handles
//! both: an element followed by text is a value, closed by whatever tag comes next, and an
//! element followed by another tag holds others, closed by its own end tag.

use books_domain::Date;

use super::text::{self, Marks};
use super::{Balance, Format, LineProblem, Note, Statement, StatementError, StatementLine};

/// One element of the file: a value, or a group of elements.
#[derive(Debug, Default)]
struct Node {
    name: String,
    value: Option<String>,
    children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// The value at the end of a path of child names, if it has one that is not empty.
    fn value_at(&self, path: &[&str]) -> Option<&str> {
        let mut node = self;
        for name in path {
            node = node.child(name)?;
        }
        node.value.as_deref().filter(|value| !value.is_empty())
    }

    /// Every element of this name below this one, in the order they appear.
    fn find_all<'a>(&'a self, name: &str, found: &mut Vec<&'a Node>) {
        for child in &self.children {
            if child.name == name {
                found.push(child);
            } else {
                child.find_all(name, found);
            }
        }
    }
}

enum Token {
    Start(String),
    End(String),
    Text(String),
}

pub(super) fn read(bytes: &[u8], part: usize) -> Result<Statement, StatementError> {
    // The header is plain ASCII in any file but one with a byte-order mark, which says its
    // own encoding.
    let label = find_ofx(bytes).and_then(|start| header_encoding(&bytes[..start]));
    let text = text::decode(bytes, label.as_deref());
    let body_start = find_ofx(text.as_bytes()).ok_or(StatementError::Unrecognised)?;
    let root = tree(tokens(&text[body_start..]));

    let mut statements = Vec::new();
    root.find_all("STMTRS", &mut statements);
    root.find_all("CCSTMTRS", &mut statements);
    if statements.is_empty() {
        let mut investments = Vec::new();
        root.find_all("INVSTMTRS", &mut investments);
        return Err(if investments.is_empty() {
            StatementError::Empty
        } else {
            StatementError::Investment
        });
    }

    // A file may hold statements for several accounts, and more than one for the same
    // account. Each account's statements are read as one.
    let mut groups: Vec<(Option<String>, Vec<&Node>)> = Vec::new();
    for statement in statements {
        let account = statement
            .value_at(&["BANKACCTFROM", "ACCTID"])
            .or_else(|| statement.value_at(&["CCACCTFROM", "ACCTID"]))
            .map(str::to_owned);
        match groups.iter_mut().find(|(seen, _)| *seen == account) {
            Some((_, members)) => members.push(statement),
            None => groups.push((account, vec![statement])),
        }
    }
    let read: Vec<Statement> = groups
        .into_iter()
        .map(|(account, members)| account_statement(account, &members))
        .collect();
    super::choose(read, part)
}

fn account_statement(account: Option<String>, members: &[&Node]) -> Statement {
    let mut statement = Statement::new(Format::Ofx);
    statement.account = account;
    let mut entry = 0_u32;
    let mut zero = 0_u32;
    let mut corrections = 0_u32;
    for member in members {
        if statement.currency.is_none() {
            statement.currency = member.value_at(&["CURDEF"]).map(str::to_owned);
        }
        if let Some(list) = member.child("BANKTRANLIST") {
            let starts = list.value_at(&["DTSTART"]).and_then(text::compact_date);
            let ends = list.value_at(&["DTEND"]).and_then(text::compact_date);
            statement.starts_on = earliest(statement.starts_on, starts);
            statement.ends_on = latest(statement.ends_on, ends);
            for transaction in list.children_named("STMTTRN") {
                entry += 1;
                if transaction.child("CORRECTFITID").is_some() {
                    corrections += 1;
                    continue;
                }
                match line(transaction, entry) {
                    Ok(Some(line)) => statement.lines.push(line),
                    Ok(None) => zero += 1,
                    Err(problem) => statement.problems.push(problem),
                }
            }
        }
        if let Some(ledger) = member.child("LEDGERBAL") {
            let amount = ledger
                .value_at(&["BALAMT"])
                .and_then(|amount| text::decimal(amount, Marks::Either));
            let date = ledger.value_at(&["DTASOF"]).and_then(text::compact_date);
            if let Some(amount) = amount {
                let later = match (&statement.closing, date) {
                    (
                        Some(Balance {
                            date: Some(seen), ..
                        }),
                        Some(date),
                    ) => date >= *seen,
                    _ => true,
                };
                if later {
                    statement.closing = Some(Balance { amount, date });
                }
            }
        }
    }
    statement.add_note(Note::ZERO_LEFT_OUT, zero);
    statement.add_note(Note::CORRECTIONS_LEFT_OUT, corrections);
    statement
}

/// One transaction. `Ok(None)` for one with no amount, which is left out.
fn line(transaction: &Node, entry: u32) -> Result<Option<StatementLine>, LineProblem> {
    let posted = transaction
        .value_at(&["DTPOSTED"])
        .or_else(|| transaction.value_at(&["DTUSER"]));
    let date = posted
        .and_then(text::compact_date)
        .ok_or_else(|| LineProblem::date(entry, posted.unwrap_or_default()))?;
    let written = transaction.value_at(&["TRNAMT"]).unwrap_or_default();
    let amount =
        text::decimal(written, Marks::Either).ok_or_else(|| LineProblem::amount(entry, written))?;
    if text::is_zero(&amount) {
        return Ok(None);
    }
    let payee = transaction
        .value_at(&["NAME"])
        .or_else(|| transaction.value_at(&["PAYEE", "NAME"]))
        .unwrap_or_default();
    Ok(Some(StatementLine {
        bank_id: transaction.value_at(&["FITID"]).map(str::to_owned),
        date,
        value_date: transaction
            .value_at(&["DTAVAIL"])
            .and_then(text::compact_date),
        amount,
        payee: text::tidy(payee),
        memo: text::tidy(transaction.value_at(&["MEMO"]).unwrap_or_default()),
        number: transaction
            .value_at(&["CHECKNUM"])
            .or_else(|| transaction.value_at(&["REFNUM"]))
            .map(str::to_owned),
        kind: transaction.value_at(&["TRNTYPE"]).map(str::to_owned),
        category: None,
        entry,
    }))
}

fn earliest(a: Option<Date>, b: Option<Date>) -> Option<Date> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

fn latest(a: Option<Date>, b: Option<Date>) -> Option<Date> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

/// Where `<OFX>` begins, whatever its case.
fn find_ofx(bytes: &[u8]) -> Option<usize> {
    bytes.windows(5).position(|window| {
        window[0] == b'<' && window[1..4].eq_ignore_ascii_case(b"OFX") && window[4] == b'>'
    })
}

/// The encoding an OFX header declares, as a label.
///
/// OFX 1 writes a header of `KEY:VALUE` lines, such as `ENCODING:USASCII` and
/// `CHARSET:1252`; OFX 2 is XML, and says in its declaration.
fn header_encoding(header: &[u8]) -> Option<String> {
    let header = String::from_utf8_lossy(header);
    if let Some(at) = header.find("encoding=") {
        let rest = &header[at + "encoding=".len()..];
        let quote = rest.chars().next()?;
        let value: String = rest[quote.len_utf8()..]
            .chars()
            .take_while(|c| *c != quote)
            .collect();
        return Some(value);
    }
    let mut encoding = None;
    let mut charset = None;
    for line in header.lines() {
        if let Some((key, value)) = line.split_once(':') {
            match key.trim().to_ascii_uppercase().as_str() {
                "ENCODING" => encoding = Some(value.trim().to_ascii_uppercase()),
                "CHARSET" => charset = Some(value.trim().to_ascii_uppercase()),
                _ => {}
            }
        }
    }
    if encoding.as_deref() == Some("UTF-8") {
        return Some("utf-8".to_owned());
    }
    match charset.as_deref() {
        Some("1252") => Some("windows-1252".to_owned()),
        Some("ISO-8859-1") | Some("8859-1") => Some("iso-8859-1".to_owned()),
        Some("NONE") | None => None,
        Some(other) => Some(other.to_ascii_lowercase()),
    }
}

/// The file's tags and the text between them. Comments, declarations and processing
/// instructions are passed over.
fn tokens(body: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = body;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |end| &after[end + 3..]);
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            rest = rest.find('>').map_or("", |end| &rest[end + 1..]);
        } else if let Some(after) = rest.strip_prefix('<') {
            let end = after.find('>').unwrap_or(after.len());
            let tag = &after[..end];
            rest = after.get(end + 1..).unwrap_or("");
            if let Some(name) = tag.strip_prefix('/') {
                tokens.push(Token::End(name.trim().to_ascii_uppercase()));
            } else {
                let closed = tag.ends_with('/');
                let tag = tag.trim_end_matches('/');
                let name = tag
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_uppercase();
                if !name.is_empty() {
                    tokens.push(Token::Start(name.clone()));
                    if closed {
                        tokens.push(Token::End(name));
                    }
                }
            }
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let value = unescape(rest[..end].trim());
            if !value.is_empty() {
                tokens.push(Token::Text(value));
            }
            rest = &rest[end..];
        }
    }
    tokens
}

/// The tokens as a tree, under a root of no name.
fn tree(tokens: Vec<Token>) -> Node {
    let mut open: Vec<Node> = vec![Node::default()];
    // A start tag not yet known to hold a value or other elements.
    let mut pending: Option<String> = None;
    // The value element just finished, whose own end tag may follow and is then passed over.
    let mut last_value: Option<String> = None;

    fn add(open: &mut [Node], node: Node) {
        if let Some(parent) = open.last_mut() {
            parent.children.push(node);
        }
    }

    for token in tokens {
        match token {
            Token::Start(name) => {
                if let Some(group) = pending.take() {
                    open.push(Node {
                        name: group,
                        ..Node::default()
                    });
                }
                last_value = None;
                pending = Some(name);
            }
            Token::Text(value) => {
                if let Some(name) = pending.take() {
                    add(
                        &mut open,
                        Node {
                            name: name.clone(),
                            value: Some(value),
                            children: Vec::new(),
                        },
                    );
                    last_value = Some(name);
                }
            }
            Token::End(name) => {
                if let Some(empty) = pending.take() {
                    add(
                        &mut open,
                        Node {
                            name: empty.clone(),
                            value: Some(String::new()),
                            children: Vec::new(),
                        },
                    );
                    if empty == name {
                        last_value = None;
                        continue;
                    }
                }
                if last_value.take().as_deref() == Some(name.as_str()) {
                    continue;
                }
                // Close everything up to the element this tag ends. A tag that ends
                // nothing open is passed over.
                if open.iter().skip(1).any(|node| node.name == name) {
                    while open.len() > 1 {
                        let Some(node) = open.pop() else { break };
                        let done = node.name == name;
                        add(&mut open, node);
                        if done {
                            break;
                        }
                    }
                }
            }
        }
    }
    if let Some(empty) = pending.take() {
        add(
            &mut open,
            Node {
                name: empty,
                value: Some(String::new()),
                children: Vec::new(),
            },
        );
    }
    while open.len() > 1 {
        if let Some(node) = open.pop() {
            add(&mut open, node);
        }
    }
    open.pop().unwrap_or_default()
}

/// Text with SGML and XML entities replaced by what they stand for.
fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after.find(';').filter(|end| *end <= 10);
        let replaced = end.and_then(|end| {
            let name = &after[..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)
                }
            };
            c.map(|c| (c, end))
        });
        match replaced {
            Some((c, end)) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_of(text: &str) -> Node {
        tree(tokens(text))
    }

    #[test]
    fn values_close_themselves_and_groups_close_with_their_tags() {
        let root = tree_of("<OFX><A><B>1<C>two</A><D>3</OFX>");
        let ofx = root.child("OFX").unwrap();
        assert_eq!(ofx.value_at(&["A", "B"]), Some("1"));
        assert_eq!(ofx.value_at(&["A", "C"]), Some("two"));
        assert_eq!(ofx.value_at(&["D"]), Some("3"));
    }

    #[test]
    fn closed_values_and_empty_elements_read_the_same() {
        let root = tree_of("<OFX><A><B>1</B><C></C><E/></A></OFX>");
        let a = root.child("OFX").unwrap().child("A").unwrap();
        assert_eq!(a.value_at(&["B"]), Some("1"));
        assert!(a.child("C").is_some() && a.value_at(&["C"]).is_none());
        assert!(a.child("E").is_some());
    }

    #[test]
    fn a_stray_end_tag_closes_nothing() {
        let root = tree_of("<OFX><A><B>1</Z><C>2</A></OFX>");
        let a = root.child("OFX").unwrap().child("A").unwrap();
        assert_eq!(a.value_at(&["C"]), Some("2"));
    }

    #[test]
    fn entities_are_replaced() {
        assert_eq!(unescape("A&amp;B &lt;3 &#233;t&#xE9;"), "A&B <3 été");
        assert_eq!(unescape("AT&T & co"), "AT&T & co");
    }

    #[test]
    fn the_header_says_which_encoding() {
        assert_eq!(
            header_encoding(b"OFXHEADER:100\nENCODING:USASCII\nCHARSET:1252\n").as_deref(),
            Some("windows-1252")
        );
        assert_eq!(
            header_encoding(b"OFXHEADER:100\nENCODING:UTF-8\nCHARSET:NONE\n").as_deref(),
            Some("utf-8")
        );
        assert_eq!(
            header_encoding(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>").as_deref(),
            Some("UTF-8")
        );
    }
}
