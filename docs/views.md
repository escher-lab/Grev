# Reading a book from other programs

A book is a folder, and its ledger is the SQLite database `book.db` inside it. Any program
that reads SQLite can read the book through the eight views described here: a spreadsheet's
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

Edition 3, with schema version 19. Edition 1, with schema version 12, had the first four views,
and edition 2, with schema version 13, added `report_prices`. This one adds the business: its
contacts in `report_contacts`, its invoices, bills and other documents in `report_invoices`, and
what is still owed on each of them in `report_open_items`. `report_transactions` gains who each
transaction is with, in two columns at its end. Schema version 20 leaves every view as it was,
and reads `report_open_items` sooner.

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
| `contact_id`  | text    | Who it is with, such as the customer an invoice went to: `report_contacts.id`, or nothing.                                        |
| `contact`     | text    | Their name, or nothing.                                                                                                           |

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

## `report_contacts`

Every contact of the business: its customers, suppliers and employees. One contact can be more
than one of them, such as a firm that both buys and sells.

| Column            | Type    | What it holds                                                                                        |
| ----------------- | ------- | ---------------------------------------------------------------------------------------------------- |
| `id`              | text    | The contact's id.                                                                                    |
| `name`            | text    | Their name, such as `Harbor Lane Bakery`.                                                            |
| `customer`        | integer | `1` for a customer.                                                                                  |
| `supplier`        | integer | `1` for a supplier.                                                                                  |
| `employee`        | integer | `1` for an employee. Every contact is at least one of the three.                                     |
| `customer_number` | text    | Their number as a customer, such as `C-0012`, or nothing.                                            |
| `supplier_number` | text    | Their number as a supplier, or nothing.                                                              |
| `employee_number` | text    | Their number as an employee, or nothing.                                                             |
| `contact`         | text    | The person to write to there, or empty.                                                              |
| `email`           | text    | Their email address, or empty.                                                                       |
| `phone`           | text    | Their phone number, or empty.                                                                        |
| `address`         | text    | Their street address, with a line break between its lines, or empty.                                 |
| `postcode`        | text    | Their postcode or ZIP code, or empty.                                                                |
| `city`            | text    | Their town or city, or empty.                                                                        |
| `region`          | text    | Their state, province or county, or empty.                                                           |
| `country`         | text    | Their country's two-letter code, such as `US` or `DE`, or empty.                                     |
| `vat_id`          | text    | Their VAT id, or empty.                                                                              |
| `tax_number`      | text    | Their tax number, or empty.                                                                          |
| `currency`        | text    | The code of the currency their documents are in: their own where one is given, otherwise the book's. |
| `terms`           | text    | The name of the terms of payment they are given, or nothing for the business's own.                  |
| `active`          | integer | `1` while they are in use, `0` once made inactive.                                                   |

## `report_invoices`

Every document of the business, whatever its kind: the invoices, credit notes and quotes it
issues, and the bills, suppliers' credits and expense vouchers it enters, drafts and all. Its
figures are those written on it, which never change once it is issued.

| Column           | Type    | What it holds                                                                                                                                                                   |
| ---------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `id`             | text    | The document's id.                                                                                                                                                              |
| `kind`           | text    | `invoice`, `credit_note`, `quote`, `template` (a repeating invoice's), `bill`, `supplier_credit` or `voucher` (an expense voucher).                                             |
| `state`          | text    | `draft`; `issued`, which for a bill, a supplier's credit or a voucher means entered; `cancelled`, for an invoice credited in full; or for a quote, `accepted` or `declined`.    |
| `contact_id`     | text    | Who it is with: `report_contacts.id`.                                                                                                                                           |
| `contact`        | text    | Their name.                                                                                                                                                                     |
| `number`         | text    | Its number, such as `INV-2027-0012`; empty for a draft.                                                                                                                         |
| `their_number`   | text    | A bill's number as the supplier wrote it, or empty.                                                                                                                             |
| `date`           | text    | The day it was issued or entered, or for a draft is to be, `YYYY-MM-DD`.                                                                                                        |
| `tax_point`      | text    | The day its tax counts from: the day of supply where one is given, otherwise `date`.                                                                                            |
| `due_date`       | text    | When payment is due, or nothing.                                                                                                                                                |
| `year`           | integer | The calendar year of `date`.                                                                                                                                                    |
| `month`          | text    | The month of `date`, `YYYY-MM`.                                                                                                                                                 |
| `currency`       | text    | The code of its currency.                                                                                                                                                       |
| `places`         | integer | How many decimal places that currency has.                                                                                                                                      |
| `sign`           | integer | `-1` for a credit note or a supplier's credit, `1` for anything else. A document's figures are written as they are printed, so multiply by `sign` to add them up with the rest. |
| `net`            | integer | The total of its lines before tax, in whole smallest units.                                                                                                                     |
| `tax`            | integer | Its tax.                                                                                                                                                                        |
| `rounding`       | integer | What its total was rounded by, which only prices that include tax can need; usually nought.                                                                                     |
| `total`          | integer | What it comes to: `net`, `tax` and `rounding` added up.                                                                                                                         |
| `decimal_total`  | real    | `total` as a decimal number.                                                                                                                                                    |
| `transaction_id` | text    | The transaction it posted: `report_transactions.id`. Nothing for a draft, a quote or a template, which post nothing.                                                            |
| `account_id`     | text    | The receivable or payable account its total was posted to: `report_accounts.id`, or nothing.                                                                                    |
| `credits_id`     | text    | For a credit note, the invoice it credits; for a supplier's credit, the bill: `report_invoices.id`. Otherwise nothing.                                                          |
| `job_id`         | text    | The job it is for, or nothing.                                                                                                                                                  |
| `job`            | text    | That job's name, or nothing.                                                                                                                                                    |

## `report_open_items`

What is owed, item by item. An item is a transaction's part in a receivable account, for what
customers owe, or a payable one, for what is owed to suppliers and employees: an invoice, a
credit note, a bill, a payment, a refund, an opening balance. Paying an invoice, or applying a
credit note to it, sets the one against the other, and what is left of each is open. An account's
open amounts add up to its balance.

| Column           | Type    | What it holds                                                                                                                                                                                            |
| ---------------- | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `transaction_id` | text    | The transaction: `report_transactions.id`.                                                                                                                                                               |
| `account_id`     | text    | The receivable or payable account: `report_accounts.id`.                                                                                                                                                 |
| `account`        | text    | That account's full path.                                                                                                                                                                                |
| `side`           | text    | `sales` for a receivable account, `purchases` for a payable one.                                                                                                                                         |
| `contact_id`     | text    | Who it is with: `report_contacts.id`, or nothing.                                                                                                                                                        |
| `contact`        | text    | Their name, or nothing.                                                                                                                                                                                  |
| `date`           | text    | The transaction's date.                                                                                                                                                                                  |
| `due_date`       | text    | When an invoice, a bill or an expense voucher is due; nothing for anything else.                                                                                                                         |
| `kind`           | text    | The kind of document that posted it, as in `report_invoices`; or `payment` for money paid against what is owed, `refund` for money paid back, and `other` for anything else, such as an opening balance. |
| `document_id`    | text    | The document that posted it: `report_invoices.id`, or nothing.                                                                                                                                           |
| `number`         | text    | The document's number, or for anything else the transaction's, or nothing.                                                                                                                               |
| `description`    | text    | The transaction's description.                                                                                                                                                                           |
| `currency`       | text    | The code of the account's currency.                                                                                                                                                                      |
| `places`         | integer | How many decimal places that currency has.                                                                                                                                                               |
| `amount`         | integer | What it came to, in whole smallest units, read so that what is owed is positive: an invoice or a bill is positive, a payment or a credit note negative.                                                  |
| `open`           | integer | What of `amount` is still open, read the same way. Nought once it is settled.                                                                                                                            |
| `decimal_open`   | real    | `open` as a decimal number.                                                                                                                                                                              |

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

What each customer owes, in each currency, and how much of it is overdue:

```sql
SELECT contact, currency,
       SUM(decimal_open) AS owed,
       SUM(CASE WHEN open > 0 AND due_date < date('now') THEN decimal_open ELSE 0 END) AS overdue
  FROM report_open_items
 WHERE side = 'sales' AND open <> 0
 GROUP BY contact_id, currency
 ORDER BY owed DESC;
```

Sales by customer in 2025 before tax, with credit notes taken off:

```sql
SELECT contact, currency, SUM(sign * net) / 100.0 AS sales
  FROM report_invoices
 WHERE kind IN ('invoice', 'credit_note') AND state IN ('issued', 'cancelled')
   AND year = 2025 AND places = 2
 GROUP BY contact_id, currency
 ORDER BY sales DESC;
```
