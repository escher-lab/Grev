//! Checking a book for damage.

use std::collections::HashMap;
use std::fmt;

use books_domain::{Price, PriceSource, Rate};

use crate::changes::{self, StoredChangeSet};
use crate::error::StoreError;
use crate::originals::Found;
use crate::store::Store;

/// Something wrong with a book. A healthy book has none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// SQLite's own integrity check found damage in the file.
    Damaged {
        detail: String,
    },
    /// A row refers to another row that does not exist.
    BrokenReference {
        table: String,
        refers_to: String,
    },
    Unbalanced {
        txn: String,
        imbalance: i64,
    },
    NoSplits {
        txn: String,
    },
    /// A change set's contents no longer match its seal: the history has been altered.
    HistoryAltered {
        seq: i64,
    },
    /// A change set does not follow on from the one before it: history is missing or
    /// has been reordered.
    HistoryUnlinked {
        seq: i64,
    },
    /// A change set was never sealed.
    HistoryUnsealed {
        seq: i64,
    },
    /// A change set was left open, which a finished write never does.
    OpenChangeSet,
    /// An account's kept balance is not the sum of its splits.
    BalanceOutOfStep {
        account: String,
        kept: i64,
        actual: i64,
    },
    /// An account's kept total for a month, or the closing entries' part of it, is not what
    /// its splits in that month add up to.
    MonthOutOfStep {
        account: String,
        month: String,
        kept: i64,
        actual: i64,
    },
    /// A transaction's kept part in a receivable or payable account is not what its splits, its
    /// own details and the account money moved through make it, or is kept with no splits
    /// behind it.
    OpenItemOutOfStep {
        txn: String,
        account: String,
    },
    /// A reconciliation still counts a split that is not reconciled, or not in its account.
    ReconciledSplitAstray {
        split: String,
    },
    /// A document's original is not in the documents folder.
    OriginalMissing {
        document: String,
    },
    /// A document's original is there, but not of the size its record gives.
    OriginalWrongSize {
        document: String,
        expected: u64,
        found: u64,
    },
    /// A document's original no longer has the content its hash names: it has been altered.
    OriginalAltered {
        document: String,
    },
    /// A statement or a reconciliation keeps a document that is not in the book.
    DocumentAstray {
        table: String,
        row: String,
    },
    /// A price is not kept in its lowest terms.
    PriceNotReduced {
        price: String,
    },
    /// A price comes from a source this version does not know.
    PriceSourceUnknown {
        price: String,
        source: String,
    },
    /// A price is not in a currency.
    PriceNotInCurrency {
        price: String,
    },
    /// A rate (a tax rate's value, a discount) is not kept in its lowest terms.
    RateNotReduced {
        table: String,
        row: String,
    },
    /// An issued document whose kept figures do not add up, or whose transaction does not
    /// agree with them.
    DocumentFiguresDiffer {
        number: String,
    },
    /// A number missing between the first and the last a series gave in a year.
    NumberMissing {
        number: String,
        series: String,
        year: i32,
        seq: i64,
    },
    /// An allocation that does not pair a debit and a credit of one contact in one account, or
    /// is not dated from the later of the two.
    AllocationMismatch {
        allocation: String,
    },
    /// An item with more allocated to it in an account than it holds there.
    AllocationExceeds {
        txn: String,
        account: String,
    },
}

impl Problem {
    /// A stable code for the interface to translate.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::Damaged { .. } => "verify.damaged",
            Problem::BrokenReference { .. } => "verify.broken_reference",
            Problem::Unbalanced { .. } => "verify.unbalanced",
            Problem::NoSplits { .. } => "verify.no_splits",
            Problem::HistoryAltered { .. } => "verify.history_altered",
            Problem::HistoryUnlinked { .. } => "verify.history_unlinked",
            Problem::HistoryUnsealed { .. } => "verify.history_unsealed",
            Problem::OpenChangeSet => "verify.open_change_set",
            Problem::BalanceOutOfStep { .. } => "verify.balance_out_of_step",
            Problem::MonthOutOfStep { .. } => "verify.month_out_of_step",
            Problem::OpenItemOutOfStep { .. } => "verify.open_item_out_of_step",
            Problem::ReconciledSplitAstray { .. } => "verify.reconciled_split_astray",
            Problem::OriginalMissing { .. } => "verify.original_missing",
            Problem::OriginalWrongSize { .. } => "verify.original_wrong_size",
            Problem::OriginalAltered { .. } => "verify.original_altered",
            Problem::DocumentAstray { .. } => "verify.document_astray",
            Problem::PriceNotReduced { .. } => "verify.price_not_reduced",
            Problem::PriceSourceUnknown { .. } => "verify.price_source_unknown",
            Problem::PriceNotInCurrency { .. } => "verify.price_not_in_currency",
            Problem::RateNotReduced { .. } => "verify.rate_not_reduced",
            Problem::DocumentFiguresDiffer { .. } => "verify.document_figures",
            Problem::NumberMissing { .. } => "verify.number_missing",
            Problem::AllocationMismatch { .. } => "verify.allocation_mismatch",
            Problem::AllocationExceeds { .. } => "verify.allocation_exceeds",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Damaged { detail } => write!(f, "the database file is damaged: {detail}"),
            Problem::BrokenReference { table, refers_to } => {
                write!(
                    f,
                    "a row in `{table}` refers to a missing row in `{refers_to}`"
                )
            }
            Problem::Unbalanced { txn, imbalance } => {
                write!(f, "transaction {txn} is out of balance by {imbalance}")
            }
            Problem::NoSplits { txn } => write!(f, "transaction {txn} has no splits"),
            Problem::HistoryAltered { seq } => {
                write!(f, "change set {seq} has been altered since it was recorded")
            }
            Problem::HistoryUnlinked { seq } => {
                write!(
                    f,
                    "change set {seq} does not follow on from the one before it"
                )
            }
            Problem::HistoryUnsealed { seq } => write!(f, "change set {seq} was never sealed"),
            Problem::OpenChangeSet => write!(f, "a change set was left open"),
            Problem::BalanceOutOfStep {
                account,
                kept,
                actual,
            } => write!(
                f,
                "account {account} is kept at a balance of {kept}, but its splits sum to {actual}"
            ),
            Problem::MonthOutOfStep {
                account,
                month,
                kept,
                actual,
            } => write!(
                f,
                "account {account} is kept at {kept} for {month}, but its splits that month sum to {actual}"
            ),
            Problem::OpenItemOutOfStep { txn, account } => write!(
                f,
                "the open item kept for transaction {txn} in account {account} is not what its \
                 splits make it"
            ),
            Problem::ReconciledSplitAstray { split } => write!(
                f,
                "split {split} is counted by a reconciliation but is not reconciled in its account"
            ),
            Problem::OriginalMissing { document } => {
                write!(f, "the original of document {document} is missing")
            }
            Problem::OriginalWrongSize {
                document,
                expected,
                found,
            } => write!(
                f,
                "the original of document {document} is {found} bytes, but its record says {expected}"
            ),
            Problem::OriginalAltered { document } => write!(
                f,
                "the original of document {document} has been altered since it was added"
            ),
            Problem::DocumentAstray { table, row } => write!(
                f,
                "a row in `{table}` ({row}) keeps a document that is not in the book"
            ),
            Problem::PriceNotReduced { price } => {
                write!(f, "price {price} is not kept in its lowest terms")
            }
            Problem::PriceSourceUnknown { price, source } => {
                write!(
                    f,
                    "price {price} comes from `{source}`, which is not a known source"
                )
            }
            Problem::PriceNotInCurrency { price } => {
                write!(f, "price {price} is not in a currency")
            }
            Problem::RateNotReduced { table, row } => {
                write!(
                    f,
                    "a rate in `{table}` ({row}) is not kept in its lowest terms"
                )
            }
            Problem::DocumentFiguresDiffer { number } => {
                write!(
                    f,
                    "{number}'s figures do not add up, or its transaction does not agree with them"
                )
            }
            Problem::NumberMissing {
                number,
                series,
                year,
                seq,
            } => {
                write!(
                    f,
                    "series {series} gave {number} in {year} but not number {seq} before it"
                )
            }
            Problem::AllocationMismatch { allocation } => write!(
                f,
                "allocation {allocation} does not pair a debit and a credit of one contact in \
                 one account, dated from the later of the two"
            ),
            Problem::AllocationExceeds { txn, account } => write!(
                f,
                "more is allocated to transaction {txn} than it holds in account {account}"
            ),
        }
    }
}

impl Store {
    /// Checks the whole book: the file, its references, every transaction's balance, and
    /// the seal on every change set. Returns everything it finds.
    pub fn verify(&self) -> Result<Vec<Problem>, StoreError> {
        let conn = self.conn();
        let mut problems = Vec::new();

        let mut statement = conn.prepare("PRAGMA integrity_check")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let detail: String = row.get(0)?;
            if detail != "ok" {
                problems.push(Problem::Damaged { detail });
            }
        }

        let mut statement = conn.prepare("PRAGMA foreign_key_check")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            problems.push(Problem::BrokenReference {
                table: row.get(0)?,
                refers_to: row.get(2)?,
            });
        }

        let mut statement = conn.prepare(
            "SELECT x.id, COUNT(s.id), COALESCE(SUM(s.value), 0)
               FROM txn x
               LEFT JOIN split s ON s.txn_id = x.id
              GROUP BY x.id
             HAVING COUNT(s.id) = 0 OR COALESCE(SUM(s.value), 0) <> 0
              ORDER BY x.id",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let txn: String = row.get(0)?;
            let splits: i64 = row.get(1)?;
            if splits == 0 {
                problems.push(Problem::NoSplits { txn });
            } else {
                problems.push(Problem::Unbalanced {
                    txn,
                    imbalance: row.get(2)?,
                });
            }
        }

        // Every kept balance against the splits it stands for, both ways round: an account
        // with splits but no kept balance is as wrong as a kept balance with no account.
        let mut statement = conn.prepare(
            "WITH actual AS (SELECT account_id, SUM(quantity) AS quantity
                               FROM split GROUP BY account_id)
             SELECT a.id, COALESCE(b.quantity, 0), COALESCE(t.quantity, 0)
               FROM account a
               LEFT JOIN account_balance b ON b.account_id = a.id
               LEFT JOIN actual t ON t.account_id = a.id
              WHERE COALESCE(b.quantity, 0) <> COALESCE(t.quantity, 0)
             UNION ALL
             SELECT b.account_id, b.quantity, 0
               FROM account_balance b
              WHERE NOT EXISTS (SELECT 1 FROM account a WHERE a.id = b.account_id)
              ORDER BY 1",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            problems.push(Problem::BalanceOutOfStep {
                account: row.get(0)?,
                kept: row.get(1)?,
                actual: row.get(2)?,
            });
        }

        // Every kept monthly total, and its closing entries' part, against the splits, both
        // ways round. A month kept at nought with no splits left in it is in step. The
        // closing part is reported under the month with `:closing` after it.
        let mut statement = conn.prepare(
            "WITH actual AS (
                 SELECT s.account_id, substr(t.post_date, 1, 7) AS month,
                        SUM(s.quantity) AS quantity,
                        SUM(CASE WHEN t.closing = 1 THEN s.quantity ELSE 0 END) AS closing
                   FROM split s JOIN txn t ON t.id = s.txn_id
                  GROUP BY 1, 2),
                  both_ways AS (
                 SELECT account_id, month FROM actual
                  UNION
                 SELECT account_id, month FROM account_month)
             SELECT w.account_id, w.month,
                    COALESCE(k.quantity, 0), COALESCE(a.quantity, 0),
                    COALESCE(k.closing, 0), COALESCE(a.closing, 0)
               FROM both_ways w
               LEFT JOIN account_month k ON k.account_id = w.account_id AND k.month = w.month
               LEFT JOIN actual a ON a.account_id = w.account_id AND a.month = w.month
              WHERE COALESCE(k.quantity, 0) <> COALESCE(a.quantity, 0)
                 OR COALESCE(k.closing, 0) <> COALESCE(a.closing, 0)
              ORDER BY 1, 2",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let account: String = row.get(0)?;
            let month: String = row.get(1)?;
            let (kept, actual): (i64, i64) = (row.get(2)?, row.get(3)?);
            let (kept_closing, actual_closing): (i64, i64) = (row.get(4)?, row.get(5)?);
            if kept != actual {
                problems.push(Problem::MonthOutOfStep {
                    account: account.clone(),
                    month: month.clone(),
                    kept,
                    actual,
                });
            }
            if kept_closing != actual_closing {
                problems.push(Problem::MonthOutOfStep {
                    account,
                    month: format!("{month}:closing"),
                    kept: kept_closing,
                    actual: actual_closing,
                });
            }
        }

        // Every kept open item against the splits, both ways round: a part the splits make but
        // the table lacks is as wrong as one kept for splits that are gone. A part carries its
        // transaction's details and the account money moved through, so they are held to it too.
        let mut statement = conn.prepare(
            "WITH actual AS (
                 SELECT s.txn_id, s.account_id, t.post_date, t.entered_at, t.party_id, t.number,
                        t.description, SUM(s.quantity) AS quantity, COUNT(*) AS splits,
                        (SELECT m.account_id
                           FROM split m
                          CROSS JOIN account ma ON ma.id = m.account_id
                          WHERE m.txn_id = s.txn_id
                            AND ma.kind IN ('asset', 'liability')
                            AND ma.role NOT IN ('receivable', 'payable')
                          ORDER BY m.position
                          LIMIT 1) AS money_id
                   FROM account a
                  CROSS JOIN split s ON s.account_id = a.id
                   JOIN txn t ON t.id = s.txn_id
                  WHERE a.role IN ('receivable', 'payable')
                  GROUP BY s.txn_id, s.account_id),
                  kept AS (
                 SELECT txn_id, account_id, post_date, entered_at, party_id, number, description,
                        quantity, splits, money_id
                   FROM open_item)
             SELECT txn_id, account_id FROM (SELECT * FROM actual EXCEPT SELECT * FROM kept)
             UNION
             SELECT txn_id, account_id FROM (SELECT * FROM kept EXCEPT SELECT * FROM actual)
              ORDER BY 1, 2",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            problems.push(Problem::OpenItemOutOfStep {
                txn: row.get(0)?,
                account: row.get(1)?,
            });
        }

        // Every split a reconciliation counts is reconciled, in the reconciliation's account.
        let mut statement = conn.prepare(
            "SELECT l.id
               FROM reconciled_split l
               JOIN reconciliation r ON r.id = l.reconciliation_id
               LEFT JOIN split s ON s.id = l.id
              WHERE s.id IS NULL OR s.reconcile <> 'y' OR s.account_id <> r.account_id
              ORDER BY l.id",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            problems.push(Problem::ReconciledSplitAstray { split: row.get(0)? });
        }

        // A statement's file and a reconciliation's statement are kept in columns that cannot
        // be foreign keys.
        let mut statement = conn.prepare(
            "SELECT 'statement', s.id FROM statement s
              WHERE s.document_id IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM document d WHERE d.id = s.document_id)
             UNION ALL
             SELECT 'reconciliation', r.id FROM reconciliation r
              WHERE r.document_id IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM document d WHERE d.id = r.document_id)
              ORDER BY 1, 2",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            problems.push(Problem::DocumentAstray {
                table: row.get(0)?,
                row: row.get(1)?,
            });
        }

        // Every price is in its lowest terms, from a known source, and in a currency.
        let mut statement = conn.prepare(
            "SELECT p.id, p.num, p.den, p.source, c.kind
               FROM price p LEFT JOIN commodity c ON c.id = p.currency_id
              ORDER BY p.id",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let price: String = row.get(0)?;
            let (num, den): (i64, i64) = (row.get(1)?, row.get(2)?);
            let source: String = row.get(3)?;
            let kind: Option<String> = row.get(4)?;
            if Price::new(num, den).map(|reduced| reduced.numerator()) != Ok(num) {
                problems.push(Problem::PriceNotReduced {
                    price: price.clone(),
                });
            }
            if PriceSource::from_stored(&source).is_none() {
                problems.push(Problem::PriceSourceUnknown {
                    price: price.clone(),
                    source,
                });
            }
            if kind.is_some_and(|kind| kind != "currency") {
                problems.push(Problem::PriceNotInCurrency { price });
            }
        }

        // Every tax rate's value, and every discount, is a fraction in its lowest terms.
        let mut statement = conn.prepare(
            "SELECT 'tax_rate_value', id, num, den FROM tax_rate_value
             UNION ALL
             SELECT 'terms', id, discount_num, discount_den FROM terms
             UNION ALL
             SELECT 'party', id, discount_num, discount_den FROM party
              ORDER BY 1, 2",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let (num, den): (i64, i64) = (row.get(2)?, row.get(3)?);
            let reduced = Rate::new(num, den)
                .is_ok_and(|rate| rate.numerator() == num && rate.denominator() == den);
            if !reduced {
                problems.push(Problem::RateNotReduced {
                    table: row.get(0)?,
                    row: row.get(1)?,
                });
            }
        }

        // Every issued document's kept figures add up, and the transaction it posted holds its
        // total in the account it posted to: a debit for an invoice and a supplier's credit, a
        // credit for the rest. A voucher's company card takes part of its total elsewhere, and a
        // quote posts nothing, so only their figures are checked. Here and below, a document's
        // or an allocation's splits are found by their transaction: left to itself, SQLite walks
        // every split in the account for each one, and `+` keeps it off that index.
        let mut statement = conn.prepare(
            "SELECT i.number, i.kind, i.net + i.tax + i.rounding = i.total, i.total,
                    i.txn_id IS NOT NULL AND EXISTS (SELECT 1 FROM txn x WHERE x.id = i.txn_id),
                    (SELECT COALESCE(SUM(s.quantity), 0) FROM split s
                      WHERE s.txn_id = i.txn_id AND +s.account_id = i.account_id)
               FROM invoice i
              WHERE i.state <> 'draft'
              ORDER BY i.number, i.id",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let number: String = row.get(0)?;
            let kind: String = row.get(1)?;
            let adds_up: bool = row.get(2)?;
            let total: i64 = row.get(3)?;
            let posted: bool = row.get(4)?;
            let held: i64 = row.get(5)?;
            let sign = if kind == "invoice" || kind == "supplier_credit" {
                1
            } else {
                -1
            };
            let unposted = kind == "quote";
            if !adds_up
                || (!unposted && !posted)
                || (!unposted && kind != "voucher" && held != sign * total)
            {
                problems.push(Problem::DocumentFiguresDiffer { number });
            }
        }

        // No number is missing between the first and the last each series gave in a year.
        for (series, year, seqs) in self.read().numbers_given()? {
            for pair in seqs.windows(2) {
                for missing in pair[0] + 1..pair[1] {
                    let number: String = conn.query_row(
                        "SELECT number FROM invoice WHERE series_id = ?1 AND year = ?2 AND seq = ?3",
                        rusqlite::params![series.to_string(), year, pair[1]],
                        |row| row.get(0),
                    )?;
                    problems.push(Problem::NumberMissing {
                        number,
                        series: series.to_string(),
                        year,
                        seq: missing,
                    });
                }
            }
        }

        // Every allocation, as the store checks those a change set writes: a debit and a credit
        // of its contact in its account, counted from the later of their dates, and no item
        // with more allocated to it than it holds.
        let mut statement = conn.prepare(
            "SELECT a.id,
                    (SELECT party_id FROM txn WHERE id = a.debit_txn_id) IS a.party_id
                    AND (SELECT party_id FROM txn WHERE id = a.credit_txn_id) IS a.party_id
                    AND (SELECT COALESCE(SUM(quantity), 0) FROM split
                          WHERE txn_id = a.debit_txn_id AND +account_id = a.account_id) > 0
                    AND (SELECT COALESCE(SUM(quantity), 0) FROM split
                          WHERE txn_id = a.credit_txn_id AND +account_id = a.account_id) < 0
                    AND a.date = MAX((SELECT post_date FROM txn WHERE id = a.debit_txn_id),
                                     (SELECT post_date FROM txn WHERE id = a.credit_txn_id))
               FROM allocation a
              ORDER BY a.id",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            if !row.get::<_, bool>(1)? {
                problems.push(Problem::AllocationMismatch {
                    allocation: row.get(0)?,
                });
            }
        }
        let mut statement = conn.prepare(
            "SELECT x.txn, x.account
               FROM (SELECT debit_txn_id AS txn, account_id AS account, amount FROM allocation
                     UNION ALL
                     SELECT credit_txn_id, account_id, amount FROM allocation) x
              GROUP BY x.txn, x.account
             HAVING SUM(x.amount) > (SELECT ABS(COALESCE(SUM(s.quantity), 0)) FROM split s
                                      WHERE s.txn_id = x.txn AND +s.account_id = x.account)
              ORDER BY x.txn, x.account",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            problems.push(Problem::AllocationExceeds {
                txn: row.get(0)?,
                account: row.get(1)?,
            });
        }

        self.verify_originals(false, &mut problems)?;

        let open: Option<i64> = conn.query_row(
            "SELECT change_set_seq FROM change_context WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        if open.is_some() {
            problems.push(Problem::OpenChangeSet);
        }

        self.verify_history(&mut problems)?;
        Ok(problems)
    }

    /// Checks every document's original against its hash, reading each one whole. Slower than
    /// [`Store::verify`], which only checks that each is there at its size.
    pub fn verify_originals_fully(&self) -> Result<Vec<Problem>, StoreError> {
        let mut problems = Vec::new();
        self.verify_originals(true, &mut problems)?;
        Ok(problems)
    }

    /// Checks that every document's original is in place at its size, and if `fully`, that its
    /// content still has its hash.
    fn verify_originals(&self, fully: bool, problems: &mut Vec<Problem>) -> Result<(), StoreError> {
        let mut statement = self
            .conn()
            .prepare("SELECT id, hash, media_type, size FROM document ORDER BY id")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let document: String = row.get(0)?;
            let hash: String = row.get(1)?;
            let media_type: String = row.get(2)?;
            let size = u64::try_from(row.get::<_, i64>(3)?).unwrap_or_default();
            match self.originals().check(&hash, &media_type, size)? {
                Found::Missing => problems.push(Problem::OriginalMissing { document }),
                Found::OtherSize(found) => problems.push(Problem::OriginalWrongSize {
                    document,
                    expected: size,
                    found,
                }),
                Found::Present => {
                    if fully && self.originals().rehash(&hash, &media_type)? == Some(false) {
                        problems.push(Problem::OriginalAltered { document });
                    }
                }
            }
        }
        Ok(())
    }

    /// Recomputes every change set's seal and follows each device's chain from its start.
    fn verify_history(&self, problems: &mut Vec<Problem>) -> Result<(), StoreError> {
        let conn = self.conn();
        let sql = format!(
            "SELECT {} FROM change_set ORDER BY seq",
            StoredChangeSet::COLUMNS
        );
        let mut statement = conn.prepare(&sql)?;
        let sets = statement
            .query_map([], StoredChangeSet::from_row)?
            .collect::<Result<Vec<_>, _>>()?;

        let mut latest_by_device: HashMap<String, Option<String>> = HashMap::new();
        for set in sets {
            let expected_prev = latest_by_device.get(&set.device_id).cloned().flatten();
            if set.prev_hash != expected_prev {
                problems.push(Problem::HistoryUnlinked { seq: set.seq });
            }

            match &set.hash {
                None => problems.push(Problem::HistoryUnsealed { seq: set.seq }),
                Some(hash) => {
                    if &changes::seal_recorded(conn, &set)? != hash {
                        problems.push(Problem::HistoryAltered { seq: set.seq });
                    }
                }
            }
            latest_by_device.insert(set.device_id.clone(), set.hash.clone());
        }
        Ok(())
    }
}
