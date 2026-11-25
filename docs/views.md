# Reading a book from other programs

A book is a folder, and its ledger is the SQLite database `book.db` inside it. Any program
that reads SQLite can read the book through the five views described here: a spreadsheet's
data import, a notebook, a query tool, a script. The views hold nothing of their own: each is
worked out from the book's tables whenever it is read, so it is always up to date.

**The views are the book's public face for reading.** The tables behind them can change from
one version of Books to the next; the views do not. A later version may add columns to a
view, at the end, but never renames or removes one, and never changes what one means. Each
change is a new edition of this document.

**Only read.** Open the database read-only, for example `file:book.db?mode=ro` with SQLite's
URI names, or copy the file first. Books records every change it makes, and a write from
another program would bypass that record: Books refuses writes it did not make itself, and
`books verify` would report the damage.

Edition 2, with schema version 13. Edition 1, with schema version 12, had the first four views;
this one adds `report_prices`.

## Conventions

- **Ids** are UUIDs, as lowercase text with hyphens.
- **Dates** are text, `YYYY-MM-DD`. A month is `YYYY-MM`.
- **Amounts** are whole numbers of the commodity's smallest unit, so that they add up
  exactly: 54.20 dollars is `5420`. `places` says how many decimal places the commodity
  has, and `decimal_amount` gives the same amount as a decimal number for a spreadsheet.
- **Debits are positive** in `quantity` and `value`, as the ledger keeps them: money into an
  asset or an expense, out of income, debts and equity. `amount` turns the sign of an account
  read as credits (income, liabilities and equity), so that every figure reads the way a
  person reads it: income earned is positive, and so is money owed.
- **Years, quarters and months** are calendar ones. A book whose financial year starts on
  another day can group by `date` instead.
- **Yes and no** are `1` and `0`.

## `report_accounts`

Every account, with its full path and its place in the tree.

| Column         | Type    | What it holds                                                                                                     |
| -------------- | ------- | ----------------------------------------------------------------------------------------------------------------- |
| `id`           | text    | The account's id.                                                                                                 |
| `parent_id`    | text    | The account it is inside, or nothing at the top.                                                                  |
| `name`         | text    | Its own name, such as `Groceries`.                                                                                |
| `path`         | text    | Its full path, the names from the top joined by colons: `Expenses:Groceries`.                                     |
| `level`        | integer | `1` for an account at the top, `2` for one inside it, and so on.                                                  |
| `top`          | text    | The name of the account at the top it is under, or its own name at the top.                                       |
| `kind`         | text    | `asset`, `liability`, `equity`, `income` or `expense`.                                                            |
| `sign`         | integer | `1` for an account read as debits (assets, expenses), `-1` for one read as credits (liabilities, equity, income). |
| `commodity_id` | text    | The id of the currency or other commodity it holds.                                                               |
| `commodity`    | text    | That commodity's code, such as `USD`.                                                                             |
| `places`       | integer | How many decimal places the commodity has.                                                                        |
| `code`         | text    | The account's code, or nothing.                                                                                   |
| `description`  | text    | What the account is for, in its owner's words.                                                                    |
| `placeholder`  | integer | `1` for an account that only holds others and takes no transactions.                                              |
| `hidden`       | integer | `1` for an account kept out of sight.                                                                             |

## `report_transactions`

Every transaction, with its date taken apart for grouping.

| Column        | Type    | What it holds                                                                                                                     |
| ------------- | ------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `id`          | text    | The transaction's id.                                                                                                             |
| `date`        | text    | The day it happened, `YYYY-MM-DD`.                                                                                                |
| `year`        | integer | The calendar year of `date`.                                                                                                      |
| `quarter`     | integer | The calendar quarter of `date`, `1` to `4`.                                                                                       |
| `month`       | text    | The month of `date`, `YYYY-MM`.                                                                                                   |
| `description` | text    | What it was, such as the shop's name.                                                                                             |
| `number`      | text    | A cheque or invoice number, or nothing.                                                                                           |
| `notes`       | text    | Notes on it.                                                                                                                      |
| `currency`    | text    | The code of the currency its splits' values are counted in.                                                                       |
| `closing`     | integer | `1` for a closing entry: a year-end transaction that moves income and expenses into equity. An income statement leaves these out. |
| `documents`   | integer | How many documents, such as receipts, are linked to it.                                                                           |

## `report_splits`

Every split: one account's part of a transaction. A transaction has two or more, and their
values add up to nought.

| Column             | Type    | What it holds                                                                                                                                       |
| ------------------ | ------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `id`               | text    | The split's id.                                                                                                                                     |
| `transaction_id`   | text    | The transaction it is part of: `report_transactions.id`.                                                                                            |
| `date`             | text    | The transaction's date.                                                                                                                             |
| `year`             | integer | The calendar year of `date`.                                                                                                                        |
| `quarter`          | integer | The calendar quarter of `date`, `1` to `4`.                                                                                                         |
| `month`            | text    | The month of `date`, `YYYY-MM`.                                                                                                                     |
| `description`      | text    | The transaction's description.                                                                                                                      |
| `number`           | text    | The transaction's number, or nothing.                                                                                                               |
| `memo`             | text    | The split's own note.                                                                                                                               |
| `account_id`       | text    | The account: `report_accounts.id`.                                                                                                                  |
| `account`          | text    | The account's full path.                                                                                                                            |
| `kind`             | text    | The account's kind.                                                                                                                                 |
| `top`              | text    | The name of the account at the top it is under.                                                                                                     |
| `commodity`        | text    | The code of the commodity the account holds.                                                                                                        |
| `places`           | integer | How many decimal places that commodity has.                                                                                                         |
| `quantity`         | integer | The amount, in the account's commodity, as the ledger keeps it: whole smallest units, debits positive.                                              |
| `amount`           | integer | The same, read as the account reads: `quantity` times the account's `sign`.                                                                         |
| `decimal_amount`   | real    | `amount` as a decimal number, such as `54.2`, for a spreadsheet.                                                                                    |
| `value`            | integer | The amount in the transaction's currency, whole smallest units, debits positive. The same as `quantity` unless the account holds another commodity. |
| `currency`         | text    | The code of the transaction's currency.                                                                                                             |
| `state`            | text    | `unreconciled`, `cleared` or `reconciled`.                                                                                                          |
| `closing`          | integer | `1` if the transaction is a closing entry.                                                                                                          |
| `documents`        | integer | How many documents are linked to the transaction.                                                                                                   |
| `other_account_id` | text    | For a transaction between two accounts, the other one; otherwise nothing.                                                                           |
| `other_account`    | text    | That other account's full path.                                                                                                                     |

## `report_months`

What each account's splits add up to in each month: the totals Books keeps for its reports.
A month whose splits in an account come to nought, or that has none, is left out.

| Column           | Type    | What it holds                                                                                     |
| ---------------- | ------- | ------------------------------------------------------------------------------------------------- |
| `account_id`     | text    | The account: `report_accounts.id`.                                                                |
| `account`        | text    | The account's full path.                                                                          |
| `kind`           | text    | The account's kind.                                                                               |
| `top`            | text    | The name of the account at the top it is under.                                                   |
| `commodity`      | text    | The code of the commodity the account holds.                                                      |
| `places`         | integer | How many decimal places that commodity has.                                                       |
| `month`          | text    | The month, `YYYY-MM`.                                                                             |
| `quantity`       | integer | What the account's splits in transactions dated in the month add up to, as the ledger keeps them. |
| `closing`        | integer | The part of `quantity` from closing entries.                                                      |
| `amount`         | integer | `quantity`, read as the account reads.                                                            |
| `decimal_amount` | real    | `amount` as a decimal number.                                                                     |

## `report_prices`

Every price and exchange rate the book holds: what one whole unit of a security or currency was
worth in a currency on a day, and where the figure came from. A commodity has at most one price a
day from each source.

| Column           | Type    | What it holds                                                                                                                |
| ---------------- | ------- | ---------------------------------------------------------------------------------------------------------------------------- |
| `id`             | text    | The price's id.                                                                                                              |
| `date`           | text    | The day it is for, `YYYY-MM-DD`.                                                                                             |
| `commodity_id`   | text    | The id of what is priced: a security, or a currency for an exchange rate.                                                    |
| `commodity`      | text    | Its code, such as `NWT` or `EUR`.                                                                                            |
| `commodity_kind` | text    | `security`, `currency` or `other`.                                                                                           |
| `exchange`       | text    | Where a security is listed, such as `NYSE`; empty for a currency.                                                            |
| `currency_id`    | text    | The id of the currency it is priced in.                                                                                      |
| `currency`       | text    | That currency's code.                                                                                                        |
| `numerator`      | integer | The price is `numerator` over `denominator`, exactly, in whole units: 187.45 dollars a share is `3749` over `20`.            |
| `denominator`    | integer | Always above nought.                                                                                                         |
| `price`          | real    | The same as a decimal number, such as `187.45`, for a spreadsheet.                                                           |
| `source`         | text    | Where it came from: `typed`, `file`, `ecb` (the European Central Bank), `eodhd`, or `gnucash` (brought across from GnuCash). |

## Examples

Spending by top-level category in 2025, largest first:

```sql
SELECT a.path, SUM(s.decimal_amount) AS spent
  FROM report_splits s
  JOIN report_accounts a ON a.id = s.account_id
 WHERE s.kind = 'expense' AND s.year = 2025 AND s.closing = 0
 GROUP BY a.top, a.path
 ORDER BY spent DESC;
```

Each account's balance at the end of 2025, from the monthly totals:

```sql
SELECT account, SUM(amount) / 100.0 AS balance
  FROM report_months
 WHERE month <= '2025-12' AND places = 2
 GROUP BY account_id
 ORDER BY account;
```

The latest price of each security in dollars, with the day it is for:

```sql
SELECT commodity, exchange, date, price
  FROM report_prices p
 WHERE currency = 'USD' AND commodity_kind = 'security'
   AND date = (SELECT MAX(date) FROM report_prices q
                WHERE q.commodity_id = p.commodity_id AND q.currency_id = p.currency_id)
 ORDER BY commodity;
```

Where money in the checking account came from and went to, in 2025:

```sql
SELECT COALESCE(other_account, '(split between several)') AS other,
       SUM(decimal_amount) AS moved
  FROM report_splits
 WHERE account = 'Assets:Checking' AND year = 2025
 GROUP BY other
 ORDER BY moved;
```
