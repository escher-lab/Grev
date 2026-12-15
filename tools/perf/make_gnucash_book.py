"""Writes an invented GnuCash book with many invoices, for timing an import.

Usage: make_gnucash_book.py <repository root> <out folder> [--invoices 10000] [--others 20000]
                            [--customers 300]

It writes four books. Everything in them is made up, and the same choices make the same books.

- business.gnucash, GnuCash's compressed XML: everyday transactions, and invoices to customers,
  with a bill for every five invoices, a credit note for every thirty-three, and payments of
  one, of several at once, in part or not yet made;
- business.sqlite: the same, as GnuCash's SQLite backend keeps it;
- ledger.gnucash: the same transactions with no business records, lots or links, as an import
  that left them behind would see them;
- everyday.gnucash: the everyday transactions alone.

Documents are posted, paid and written by tools/gnucash-crosscheck/make_business_fixture.py, so
their figures and lots are as GnuCash would have them. Time the imports with the optimized
build, for instance:

    books import <out folder>/business.gnucash <a new folder>
"""

import argparse
import datetime
import gzip
import pathlib
import random
import sqlite3
from fractions import Fraction as F

YEARS = 8
DAYS = YEARS * 365
FIRST = datetime.date(2017, 1, 2)
SHOPS = ["Corner grocer", "Hill Street Fuel", "Northmill Paper", "Ferry tickets", "Post office"]
NAMES = ["Alder", "Birch", "Cedar", "Dunlin", "Elm", "Fulmar", "Gull", "Heron"]
STREETS = ["Quay", "Mill", "Orchard", "Station", "Harbour", "Chapel"]
WORK = ["Design work", "Printing", "Proofs", "Delivery"]


def fixture(root):
    """The fixture generator's records and rules, and the code that writes books from them,
    without the small book of its own between the two."""
    source = (root / "tools/gnucash-crosscheck/make_business_fixture.py").read_text("utf-8")
    rules, rest = source.split("# The year's business, in date order.\n")
    writers = "# --- GnuCash's XML ---" + rest.split("# --- GnuCash's XML ---", 1)[1]
    g = {"__name__": "fixture"}
    exec(compile(rules, "fixture rules", "exec"), g)
    return g, compile(writers, "fixture writers", "exec")


def day(number, count, last=DAYS):
    """The day of one of so many things spread evenly up to the last day."""
    return FIRST + datetime.timedelta(days=number * last // count)


def add_everyday(g, rng, count):
    transaction, split = g["transaction"], g["split"]
    transaction(FIRST, "Opening balance",
                [split(g["CHECKING"], F(50000)), split(g["OPENING"], F(-50000))])
    for i in range(count):
        amount = F(rng.randint(150, 25000), 100)
        transaction(day(i, count), rng.choice(SHOPS),
                    [split(g["CHECKING"], -amount),
                     split(rng.choice([g["SUPPLIES"], g["TRAVEL"]]), amount)])


def add_contacts(g, rng, customers, suppliers):
    for i in range(customers):
        address = g["address"]("Contact %d" % i,
                               ["%d %s Road" % (i + 1, rng.choice(STREETS)),
                                "Port Ellis, WA 98000"],
                               "555-01%02d" % (i % 100), "", "contact%d@example.com" % i)
        g["CUSTOMERS"].append(dict(
            g["HARBOR"], guid=g["guid"]("61", 1000 + i), id="%06d" % (1000 + i), notes="",
            name="%s %s Studio %d" % (rng.choice(NAMES), rng.choice(STREETS), i + 1),
            addr=address))
    for i in range(suppliers):
        g["VENDORS"].append(dict(
            g["PAPER"], guid=g["guid"]("62", 1000 + i), id="%06d" % (1000 + i), notes="",
            name="%s Supply %d" % (rng.choice(NAMES), i + 1)))
    return g["CUSTOMERS"][-customers:], g["VENDORS"][-suppliers:]


def add_sales(g, rng, customers, count):
    """Invoices, each perhaps credited a little, and their payments."""
    # Each customer's invoices not yet paid in full, with what is left of them.
    waiting = {}
    for i in range(count):
        when, who = day(i, count, DAYS - 60), rng.choice(customers)
        owner = ("customer", who)
        lines = [g["entry"](rng.choice(WORK), rng.randint(1, 20), when,
                            rng.choice([g["DESIGN"], g["PRINTING"]]),
                            F(rng.randint(500, 15000), 100),
                            rng.choice([g["SALES_TAX_POSTED"], g["SALES_TAX_POSTED"], None]),
                            discount=rng.choice([0, 0, 0, 5]))
                 for _ in range(rng.randint(1, 4))]
        invoice = g["invoice"](len(g["INVOICES"]) + 1, "%06d" % (i + 1), owner, when, lines,
                               posted=when, terms=g["NET_14_POSTED"], post_account=g["AR"])
        left = invoice["total"]
        if i % 33 == 5:
            line = g["entry"]("Credited", -1, when, g["DESIGN"], F(rng.randint(100, 400), 100),
                              g["SALES_TAX_POSTED"])
            credit = g["invoice"](len(g["INVOICES"]) + 1, "CN%05d" % (i + 1), owner, when,
                                  [line], posted=when, terms=g["NET_14_POSTED"],
                                  post_account=g["AR"], credit_note=True)
            g["link"](when, owner, [(credit["lot"], credit["total"]),
                                    (invoice["lot"], -credit["total"])])
            left -= credit["total"]
        unpaid = waiting.setdefault(who["guid"], [])
        unpaid.append((invoice, left))
        chance, paid_on = rng.random(), when + datetime.timedelta(days=rng.randint(3, 50))
        if chance < 0.55:
            pieces = [(one["lot"], -part) for one, part in unpaid if part > 0]
            if pieces:
                g["payment"](paid_on, owner, -sum(part for _, part in pieces), pieces)
            unpaid.clear()
        elif chance < 0.65:
            oldest, part = unpaid[0]
            half = F(int(part * 50), 100)
            if half > 0:
                g["payment"](paid_on, owner, half, [(oldest["lot"], -half)])
                unpaid[0] = (oldest, part - half)


def add_purchases(g, rng, suppliers, count):
    for i in range(count):
        when, who = day(i, count, DAYS - 60), rng.choice(suppliers)
        owner = ("vendor", who)
        lines = [g["entry"]("Paper, %d reams" % reams, reams, when, b_acct=g["SUPPLIES"],
                            b_price=F(rng.randint(500, 5000), 100),
                            b_taxtable=g["INPUT_TAX_POSTED"])
                 for reams in range(1, rng.randint(2, 4))]
        bill = g["invoice"](len(g["INVOICES"]) + 1, "B%06d" % (i + 1), owner, when, lines,
                            posted=when, terms=g["NET_14_POSTED"], post_account=g["AP"],
                            billing_id="PI-%d" % (i + 1))
        if rng.random() < 0.9:
            g["payment"](when + datetime.timedelta(days=14), owner, -bill["total"],
                         [(bill["lot"], bill["total"])])


def leave_the_business_out(g):
    for records in ["CUSTOMERS", "VENDORS", "EMPLOYEES", "INVOICES", "ENTRIES", "TAX_TABLES",
                    "TERMS", "BUSINESS"]:
        g[records] = []
    g["COUNTERS"] = {}
    for account in g["ACCOUNTS"]:
        account["lots"] = []
    for transaction in g["TRANSACTIONS"]:
        transaction["slots"] = [slot for slot in transaction["slots"] if slot[0] == "date-posted"]
        for split in transaction["splits"]:
            split["lot"] = None


def write(g, writers, folder, name, also_sqlite=False):
    exec(writers, g)
    plain = folder / (name + ".xml")
    g["write_xml"](plain)
    packed = folder / (name + ".gnucash")
    with gzip.open(packed, "wb", 6) as out:
        out.write(plain.read_bytes())
    print("%s: %d transactions, %d splits, %d documents with %d lines; %.1f MB, %.0f MB unpacked"
          % (packed.name, len(g["TRANSACTIONS"]),
             sum(len(one["splits"]) for one in g["TRANSACTIONS"]), len(g["INVOICES"]),
             len(g["ENTRIES"]), packed.stat().st_size / 1e6, plain.stat().st_size / 1e6))
    plain.unlink()
    if also_sqlite:
        statements = folder / (name + ".sql")
        g["write_sql"](statements)
        database = folder / (name + ".sqlite")
        database.unlink(missing_ok=True)
        connection = sqlite3.connect(database)
        connection.executescript("BEGIN;\n" + statements.read_text("utf-8") + "\nCOMMIT;")
        connection.close()
        statements.unlink()
        print("%s: the same, %.0f MB" % (database.name, database.stat().st_size / 1e6))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("root", type=pathlib.Path)
    parser.add_argument("out", type=pathlib.Path)
    parser.add_argument("--invoices", type=int, default=10_000)
    parser.add_argument("--others", type=int, default=20_000)
    parser.add_argument("--customers", type=int, default=300)
    choices = parser.parse_args()
    choices.out.mkdir(parents=True, exist_ok=True)

    for name in ["business", "ledger", "everyday"]:
        g, writers = fixture(choices.root)
        rng = random.Random(1)
        add_everyday(g, rng, choices.others)
        if name != "everyday":
            customers, suppliers = add_contacts(g, rng, choices.customers, 40)
            add_sales(g, rng, customers, choices.invoices)
            add_purchases(g, rng, suppliers, choices.invoices // 5)
        g.update(PRICES=[], JOBS=[], ORDERS=[], COUNTER_FORMATS={}, DEFAULT_TABLES=[],
                 BOOK=dict(guid=g["guid"]("b6", 0)),
                 BUSINESS=[("Company Name", "Marlow & Finch Design")],
                 COUNTERS={"gncInvoice": choices.invoices, "gncBill": choices.invoices // 5,
                           "gncCustomer": 1000 + choices.customers, "gncVendor": 1040})
        if name != "business":
            leave_the_business_out(g)
        write(g, writers, choices.out, name, also_sqlite=name == "business")


if __name__ == "__main__":
    main()
