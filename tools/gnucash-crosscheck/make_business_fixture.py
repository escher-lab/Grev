"""Writes the invented GnuCash book with business records that Books' import tests read.

Everything in the book is made up: the firm, its contacts, documents and figures. Its posted
figures follow GnuCash's rules, as read in GnuCash's own source as a specification (nothing is
copied from it):

- an entry's value is its quantity times its price, less its discount, rounded half up to the
  currency's unit; its tax is worked out for each tax account and left unrounded;
- a discount is taken before tax, alongside it (the tax is on the value before the discount),
  or after it (a percentage of the value with its tax);
- when a price includes tax, the value is the price less any fixed tax, divided by one plus the
  percentages;
- an invoice's tax is added up for each tax account and rounded once;
- a credit note keeps its quantities negated;
- posting makes one transaction, whose receivable or payable split is the only one in a new
  lot tied to the invoice; lines paid by company card credit the employee's card account.

Run it as `python -I make_business_fixture.py <repository root>`. It writes
crates/books-import/tests/fixtures/business.gnucash and business-sqlite.sql, and prints each
document's figures and each lot's balance.
"""

import datetime
import pathlib
import sys
from fractions import Fraction as F
from xml.sax.saxutils import escape


def guid(prefix, n):
    return prefix + format(n, "0%dx" % (32 - len(prefix)))


def half_up(x, unit=100):
    """Rounds to the unit, a tie away from nought."""
    v = F(x) * unit
    sign = -1 if v < 0 else 1
    whole, rest = divmod(abs(v.numerator), v.denominator)
    if 2 * rest >= v.denominator:
        whole += 1
    return F(sign * whole, unit)


def ratio(x, denom=None):
    """GnuCash's num/denom."""
    x = F(x)
    if denom is None:
        return "%d/%d" % (x.numerator, x.denominator)
    n = x * denom
    assert n.denominator == 1, (x, denom)
    return "%d/%d" % (n.numerator, denom)


def money(x):
    return "%.2f" % x


def day(text):
    return datetime.date.fromisoformat(text)


def stamp(date, time="10:59:00"):
    return "%s %s +0000" % (date.isoformat(), time)


def sql_time(date, time="10:59:00"):
    return "%s %s" % (date.isoformat(), time)


# The book's currencies.
USD = dict(guid=guid("c6", 1), space="CURRENCY", id="USD", name="US Dollar", fraction=100)
EUR = dict(guid=guid("c6", 2), space="CURRENCY", id="EUR", name="Euro", fraction=100)
COMMODITIES = [USD, EUR]

# Accounts, parents first.
ACCOUNTS = []


def account(n, name, kind, parent=None, commodity=USD, placeholder=False):
    acc = dict(guid=guid("a6", n), name=name, type=kind, parent=parent, commodity=commodity,
               placeholder=placeholder, lots=[])
    ACCOUNTS.append(acc)
    return acc


ROOT = account(0, "Root Account", "ROOT")
ASSETS = account(1, "Assets", "ASSET", ROOT, placeholder=True)
CHECKING = account(2, "Checking", "BANK", ASSETS)
AR = account(3, "Accounts Receivable", "RECEIVABLE", ASSETS)
AR_EUR = account(4, "Accounts Receivable in euros", "RECEIVABLE", ASSETS, commodity=EUR)
TAX_PAID = account(5, "Tax paid", "ASSET", ASSETS)
LIABILITIES = account(6, "Liabilities", "LIABILITY", ROOT, placeholder=True)
AP = account(7, "Accounts Payable", "PAYABLE", LIABILITIES)
CARD = account(8, "Company card", "CREDIT", LIABILITIES)
STATE_TAX = account(9, "Sales tax, state", "LIABILITY", LIABILITIES)
COUNTY_TAX = account(10, "Sales tax, county", "LIABILITY", LIABILITIES)
RECYCLING = account(11, "Recycling fees", "LIABILITY", LIABILITIES)
EQUITY = account(12, "Equity", "EQUITY", ROOT, placeholder=True)
OPENING = account(13, "Opening Balances", "EQUITY", EQUITY)
INCOME = account(14, "Income", "INCOME", ROOT, placeholder=True)
DESIGN = account(15, "Design", "INCOME", INCOME)
PRINTING = account(16, "Printing", "INCOME", INCOME)
EXPENSES = account(17, "Expenses", "EXPENSE", ROOT, placeholder=True)
SUPPLIES = account(18, "Supplies", "EXPENSE", EXPENSES)
TRAVEL = account(19, "Travel", "EXPENSE", EXPENSES)

# Tax tables. Posting freezes a hidden copy of each table an entry uses: the "Sales tax" copy
# made before its county rate went from 2% to 2.25% differs from the table, the later one
# does not.
TAX_TABLES = []


def tax_table(n, name, lines, parent=None, refcount=0):
    table = dict(guid=guid("67", n), name=name, lines=lines, parent=parent, child=None,
                 invisible=parent is not None, refcount=refcount)
    TAX_TABLES.append(table)
    return table


STATE = (STATE_TAX, "PERCENT", F(13, 2))
COUNTY = (COUNTY_TAX, "PERCENT", F(9, 4))
SALES_TAX = tax_table(1, "Sales tax", [STATE, COUNTY], refcount=2)
SALES_TAX_BEFORE = tax_table(2, "Sales tax", [STATE, (COUNTY_TAX, "PERCENT", F(2))], SALES_TAX)
SALES_TAX_POSTED = tax_table(3, "Sales tax", [STATE, COUNTY], SALES_TAX)
SALES_TAX["child"] = SALES_TAX_POSTED
RECYCLING_FEE = tax_table(4, "Recycling fee", [(RECYCLING, "VALUE", F(1, 2))])
RECYCLING_FEE_POSTED = tax_table(5, "Recycling fee", [(RECYCLING, "VALUE", F(1, 2))], RECYCLING_FEE)
RECYCLING_FEE["child"] = RECYCLING_FEE_POSTED
INPUT_TAX = tax_table(6, "Input tax", [(TAX_PAID, "PERCENT", F(10))], refcount=1)
INPUT_TAX_POSTED = tax_table(7, "Input tax", [(TAX_PAID, "PERCENT", F(10))], INPUT_TAX)
INPUT_TAX["child"] = INPUT_TAX_POSTED

# Terms, with their hidden copies.
TERMS = []


def terms(n, name, description, kind, due, disc_days=0, discount=F(0), cutoff=0, parent=None,
          refcount=0):
    term = dict(guid=guid("68", n), name=name, description=description, kind=kind, due=due,
                disc_days=disc_days, discount=discount, cutoff=cutoff, parent=parent,
                child=None, invisible=parent is not None, refcount=refcount)
    TERMS.append(term)
    return term


NET_14 = terms(1, "Net 14", "Due in 14 days, 2% off within 7", "days", 14, 7, F(2), refcount=2)
NET_14_POSTED = terms(2, "Net 14", "Due in 14 days, 2% off within 7", "days", 14, 7, F(2),
                      parent=NET_14)
NET_14["child"] = NET_14_POSTED
TENTH = terms(3, "10th of next month", "Due on the 10th of the next month", "proximo", 10,
              cutoff=25, refcount=1)
TENTH_POSTED = terms(4, "10th of next month", "Due on the 10th of the next month", "proximo", 10,
                     cutoff=25, parent=TENTH)
TENTH["child"] = TENTH_POSTED


def last_day(year, month):
    following = datetime.date(year + month // 12, month % 12 + 1, 1)
    return (following - datetime.timedelta(days=1)).day


def due_date(term, posted):
    """GnuCash's due date: so many days on, or a day of the next month, two months on when
    posted after the cutoff."""
    if term is None:
        return posted
    if term["kind"] == "days":
        return posted + datetime.timedelta(days=term["due"])
    cutoff = term["cutoff"]
    if cutoff <= 0:
        cutoff += last_day(posted.year, posted.month)
    months = posted.month + (1 if posted.day <= cutoff else 2)
    year = posted.year + (months - 1) // 12
    month = (months - 1) % 12 + 1
    return datetime.date(year, month, min(term["due"], last_day(year, month)))


# Contacts.
def address(name="", lines=(), phone="", fax="", email=""):
    lines = list(lines) + [""] * (4 - len(lines))
    return dict(name=name, addr1=lines[0], addr2=lines[1], addr3=lines[2], addr4=lines[3],
                phone=phone, fax=fax, email=email)


CUSTOMERS = [
    dict(guid=guid("61", 1), name="Harbor Lane Bakery", id="000001",
         addr=address("Dana Whitfield", ["14 Harbor Lane", "Port Ellis, WA 98000"], "555-0142",
                      "", "orders@harborlane.example"),
         shipaddr=address("Harbor Lane Bakery", ["Loading dock, 16 Harbor Lane",
                                                 "Port Ellis, WA 98000"]),
         notes="Pays by bank transfer.", terms=NET_14, taxincluded="NO", active=True,
         discount=F(0), credit=F(5000), currency=USD, use_tt=True, taxtable=SALES_TAX),
    dict(guid=guid("61", 2), name="Quarry Hill Books", id="000002",
         addr=address("Lee Okafor", ["3 Quarry Hill", "Port Ellis, WA 98002"], "555-0168",
                      "555-0169", "accounts@quarryhill.example"),
         shipaddr=address(), notes="", terms=TENTH, taxincluded="YES", active=True,
         discount=F(5), credit=F(0), currency=USD, use_tt=False, taxtable=None),
    dict(guid=guid("61", 3), name="Ostwind Möbel GmbH", id="000003",
         addr=address("Jana Krüger", ["Lindenstraße 7", "20095 Hamburg", "Germany"], "",
                      "", "einkauf@ostwind.example"),
         shipaddr=address(), notes="Invoices in euros.", terms=None, taxincluded="USEGLOBAL",
         active=True, discount=F(0), credit=F(0), currency=EUR, use_tt=True, taxtable=None),
    # An old customer whose number was typed, and is the same as another's.
    dict(guid=guid("61", 4), name="Old Mill Café", id="000002",
         addr=address("", ["1 Mill Road", "Port Ellis, WA 98003"]), shipaddr=address(),
         notes="Closed in 2024.", terms=None, taxincluded="USEGLOBAL", active=False,
         discount=F(0), credit=F(0), currency=USD, use_tt=False, taxtable=None),
]
HARBOR, QUARRY, OSTWIND, OLD_MILL = CUSTOMERS

VENDORS = [
    dict(guid=guid("62", 1), name="Paper & Ink Supply", id="000001",
         addr=address("Morgan Hale", ["Unit 4, Dockside Trading Estate", "Port Ellis, WA 98004"],
                      "555-0176", "555-0177", "sales@paperink.example"),
         notes="Delivers on Tuesdays.", terms=NET_14, taxincluded="USEGLOBAL", active=True,
         currency=USD, use_tt=True, taxtable=INPUT_TAX),
]
PAPER = VENDORS[0]

EMPLOYEES = [
    dict(guid=guid("63", 1), username="ravery", id="000001",
         addr=address("Robin Avery", ["9 Fern Street", "Port Ellis, WA 98005"], "555-0190", "",
                      "robin@marlowfinch.example"),
         language="", acl="", active=True, workday=F(8), rate=F(45), currency=USD, ccard=CARD),
]
ROBIN = EMPLOYEES[0]

JOBS = [
    dict(guid=guid("64", 1), id="JOB-001", name="Spring catalogue", reference="PO 4471",
         owner=("customer", QUARRY), active=True, rate=F(60)),
]
CATALOGUE = JOBS[0]

ORDERS = [
    dict(guid=guid("69", 1), id="000001", owner=("customer", QUARRY), opened=day("2025-01-05"),
         notes="Catalogue paper, to be confirmed", reference="Q-17", active=True),
]

OWNER_TYPES = {"customer": 2, "job": 3, "vendor": 4, "employee": 5}
OWNER_NAMES = {"customer": "gncCustomer", "job": "gncJob", "vendor": "gncVendor",
               "employee": "gncEmployee"}


def end_owner(owner):
    kind, record = owner
    return record["owner"] if kind == "job" else owner


def owner_name(owner):
    kind, record = end_owner(owner)
    return record["addr"]["name"] if kind == "employee" else record["name"]


# Transactions, lots and splits.
TRANSACTIONS = []
counts = {"txn": 0, "split": 0, "lot": 0, "entry": 0}


def next_id(kind, prefix):
    counts[kind] += 1
    return guid(prefix, counts[kind])


def new_lot(acc, invoice=None, owner=None, title=None):
    lot = dict(guid=next_id("lot", "d6"), account=acc, invoice=invoice, owner=owner, title=title,
               splits=[])
    acc["lots"].append(lot)
    return lot


def split(acc, value, quantity=None, memo="", action="", lot=None):
    s = dict(guid=next_id("split", "f6"), account=acc, value=F(value),
             quantity=F(value) if quantity is None else F(quantity), memo=memo, action=action,
             lot=lot)
    if lot is not None:
        lot["splits"].append(s)
    return s


def transaction(date, description, splits, currency=USD, num="", slots=()):
    assert sum(s["value"] for s in splits) == 0, (description, [s["value"] for s in splits])
    txn = dict(guid=next_id("txn", "e6"), currency=currency, num=num, date=date,
               description=description, splits=splits,
               slots=[("date-posted", "gdate", date)] + list(slots))
    for s in splits:
        s["txn"] = txn
    TRANSACTIONS.append(txn)
    return txn


# Documents.
INVOICES = []
ENTRIES = []


def entry(description, qty, date, acct=None, price=0, taxtable=None, included=False,
          discount=F(0), disc_type="PERCENT", disc_how="PRETAX", action="", notes="",
          taxable=True, b_acct=None, b_price=F(0), b_taxtable=None, b_pay="CASH",
          billable=False, billto=None):
    """An entry. GnuCash makes every entry taxable on both sides until told otherwise; one
    without a tax table still has no tax."""
    e = dict(guid=next_id("entry", "66"), description=description, qty=F(qty), date=date,
             i_acct=acct, i_price=F(price), i_taxable=taxable, i_taxtable=taxtable,
             i_taxincluded=included, i_discount=F(discount), i_disc_type=disc_type,
             i_disc_how=disc_how, action=action, notes=notes, b_acct=b_acct,
             b_price=F(b_price), b_taxable=True, b_taxtable=b_taxtable, b_taxincluded=False,
             b_pay=b_pay, billable=billable, billto=billto, invoice=None, bill=None)
    ENTRIES.append(e)
    return e


def compute(qty, price, table, included, discount, disc_type, disc_how):
    """An entry's value, unrounded, and its tax for each account."""
    aggregate = qty * price
    lines = table["lines"] if table else []
    fixed = sum((amount for _, kind, amount in lines if kind == "VALUE"), F(0))
    percent = sum((amount for _, kind, amount in lines if kind == "PERCENT"), F(0)) / 100
    pretax = (aggregate - fixed) / (1 + percent) if table and included else aggregate
    if disc_how in ("PRETAX", "SAMETIME"):
        if disc_type == "PERCENT":
            discount = pretax * discount / 100
        value = pretax - discount
        if disc_how == "PRETAX":
            pretax = value
    else:
        if disc_type == "PERCENT":
            after_tax = pretax + pretax * percent + fixed
            discount = after_tax * discount / 100
        value = pretax - discount
    taxes = {}
    for acc, kind, amount in lines:
        tax = amount if kind == "VALUE" else pretax * amount / 100
        taxes[acc["guid"]] = taxes.get(acc["guid"], F(0)) + tax
    return value, taxes


def invoice(n, id, owner, opened, entries, posted=None, terms=None, credit_note=False,
            billing_id="", notes="", currency=USD, post_account=None, accumulate=True,
            rates=None, memo=""):
    inv = dict(guid=guid("65", n), id=id, owner=owner, opened=opened, posted=posted,
               terms=terms, credit_note=credit_note, billing_id=billing_id, notes=notes,
               currency=currency, post_account=post_account, entries=entries, active=True,
               txn=None, lot=None)
    kind = end_owner(owner)[0]
    for e in entries:
        if kind == "customer":
            e["invoice"] = inv
        else:
            e["bill"] = inv
    INVOICES.append(inv)
    if posted is not None:
        post(inv, accumulate, rates or {}, memo)
    return inv


TYPE_NAMES = {("customer", False): "Invoice", ("customer", True): "Credit Note",
              ("vendor", False): "Bill", ("vendor", True): "Credit Note",
              ("employee", False): "Expense", ("employee", True): "Credit Note"}


def post(inv, accumulate, rates, memo):
    kind, record = end_owner(inv["owner"])
    is_cust = kind == "customer"
    is_cn = inv["credit_note"]
    unit = inv["currency"]["fraction"]
    type_name = TYPE_NAMES[(kind, is_cn)]
    entries = sorted(inv["entries"], key=lambda e: (e["date"], e["guid"]))

    def side(e):
        if is_cust:
            return (e["i_acct"], e["i_price"], e["i_taxtable"] if e["i_taxable"] else None,
                    e["i_taxincluded"], e["i_discount"], e["i_disc_type"], e["i_disc_how"])
        return (e["b_acct"], e["b_price"], e["b_taxtable"] if e["b_taxable"] else None,
                e["b_taxincluded"], F(0), "VALUE", "PRETAX")

    net = F(0)
    doc_taxes = {}
    figures = []
    for e in entries:
        acct, price, table, included, discount, disc_type, disc_how = side(e)
        value, taxes = compute(e["qty"], price, table, included, discount, disc_type, disc_how)
        rounded = half_up(value, unit)
        e["value" if is_cust else "b_value"] = rounded
        figures.append((e, acct, rounded))
        net += -rounded if is_cn else rounded
        for acc, tax in taxes.items():
            doc_taxes[acc] = doc_taxes.get(acc, F(0)) + (-tax if is_cn else tax)
    taxes = {acc: half_up(tax, unit) for acc, tax in doc_taxes.items()}
    total = net + sum(taxes.values())
    inv["net"], inv["tax"], inv["total"] = net, sum(taxes.values()), total
    if is_cust != is_cn:
        total = -total
        taxes = {acc: -tax for acc, tax in taxes.items()}

    by_guid = {a["guid"]: a for a in ACCOUNTS}
    txn_currency = inv["currency"]

    def make(acc, value, memo):
        quantity = value
        if acc["commodity"] is not txn_currency:
            quantity = half_up(value * rates[acc["guid"]], acc["commodity"]["fraction"])
        return split(acc, value, quantity, memo=memo, action=type_name)

    splits = []
    gathered = {}
    order = []
    card = record.get("ccard") if kind == "employee" else None
    for e, acct, rounded in figures:
        value = -rounded if is_cust else rounded
        if accumulate:
            if acct["guid"] not in gathered:
                order.append(acct["guid"])
                gathered[acct["guid"]] = F(0)
            gathered[acct["guid"]] += value
        else:
            splits.append(make(acct, value, e["description"]))
        if card is not None and e["b_pay"] == "CARD":
            total -= value
            splits.append(make(card, -value, e["description"]))
    for acc, tax in taxes.items():
        if acc not in gathered:
            order.append(acc)
            gathered[acc] = F(0)
        gathered[acc] += tax
    for acc in order:
        splits.append(make(by_guid[acc], gathered[acc], memo))
    lot = new_lot(inv["post_account"], invoice=inv, title="%s %s" % (type_name, inv["id"]))
    posted_split = split(inv["post_account"], -total, memo=memo, action=type_name, lot=lot)
    splits.append(posted_split)
    due = due_date(inv["terms"], inv["posted"])
    inv["due"] = due
    inv["txn"] = transaction(
        inv["posted"], owner_name(inv["owner"]), splits, currency=inv["currency"], num=inv["id"],
        slots=[("gncInvoice/invoice-guid", "guid", inv["guid"]),
               ("trans-date-due", "timespec", due),
               ("trans-read-only", "string",
                "Generated from an invoice. Try unposting the invoice."),
               ("trans-txn-type", "string", "I")])
    inv["lot"] = lot
    inv["posted_split"] = posted_split


def payment(date, owner, bank, pieces, account=CHECKING, memo=""):
    """A payment: the bank's split and one receivable or payable split for each lot."""
    splits = [split(account, bank, memo=memo, action="Payment")]
    for lot, value in pieces:
        splits.append(split(lot["account"], value, memo=memo, action="Payment", lot=lot))
    return transaction(date, owner_name(owner), splits,
                       slots=[("trans-txn-type", "string", "P")])


def link(date, owner, pieces):
    """A link between two documents' lots: two splits that cancel."""
    splits = [split(lot["account"], value, action="Lot Link", lot=lot) for lot, value in pieces]
    return transaction(date, owner_name(owner), splits,
                       slots=[("trans-txn-type", "string", "L")])


def balance(lot):
    return sum((s["quantity"] for s in lot["splits"]), F(0))


# The year's business, in date order.
transaction(day("2025-01-01"), "Opening balance",
            [split(CHECKING, F(5000)), split(OPENING, F(-5000))])

INV1 = invoice(
    1, "000001", ("customer", HARBOR), day("2025-01-08"), posted=day("2025-01-10"),
    terms=NET_14_POSTED, post_account=AR, billing_id="PO 1182",
    notes="Thank you for your business.",
    entries=[
        entry("Logo design", 10, day("2025-01-08"), DESIGN, 85, SALES_TAX_BEFORE,
              action="Hours"),
        entry("Business cards, 3 boxes", 3, day("2025-01-08"), PRINTING, F(3333, 100),
              SALES_TAX_BEFORE, discount=10, disc_type="PERCENT", disc_how="PRETAX"),
        entry("Rush fee", 1, day("2025-01-08"), DESIGN, 60, SALES_TAX_BEFORE, discount=10,
              disc_type="VALUE", disc_how="PRETAX"),
    ])

BINDING_WIRE = entry("Binding wire", 2, day("2025-01-15"), PRINTING, 15, SALES_TAX_POSTED,
                     b_acct=SUPPLIES, b_price=15, billable=True, billto=("customer", QUARRY))
BILL1 = invoice(
    2, "000001", ("vendor", PAPER), day("2025-01-14"), posted=day("2025-01-15"),
    terms=NET_14_POSTED, post_account=AP, billing_id="PI-20931", accumulate=False,
    entries=[
        entry("Coated paper, 20 reams", 20, day("2025-01-14"), b_acct=SUPPLIES,
              b_price=F(1875, 100), b_taxtable=INPUT_TAX_POSTED),
        entry("Ink cartridges", 4, day("2025-01-14"), b_acct=SUPPLIES, b_price=F(3110, 100),
              billable=True, billto=("job", CATALOGUE)),
        BINDING_WIRE,
    ])

SUPPLIER_CREDIT = invoice(
    3, "000002", ("vendor", PAPER), day("2025-01-20"), posted=day("2025-01-20"),
    terms=NET_14_POSTED, post_account=AP, credit_note=True, billing_id="PI-C-0412",
    entries=[entry("Returned paper, 2 reams", -2, day("2025-01-20"), b_acct=SUPPLIES,
                   b_price=F(1875, 100), b_taxtable=INPUT_TAX_POSTED)])

payment(day("2025-01-24"), ("customer", HARBOR), F(500), [(INV1["lot"], F(-500))])

# The supplier's credit taken off the bill when it was paid.
payment(day("2025-01-29"), ("vendor", PAPER),
        -(BILL1["total"] - SUPPLIER_CREDIT["total"]),
        [(BILL1["lot"], BILL1["total"]), (SUPPLIER_CREDIT["lot"], -SUPPLIER_CREDIT["total"])])

INV2 = invoice(
    4, "000002", ("customer", HARBOR), day("2025-02-03"), posted=day("2025-02-03"),
    terms=NET_14_POSTED, post_account=AR, accumulate=False,
    entries=[
        entry("Menu layout", 1, day("2025-02-03"), DESIGN, 240, SALES_TAX_POSTED, discount=15,
              disc_type="VALUE", disc_how="SAMETIME"),
        entry("Flyers, 500", 500, day("2025-02-03"), PRINTING, F(37, 100), SALES_TAX_POSTED,
              discount=5, disc_type="PERCENT", disc_how="POSTTAX"),
    ])

# Paid ahead, before the catalogue's invoice.
PREPAYMENT_LOT = new_lot(AR, owner=("customer", QUARRY))
PREPAYMENT = payment(day("2025-02-05"), ("customer", QUARRY), F(1200),
                     [(PREPAYMENT_LOT, F(-1200))])

CREDIT_NOTE = invoice(
    5, "000003", ("customer", HARBOR), day("2025-02-10"), posted=day("2025-02-10"),
    terms=NET_14_POSTED, post_account=AR, credit_note=True,
    entries=[entry("Menu layout, second revision not needed", -1, day("2025-02-10"), DESIGN, 50,
                   SALES_TAX_POSTED)])
link(day("2025-02-10"), ("customer", HARBOR),
     [(CREDIT_NOTE["lot"], CREDIT_NOTE["total"]), (INV2["lot"], -CREDIT_NOTE["total"])])

VOUCHER = invoice(
    6, "000001", ("employee", ROBIN), day("2025-02-14"), posted=day("2025-02-14"),
    post_account=AP, notes="Trade fair in Spokane",
    entries=[
        entry("Train to trade fair", 1, day("2025-02-12"), b_acct=TRAVEL, b_price=F(8640, 100)),
        entry("Hotel, two nights", 2, day("2025-02-12"), b_acct=TRAVEL, b_price=120,
              b_pay="CARD"),
    ])

INV3 = invoice(
    7, "000004", ("job", CATALOGUE), day("2025-02-18"), posted=day("2025-02-20"),
    terms=TENTH_POSTED, post_account=AR, billing_id="PO 4471",
    entries=[
        entry("Catalogue printing, 200 copies", 200, day("2025-02-18"), PRINTING, F(435, 100),
              SALES_TAX_POSTED, included=True),
        entry("Proof copies", 3, day("2025-02-18"), PRINTING, 12, SALES_TAX_POSTED,
              included=True),
        BINDING_WIRE,
    ])

# Posting the catalogue's invoice took what it needed from the money paid ahead: GnuCash cut
# the payment's split in two, and moved one piece into the invoice's lot.
prepaid = PREPAYMENT["splits"][1]
assert prepaid["lot"] is PREPAYMENT_LOT
taken = INV3["total"]
prepaid["value"] = prepaid["quantity"] = -(F(1200) - taken)
moved = split(AR, -taken, memo="", action="Payment", lot=INV3["lot"])
moved["txn"] = PREPAYMENT
PREPAYMENT["splits"].insert(2, moved)

payment(day("2025-02-25"), ("customer", HARBOR), F(400) + INV2["total"] - CREDIT_NOTE["total"],
        [(INV1["lot"], F(-400)), (INV2["lot"], -(INV2["total"] - CREDIT_NOTE["total"]))])

REIMBURSED = VOUCHER["posted_split"]["value"]
payment(day("2025-02-28"), ("employee", ROBIN), REIMBURSED, [(VOUCHER["lot"], -REIMBURSED)])

INV4 = invoice(
    8, "000005", ("customer", HARBOR), day("2025-03-05"), posted=day("2025-03-05"),
    terms=NET_14_POSTED, post_account=AR, accumulate=False,
    entries=[
        entry("Packaging boxes", 100, day("2025-03-05"), PRINTING, F(120, 100),
              RECYCLING_FEE_POSTED),
        entry("Sticker sheets", 1, day("2025-03-05"), PRINTING, F(1718, 100), SALES_TAX_POSTED,
              discount=10, disc_type="PERCENT", disc_how="PRETAX"),
    ])

INV_EUR = invoice(
    9, "INV-00012", ("customer", OSTWIND), day("2025-03-12"), posted=day("2025-03-12"),
    currency=EUR, post_account=AR_EUR, rates={DESIGN["guid"]: F(108, 100)},
    entries=[entry("Exhibition stand design", 1, day("2025-03-12"), DESIGN, 500,
                   taxable=False)])

# Paid too much: what is over waits in a lot of its own.
OVERPAID_LOT = new_lot(AR, owner=("customer", HARBOR))
payment(day("2025-03-20"), ("customer", HARBOR), F(150),
        [(INV4["lot"], -INV4["total"]), (OVERPAID_LOT, -(F(150) - INV4["total"]))])

DRAFT = invoice(
    10, "INV-00007", ("customer", QUARRY), day("2025-03-25"),
    notes="Waiting for the final artwork",
    entries=[entry("Poster run", 50, day("2025-03-25"), PRINTING, F(210, 100), SALES_TAX,
                   included=True)])

# A lot left empty, which GnuCash's own checks would remove.
EMPTY_LOT = new_lot(AR, owner=("customer", HARBOR))

PRICES = [dict(guid=guid("96", 1), commodity=EUR, currency=USD, date=day("2025-03-12"),
               source="user:invoice-post", value=F(108, 100))]

COUNTERS = {"gncCustomer": 4, "gncVendor": 1, "gncEmployee": 1, "gncJob": 1, "gncInvoice": 7,
            "gncBill": 2, "gncExpVoucher": 1, "gncOrder": 1}
COUNTER_FORMATS = {"gncInvoice": "INV-%05li", "gncJob": "JOB-%03li"}
BUSINESS = [
    ("Company Name", "Marlow & Finch Design"),
    ("Company Address", "22 Kestrel Row\nPort Ellis, WA 98001"),
    ("Company Contact Person", "Sam Finch"),
    ("Company Phone Number", "555-0100"),
    ("Company Fax Number", "555-0101"),
    ("Company Email Address", "studio@marlowfinch.example"),
    ("Company Website URL", "https://marlowfinch.example"),
    ("Company ID", "12-3456789"),
]
# What a customer with no tax of its own is taxed under, kept by its guid. The customer in
# Germany is taxed its own way: not at all.
DEFAULT_TABLES = [("Default Customer TaxTable", SALES_TAX)]
BOOK = dict(guid=guid("b6", 0))


# --- GnuCash's XML ---------------------------------------------------------------------------

def x(text):
    return escape(text, {'"': "&quot;"})


def cmdty(tag, c, indent):
    return "%s<%s><cmdty:space>%s</cmdty:space><cmdty:id>%s</cmdty:id></%s>" % (
        indent, tag, c["space"], c["id"], tag)


def slot_xml(key, kind, value, indent):
    pad = indent
    if kind == "frame":
        inner = "\n".join(slot_xml(k, t, v, indent + "    ") for k, t, v in value)
        return ("%s<slot>\n%s  <slot:key>%s</slot:key>\n%s  <slot:value type=\"frame\">\n%s\n"
                "%s  </slot:value>\n%s</slot>" % (pad, pad, x(key), pad, inner, pad, pad))
    if kind == "timespec":
        body = "<ts:date>%s</ts:date>" % stamp(value)
    elif kind == "gdate":
        body = "<gdate>%s</gdate>" % value.isoformat()
    elif kind == "numeric":
        body = ratio(value)
    elif kind == "integer":
        body = str(value)
    else:
        body = x(value)
    return "%s<slot><slot:key>%s</slot:key><slot:value type=\"%s\">%s</slot:value></slot>" % (
        pad, x(key), kind, body)


def nest(slots):
    """Turns paths such as gncInvoice/invoice-guid into frames."""
    tree = []
    for path, kind, value in slots:
        parts = path.split("/")
        level = tree
        for part in parts[:-1]:
            found = [s for s in level if s[0] == part and s[1] == "frame"]
            if found:
                level = found[0][2]
            else:
                frame = (part, "frame", [])
                level.append(frame)
                level = frame[2]
        level.append((parts[-1], kind, value))
    return tree


def slots_xml(tag, slots, indent):
    if not slots:
        return []
    out = ["%s<%s>" % (indent, tag)]
    out += [slot_xml(k, t, v, indent + "  ") for k, t, v in nest(slots)]
    out.append("%s</%s>" % (indent, tag))
    return out


def address_xml(tag, addr, indent):
    fields = [(k, addr[k]) for k in ("name", "addr1", "addr2", "addr3", "addr4", "phone", "fax",
                                     "email") if addr[k]]
    if not fields:
        return ["%s<%s version=\"2.0.0\"/>" % (indent, tag)]
    out = ["%s<%s version=\"2.0.0\">" % (indent, tag)]
    out += ["%s  <addr:%s>%s</addr:%s>" % (indent, k, x(v), k) for k, v in fields]
    out.append("%s</%s>" % (indent, tag))
    return out


def owner_xml(tag, owner, indent):
    kind, record = owner
    return ["%s<%s version=\"2.0.0\">" % (indent, tag),
            "%s  <owner:type>%s</owner:type>" % (indent, OWNER_NAMES[kind]),
            "%s  <owner:id type=\"guid\">%s</owner:id>" % (indent, record["guid"]),
            "%s</%s>" % (indent, tag)]


def lot_slots(lot):
    slots = []
    if lot["invoice"] is not None:
        slots.append(("gncInvoice/invoice-guid", "guid", lot["invoice"]["guid"]))
    if lot["owner"] is not None:
        kind, record = lot["owner"]
        slots.append(("gncOwner/owner-type", "integer", OWNER_TYPES[kind]))
        slots.append(("gncOwner/owner-guid", "guid", record["guid"]))
    if lot["title"]:
        slots.append(("title", "string", lot["title"]))
    return slots


def write_xml(path):
    out = ['<?xml version="1.0" encoding="utf-8" ?>',
           "<!-- A small firm's book in GnuCash's XML format, written for these tests by",
           "     tools/gnucash-crosscheck/make_business_fixture.py. It is not one of GnuCash's",
           "     own files, and its firm, contacts and documents are invented. It holds",
           "     customers, a supplier, an employee and a job; tax tables, one with a fixed",
           "     amount and one with a hidden copy that differs; terms by days and by the next",
           "     month; invoices, a credit note, a bill, a supplier's credit and an expense",
           "     voucher, posted with and without gathering their splits; payments in part,",
           "     across two invoices, ahead and too much; a link between an invoice and a credit",
           "     note; an invoice in euros; a draft; costs to charge on; counters and the",
           "     firm's details. -->",
           "<gnc-v2"]
    spaces = ["gnc", "act", "book", "cd", "cmdty", "price", "slot", "split", "trn", "ts", "lot",
              "addr", "billterm", "bt-days", "bt-prox", "cust", "employee", "entry", "invoice",
              "job", "order", "owner", "taxtable", "tte", "vendor"]
    out += ['     xmlns:%s="http://www.gnucash.org/XML/%s"' % (s, s) for s in spaces]
    out[-1] += ">"
    out.append('<gnc:count-data cd:type="book">1</gnc:count-data>')
    out.append('<gnc:book version="2.0.0">')
    out.append('<book:id type="guid">%s</book:id>' % BOOK["guid"])
    book_slots = [("counter_formats/" + k, "string", v) for k, v in COUNTER_FORMATS.items()]
    book_slots += [("counters/" + k, "integer", v) for k, v in COUNTERS.items()]
    book_slots += [("options/Business/" + k, "string", v) for k, v in BUSINESS]
    book_slots += [("options/Business/" + k, "guid", v["guid"]) for k, v in DEFAULT_TABLES]
    out += slots_xml("book:slots", book_slots, "")
    for kind, n in [("commodity", len(COMMODITIES)), ("account", len(ACCOUNTS)),
                    ("transaction", len(TRANSACTIONS)), ("price", len(PRICES)),
                    ("gnc:GncBillTerm", len(TERMS)), ("gnc:GncCustomer", len(CUSTOMERS)),
                    ("gnc:GncEmployee", len(EMPLOYEES)), ("gnc:GncEntry", len(ENTRIES)),
                    ("gnc:GncInvoice", len(INVOICES)), ("gnc:GncJob", len(JOBS)),
                    ("gnc:GncOrder", len(ORDERS)), ("gnc:GncTaxTable", len(TAX_TABLES)),
                    ("gnc:GncVendor", len(VENDORS))]:
        out.append('<gnc:count-data cd:type="%s">%d</gnc:count-data>' % (kind, n))
    for c in COMMODITIES:
        out += ['<gnc:commodity version="2.0.0">',
                "  <cmdty:space>%s</cmdty:space>" % c["space"],
                "  <cmdty:id>%s</cmdty:id>" % c["id"],
                "  <cmdty:name>%s</cmdty:name>" % c["name"],
                "  <cmdty:fraction>%d</cmdty:fraction>" % c["fraction"],
                "</gnc:commodity>"]
    out.append('<gnc:pricedb version="1">')
    for p in PRICES:
        out += ["  <price>",
                '    <price:id type="guid">%s</price:id>' % p["guid"],
                cmdty("price:commodity", p["commodity"], "    "),
                cmdty("price:currency", p["currency"], "    "),
                "    <price:time><ts:date>%s</ts:date></price:time>" % stamp(p["date"]),
                "    <price:source>%s</price:source>" % p["source"],
                "    <price:value>%s</price:value>" % ratio(p["value"]),
                "  </price>"]
    out.append("</gnc:pricedb>")
    for a in ACCOUNTS:
        out += ['<gnc:account version="2.0.0">',
                "  <act:name>%s</act:name>" % x(a["name"]),
                '  <act:id type="guid">%s</act:id>' % a["guid"],
                "  <act:type>%s</act:type>" % a["type"],
                cmdty("act:commodity", a["commodity"], "  ")]
        if a["type"] != "ROOT":
            out.append("  <act:commodity-scu>%d</act:commodity-scu>" % a["commodity"]["fraction"])
        if a["placeholder"]:
            out += slots_xml("act:slots", [("placeholder", "string", "true")], "  ")
        if a["parent"] is not None:
            out.append('  <act:parent type="guid">%s</act:parent>' % a["parent"]["guid"])
        if a["lots"]:
            out.append("  <act:lots>")
            for lot in a["lots"]:
                out += ['    <gnc:lot version="2.0.0">',
                        '      <lot:id type="guid">%s</lot:id>' % lot["guid"]]
                out += slots_xml("lot:slots", lot_slots(lot), "      ")
                out.append("    </gnc:lot>")
            out.append("  </act:lots>")
        out.append("</gnc:account>")
    for t in TRANSACTIONS:
        out += ['<gnc:transaction version="2.0.0">',
                '  <trn:id type="guid">%s</trn:id>' % t["guid"],
                cmdty("trn:currency", t["currency"], "  ")]
        if t["num"]:
            out.append("  <trn:num>%s</trn:num>" % x(t["num"]))
        out += ["  <trn:date-posted><ts:date>%s</ts:date></trn:date-posted>" % stamp(t["date"]),
                "  <trn:date-entered><ts:date>%s</ts:date></trn:date-entered>"
                % stamp(t["date"], "15:00:00"),
                "  <trn:description>%s</trn:description>" % x(t["description"])]
        out += slots_xml("trn:slots", t["slots"], "  ")
        out.append("  <trn:splits>")
        for s in t["splits"]:
            unit = t["currency"]["fraction"]
            out += ["    <trn:split>",
                    '      <split:id type="guid">%s</split:id>' % s["guid"]]
            if s["memo"]:
                out.append("      <split:memo>%s</split:memo>" % x(s["memo"]))
            if s["action"]:
                out.append("      <split:action>%s</split:action>" % x(s["action"]))
            out += ["      <split:reconciled-state>n</split:reconciled-state>",
                    "      <split:value>%s</split:value>" % ratio(s["value"], unit),
                    "      <split:quantity>%s</split:quantity>"
                    % ratio(s["quantity"], s["account"]["commodity"]["fraction"]),
                    '      <split:account type="guid">%s</split:account>' % s["account"]["guid"]]
            if s["lot"] is not None:
                out.append('      <split:lot type="guid">%s</split:lot>' % s["lot"]["guid"])
            out.append("    </trn:split>")
        out += ["  </trn:splits>", "</gnc:transaction>"]
    for term in TERMS:
        out += ['<gnc:GncBillTerm version="2.0.0">',
                '  <billterm:guid type="guid">%s</billterm:guid>' % term["guid"],
                "  <billterm:name>%s</billterm:name>" % x(term["name"]),
                "  <billterm:desc>%s</billterm:desc>" % x(term["description"]),
                "  <billterm:refcount>%d</billterm:refcount>" % term["refcount"],
                "  <billterm:invisible>%d</billterm:invisible>" % term["invisible"]]
        if term["child"] is not None:
            out.append('  <billterm:child type="guid">%s</billterm:child>' % term["child"]["guid"])
        if term["parent"] is not None:
            out.append('  <billterm:parent type="guid">%s</billterm:parent>'
                       % term["parent"]["guid"])
        if term["kind"] == "days":
            out += ["  <billterm:days>",
                    "    <bt-days:due-days>%d</bt-days:due-days>" % term["due"],
                    "    <bt-days:disc-days>%d</bt-days:disc-days>" % term["disc_days"],
                    "    <bt-days:discount>%s</bt-days:discount>" % ratio(term["discount"]),
                    "  </billterm:days>"]
        else:
            out += ["  <billterm:proximo>",
                    "    <bt-prox:due-day>%d</bt-prox:due-day>" % term["due"],
                    "    <bt-prox:disc-day>%d</bt-prox:disc-day>" % term["disc_days"],
                    "    <bt-prox:discount>%s</bt-prox:discount>" % ratio(term["discount"]),
                    "    <bt-prox:cutoff-day>%d</bt-prox:cutoff-day>" % term["cutoff"],
                    "  </billterm:proximo>"]
        out.append("</gnc:GncBillTerm>")
    for table in TAX_TABLES:
        out += ['<gnc:GncTaxTable version="2.0.0">',
                '  <taxtable:guid type="guid">%s</taxtable:guid>' % table["guid"],
                "  <taxtable:name>%s</taxtable:name>" % x(table["name"]),
                "  <taxtable:refcount>%d</taxtable:refcount>" % table["refcount"],
                "  <taxtable:invisible>%d</taxtable:invisible>" % table["invisible"]]
        if table["child"] is not None:
            out.append('  <taxtable:child type="guid">%s</taxtable:child>'
                       % table["child"]["guid"])
        if table["parent"] is not None:
            out.append('  <taxtable:parent type="guid">%s</taxtable:parent>'
                       % table["parent"]["guid"])
        out.append("  <taxtable:entries>")
        for acc, kind, amount in table["lines"]:
            out += ["    <gnc:GncTaxTableEntry>",
                    '      <tte:acct type="guid">%s</tte:acct>' % acc["guid"],
                    "      <tte:amount>%s</tte:amount>" % ratio(amount, 100000),
                    "      <tte:type>%s</tte:type>" % kind,
                    "    </gnc:GncTaxTableEntry>"]
        out += ["  </taxtable:entries>", "</gnc:GncTaxTable>"]
    for c in CUSTOMERS:
        out += ['<gnc:GncCustomer version="2.0.0">',
                '  <cust:guid type="guid">%s</cust:guid>' % c["guid"],
                "  <cust:name>%s</cust:name>" % x(c["name"]),
                "  <cust:id>%s</cust:id>" % x(c["id"])]
        out += address_xml("cust:addr", c["addr"], "  ")
        out += address_xml("cust:shipaddr", c["shipaddr"], "  ")
        if c["notes"]:
            out.append("  <cust:notes>%s</cust:notes>" % x(c["notes"]))
        if c["terms"] is not None:
            out.append('  <cust:terms type="guid">%s</cust:terms>' % c["terms"]["guid"])
        out += ["  <cust:taxincluded>%s</cust:taxincluded>" % c["taxincluded"],
                "  <cust:active>%d</cust:active>" % c["active"],
                "  <cust:discount>%s</cust:discount>" % ratio(c["discount"]),
                "  <cust:credit>%s</cust:credit>" % ratio(c["credit"]),
                cmdty("cust:currency", c["currency"], "  "),
                "  <cust:use-tt>%d</cust:use-tt>" % c["use_tt"]]
        if c["taxtable"] is not None:
            out.append('  <cust:taxtable type="guid">%s</cust:taxtable>' % c["taxtable"]["guid"])
        out.append("</gnc:GncCustomer>")
    for e in EMPLOYEES:
        out += ['<gnc:GncEmployee version="2.0.0">',
                '  <employee:guid type="guid">%s</employee:guid>' % e["guid"],
                "  <employee:username>%s</employee:username>" % x(e["username"]),
                "  <employee:id>%s</employee:id>" % x(e["id"])]
        out += address_xml("employee:addr", e["addr"], "  ")
        out += ["  <employee:active>%d</employee:active>" % e["active"],
                "  <employee:workday>%s</employee:workday>" % ratio(e["workday"]),
                "  <employee:rate>%s</employee:rate>" % ratio(e["rate"]),
                cmdty("employee:currency", e["currency"], "  "),
                '  <employee:ccard type="guid">%s</employee:ccard>' % e["ccard"]["guid"],
                "</gnc:GncEmployee>"]
    for e in sorted(ENTRIES, key=lambda e: e["guid"]):
        out += ['<gnc:GncEntry version="2.0.0">',
                '  <entry:guid type="guid">%s</entry:guid>' % e["guid"],
                "  <entry:date><ts:date>%s</ts:date></entry:date>" % stamp(e["date"]),
                "  <entry:entered><ts:date>%s</ts:date></entry:entered>"
                % stamp(e["date"], "16:%02d:00" % (int(e["guid"][-2:], 16) % 60)),
                "  <entry:description>%s</entry:description>" % x(e["description"])]
        if e["action"]:
            out.append("  <entry:action>%s</entry:action>" % x(e["action"]))
        if e["notes"]:
            out.append("  <entry:notes>%s</entry:notes>" % x(e["notes"]))
        out.append("  <entry:qty>%s</entry:qty>" % ratio(e["qty"]))
        # GnuCash writes amounts that are not nought, and each side's choices only for the
        # side a document uses.
        if e["i_acct"] is not None:
            out.append('  <entry:i-acct type="guid">%s</entry:i-acct>' % e["i_acct"]["guid"])
        if e["i_price"]:
            out.append("  <entry:i-price>%s</entry:i-price>" % ratio(e["i_price"]))
        if e["i_discount"]:
            out.append("  <entry:i-discount>%s</entry:i-discount>" % ratio(e["i_discount"]))
        if e["invoice"] is not None:
            out += ['  <entry:invoice type="guid">%s</entry:invoice>' % e["invoice"]["guid"],
                    "  <entry:i-disc-type>%s</entry:i-disc-type>" % e["i_disc_type"],
                    "  <entry:i-disc-how>%s</entry:i-disc-how>" % e["i_disc_how"],
                    "  <entry:i-taxable>%d</entry:i-taxable>" % e["i_taxable"],
                    "  <entry:i-taxincluded>%d</entry:i-taxincluded>" % e["i_taxincluded"]]
        if e["i_taxtable"] is not None:
            out.append('  <entry:i-taxtable type="guid">%s</entry:i-taxtable>'
                       % e["i_taxtable"]["guid"])
        if e["b_acct"] is not None:
            out.append('  <entry:b-acct type="guid">%s</entry:b-acct>' % e["b_acct"]["guid"])
        if e["b_price"]:
            out.append("  <entry:b-price>%s</entry:b-price>" % ratio(e["b_price"]))
        if e["bill"] is not None:
            out += ['  <entry:bill type="guid">%s</entry:bill>' % e["bill"]["guid"],
                    "  <entry:billable>%d</entry:billable>" % e["billable"]]
            if e["billto"] is not None:
                out += owner_xml("entry:billto", e["billto"], "  ")
            out += ["  <entry:b-taxable>%d</entry:b-taxable>" % e["b_taxable"],
                    "  <entry:b-taxincluded>%d</entry:b-taxincluded>" % e["b_taxincluded"],
                    "  <entry:b-pay>%s</entry:b-pay>" % e["b_pay"]]
        if e["b_taxtable"] is not None:
            out.append('  <entry:b-taxtable type="guid">%s</entry:b-taxtable>'
                       % e["b_taxtable"]["guid"])
        out.append("</gnc:GncEntry>")
    for inv in INVOICES:
        out += ['<gnc:GncInvoice version="2.0.0">',
                '  <invoice:guid type="guid">%s</invoice:guid>' % inv["guid"],
                "  <invoice:id>%s</invoice:id>" % x(inv["id"])]
        out += owner_xml("invoice:owner", inv["owner"], "  ")
        out.append("  <invoice:opened><ts:date>%s</ts:date></invoice:opened>"
                   % stamp(inv["opened"]))
        if inv["posted"] is not None:
            out.append("  <invoice:posted><ts:date>%s</ts:date></invoice:posted>"
                       % stamp(inv["posted"]))
        if inv["terms"] is not None:
            out.append('  <invoice:terms type="guid">%s</invoice:terms>' % inv["terms"]["guid"])
        if inv["billing_id"]:
            out.append("  <invoice:billing_id>%s</invoice:billing_id>" % x(inv["billing_id"]))
        if inv["notes"]:
            out.append("  <invoice:notes>%s</invoice:notes>" % x(inv["notes"]))
        out.append("  <invoice:active>%d</invoice:active>" % inv["active"])
        if inv["txn"] is not None:
            out += ['  <invoice:posttxn type="guid">%s</invoice:posttxn>' % inv["txn"]["guid"],
                    '  <invoice:postlot type="guid">%s</invoice:postlot>' % inv["lot"]["guid"],
                    '  <invoice:postacc type="guid">%s</invoice:postacc>'
                    % inv["post_account"]["guid"]]
        out.append(cmdty("invoice:currency", inv["currency"], "  "))
        out += slots_xml("invoice:slots",
                         [("credit-note", "integer", int(inv["credit_note"]))], "  ")
        out.append("</gnc:GncInvoice>")
    for j in JOBS:
        out += ['<gnc:GncJob version="2.0.0">',
                '  <job:guid type="guid">%s</job:guid>' % j["guid"],
                "  <job:id>%s</job:id>" % x(j["id"]),
                "  <job:name>%s</job:name>" % x(j["name"]),
                "  <job:reference>%s</job:reference>" % x(j["reference"])]
        out += owner_xml("job:owner", j["owner"], "  ")
        out.append("  <job:active>%d</job:active>" % j["active"])
        out += slots_xml("job:slots", [("job-rate", "numeric", j["rate"])], "  ")
        out.append("</gnc:GncJob>")
    for o in ORDERS:
        out += ['<gnc:GncOrder version="2.0.0">',
                '  <order:guid type="guid">%s</order:guid>' % o["guid"],
                "  <order:id>%s</order:id>" % x(o["id"])]
        out += owner_xml("order:owner", o["owner"], "  ")
        out += ["  <order:opened><ts:date>%s</ts:date></order:opened>" % stamp(o["opened"]),
                "  <order:notes>%s</order:notes>" % x(o["notes"]),
                "  <order:reference>%s</order:reference>" % x(o["reference"]),
                "  <order:active>%d</order:active>" % o["active"],
                "</gnc:GncOrder>"]
    for v in VENDORS:
        out += ['<gnc:GncVendor version="2.0.0">',
                '  <vendor:guid type="guid">%s</vendor:guid>' % v["guid"],
                "  <vendor:name>%s</vendor:name>" % x(v["name"]),
                "  <vendor:id>%s</vendor:id>" % x(v["id"])]
        out += address_xml("vendor:addr", v["addr"], "  ")
        if v["notes"]:
            out.append("  <vendor:notes>%s</vendor:notes>" % x(v["notes"]))
        if v["terms"] is not None:
            out.append('  <vendor:terms type="guid">%s</vendor:terms>' % v["terms"]["guid"])
        out += ["  <vendor:taxincluded>%s</vendor:taxincluded>" % v["taxincluded"],
                "  <vendor:active>%d</vendor:active>" % v["active"],
                cmdty("vendor:currency", v["currency"], "  "),
                "  <vendor:use-tt>%d</vendor:use-tt>" % v["use_tt"]]
        if v["taxtable"] is not None:
            out.append('  <vendor:taxtable type="guid">%s</vendor:taxtable>'
                       % v["taxtable"]["guid"])
        out.append("</gnc:GncVendor>")
    out += ["</gnc:book>", "</gnc-v2>", ""]
    path.write_text("\n".join(out), encoding="utf-8", newline="\n")


# --- GnuCash's SQLite tables -------------------------------------------------------------------

def q(value):
    if value is None:
        return "NULL"
    if isinstance(value, bool):
        return "1" if value else "0"
    if isinstance(value, int):
        return str(value)
    return "'" + str(value).replace("'", "''") + "'"


def num_cols(value):
    value = F(value)
    return [value.numerator, value.denominator]


def ref(record):
    return None if record is None else record["guid"]


def addr_cols(addr):
    return [addr[k] for k in ("name", "addr1", "addr2", "addr3", "addr4", "phone", "fax",
                              "email")]


def owner_cols(owner):
    if owner is None:
        return [None, None]
    return [OWNER_TYPES[owner[0]], owner[1]["guid"]]


TAX_INCLUDED = {"YES": 1, "NO": 2, "USEGLOBAL": 3}

SCHEMA = """
CREATE TABLE versions (table_name text(50) PRIMARY KEY NOT NULL, table_version integer NOT NULL);
CREATE TABLE books (guid text(32) PRIMARY KEY NOT NULL, root_account_guid text(32) NOT NULL,
                    root_template_guid text(32) NOT NULL);
CREATE TABLE commodities (guid text(32) PRIMARY KEY NOT NULL, namespace text(2048) NOT NULL,
                          mnemonic text(2048) NOT NULL, fullname text(2048), cusip text(2048),
                          fraction integer NOT NULL, quote_flag integer NOT NULL,
                          quote_source text(2048), quote_tz text(2048));
CREATE TABLE accounts (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                       account_type text(2048) NOT NULL, commodity_guid text(32),
                       commodity_scu integer NOT NULL, non_std_scu integer NOT NULL,
                       parent_guid text(32), code text(2048), description text(2048),
                       hidden integer, placeholder integer);
CREATE TABLE transactions (guid text(32) PRIMARY KEY NOT NULL, currency_guid text(32) NOT NULL,
                           num text(2048) NOT NULL, post_date text(19), enter_date text(19),
                           description text(2048));
CREATE TABLE splits (guid text(32) PRIMARY KEY NOT NULL, tx_guid text(32) NOT NULL,
                     account_guid text(32) NOT NULL, memo text(2048) NOT NULL,
                     action text(2048) NOT NULL, reconcile_state text(1) NOT NULL,
                     reconcile_date text(19), value_num bigint NOT NULL,
                     value_denom bigint NOT NULL, quantity_num bigint NOT NULL,
                     quantity_denom bigint NOT NULL, lot_guid text(32));
CREATE TABLE slots (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, obj_guid text(32) NOT NULL,
                    name text(4096) NOT NULL, slot_type integer NOT NULL, int64_val bigint,
                    string_val text(4096), double_val float8, timespec_val text(19),
                    guid_val text(32), numeric_val_num bigint, numeric_val_denom bigint,
                    gdate_val text(8));
CREATE TABLE prices (guid text(32) PRIMARY KEY NOT NULL, commodity_guid text(32) NOT NULL,
                     currency_guid text(32) NOT NULL, date text(19) NOT NULL,
                     source text(2048), type text(2048), value_num bigint NOT NULL,
                     value_denom bigint NOT NULL);
CREATE TABLE lots (guid text(32) PRIMARY KEY NOT NULL, account_guid text(32),
                   is_closed integer NOT NULL);
CREATE TABLE billterms (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                        description text(2048) NOT NULL, refcount integer NOT NULL,
                        invisible integer NOT NULL, parent text(32), type text(2048) NOT NULL,
                        duedays integer, discountdays integer, discount_num bigint,
                        discount_denom bigint, cutoff integer);
CREATE TABLE taxtables (guid text(32) PRIMARY KEY NOT NULL, name text(50) NOT NULL,
                        refcount bigint NOT NULL, invisible integer NOT NULL,
                        parent text(32));
CREATE TABLE taxtable_entries (id integer PRIMARY KEY AUTOINCREMENT NOT NULL,
                               taxtable text(32) NOT NULL, account text(32) NOT NULL,
                               amount_num bigint NOT NULL, amount_denom bigint NOT NULL,
                               type integer NOT NULL);
CREATE TABLE customers (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                        id text(2048) NOT NULL, notes text(2048) NOT NULL,
                        active integer NOT NULL, discount_num bigint NOT NULL,
                        discount_denom bigint NOT NULL, credit_num bigint NOT NULL,
                        credit_denom bigint NOT NULL, currency text(32) NOT NULL,
                        tax_override integer NOT NULL, addr_name text(1024),
                        addr_addr1 text(1024), addr_addr2 text(1024), addr_addr3 text(1024),
                        addr_addr4 text(1024), addr_phone text(128), addr_fax text(128),
                        addr_email text(256), shipaddr_name text(1024),
                        shipaddr_addr1 text(1024), shipaddr_addr2 text(1024),
                        shipaddr_addr3 text(1024), shipaddr_addr4 text(1024),
                        shipaddr_phone text(128), shipaddr_fax text(128),
                        shipaddr_email text(256), terms text(32), tax_included integer,
                        taxtable text(32));
CREATE TABLE vendors (guid text(32) PRIMARY KEY NOT NULL, name text(2048) NOT NULL,
                      id text(2048) NOT NULL, notes text(2048) NOT NULL,
                      currency text(32) NOT NULL, active integer NOT NULL,
                      tax_override integer NOT NULL, addr_name text(1024),
                      addr_addr1 text(1024), addr_addr2 text(1024), addr_addr3 text(1024),
                      addr_addr4 text(1024), addr_phone text(128), addr_fax text(128),
                      addr_email text(256), terms text(32), tax_inc text(2048),
                      tax_table text(32));
CREATE TABLE employees (guid text(32) PRIMARY KEY NOT NULL, username text(2048) NOT NULL,
                        id text(2048) NOT NULL, language text(2048) NOT NULL,
                        acl text(2048) NOT NULL, active integer NOT NULL,
                        currency text(32) NOT NULL, ccard_guid text(32),
                        workday_num bigint NOT NULL, workday_denom bigint NOT NULL,
                        rate_num bigint NOT NULL, rate_denom bigint NOT NULL,
                        addr_name text(1024), addr_addr1 text(1024), addr_addr2 text(1024),
                        addr_addr3 text(1024), addr_addr4 text(1024), addr_phone text(128),
                        addr_fax text(128), addr_email text(256));
CREATE TABLE jobs (guid text(32) PRIMARY KEY NOT NULL, id text(2048) NOT NULL,
                   name text(2048) NOT NULL, reference text(2048) NOT NULL,
                   active integer NOT NULL, owner_type integer, owner_guid text(32));
CREATE TABLE invoices (guid text(32) PRIMARY KEY NOT NULL, id text(2048) NOT NULL,
                       date_opened text(19), date_posted text(19), notes text(2048) NOT NULL,
                       active integer NOT NULL, currency text(32) NOT NULL,
                       owner_type integer, owner_guid text(32), terms text(32),
                       billing_id text(2048), post_txn text(32), post_lot text(32),
                       post_acc text(32), billto_type integer, billto_guid text(32),
                       charge_amt_num bigint, charge_amt_denom bigint);
CREATE TABLE entries (guid text(32) PRIMARY KEY NOT NULL, date text(19) NOT NULL,
                      date_entered text(19), description text(2048), action text(2048),
                      notes text(2048), quantity_num bigint, quantity_denom bigint,
                      i_acct text(32), i_price_num bigint, i_price_denom bigint,
                      i_discount_num bigint, i_discount_denom bigint, invoice text(32),
                      i_disc_type text(2048), i_disc_how text(2048), i_taxable integer,
                      i_taxincluded integer, i_taxtable text(32), b_acct text(32),
                      b_price_num bigint, b_price_denom bigint, bill text(32),
                      b_taxable integer, b_taxincluded integer, b_taxtable text(32),
                      b_paytype integer, billable integer, billto_type integer,
                      billto_guid text(32), order_guid text(32));
CREATE TABLE orders (guid text(32) PRIMARY KEY NOT NULL, id text(2048) NOT NULL,
                     notes text(2048) NOT NULL, reference text(2048) NOT NULL,
                     active integer NOT NULL, date_opened text(19) NOT NULL,
                     date_closed text(19) NOT NULL, owner_type integer NOT NULL,
                     owner_guid text(32) NOT NULL);
"""

SLOT_TYPES = {"integer": 1, "numeric": 3, "string": 4, "guid": 5, "timespec": 6, "frame": 9,
              "gdate": 10}


def write_sql(path):
    rows = []

    def insert(table, values):
        rows.append("INSERT INTO %s VALUES (%s);" % (table, ", ".join(q(v) for v in values)))

    frames = [0]

    def slots(obj, entries):
        """Frames chain through guids of their own, and children carry the whole path."""
        made = {}
        for path, kind, value in entries:
            parts = path.split("/")
            parent = obj
            for i in range(1, len(parts)):
                prefix = "/".join(parts[:i])
                if prefix not in made:
                    frames[0] += 1
                    frame = guid("5f", frames[0])
                    rows.append("INSERT INTO slots (obj_guid, name, slot_type, guid_val) VALUES "
                                "(%s, %s, 9, %s);" % (q(parent), q(prefix), q(frame)))
                    made[prefix] = frame
                parent = made[prefix]
            column = {"integer": "int64_val", "string": "string_val", "guid": "guid_val",
                      "timespec": "timespec_val", "gdate": "gdate_val"}.get(kind)
            if kind == "numeric":
                n, d = num_cols(value)
                rows.append("INSERT INTO slots (obj_guid, name, slot_type, numeric_val_num, "
                            "numeric_val_denom) VALUES (%s, %s, 3, %d, %d);"
                            % (q(parent), q(path), n, d))
                continue
            if kind == "timespec":
                value = sql_time(value)
            elif kind == "gdate":
                value = value.strftime("%Y%m%d")
            rows.append("INSERT INTO slots (obj_guid, name, slot_type, %s) VALUES (%s, %s, %d, %s);"
                        % (column, q(parent), q(path), SLOT_TYPES[kind], q(value)))

    template_root = guid("a6", 255)
    insert("books", [BOOK["guid"], ROOT["guid"], template_root])
    book_slots = [("counter_formats/" + k, "string", v) for k, v in COUNTER_FORMATS.items()]
    book_slots += [("counters/" + k, "integer", v) for k, v in COUNTERS.items()]
    book_slots += [("options/Business/" + k, "string", v) for k, v in BUSINESS]
    book_slots += [("options/Business/" + k, "guid", v["guid"]) for k, v in DEFAULT_TABLES]
    slots(BOOK["guid"], book_slots)
    for c in COMMODITIES:
        insert("commodities", [c["guid"], c["space"], c["id"], c["name"], "", c["fraction"], 0,
                               None, None])
    for a in ACCOUNTS:
        insert("accounts", [a["guid"], a["name"], a["type"], a["commodity"]["guid"],
                            a["commodity"]["fraction"], 0, ref(a["parent"]), "", "", 0,
                            int(a["placeholder"])])
    insert("accounts", [template_root, "Template Root", "ROOT", None, 0, 0, None, "", "", 0, 0])
    for p in PRICES:
        insert("prices", [p["guid"], p["commodity"]["guid"], p["currency"]["guid"],
                          sql_time(p["date"]), p["source"], "transaction"]
               + num_cols(p["value"]))
    for a in ACCOUNTS:
        for lot in a["lots"]:
            insert("lots", [lot["guid"], a["guid"], int(balance(lot) == 0 and bool(lot["splits"]))])
            slots(lot["guid"], lot_slots(lot))
    for t in TRANSACTIONS:
        insert("transactions", [t["guid"], t["currency"]["guid"], t["num"], sql_time(t["date"]),
                                sql_time(t["date"], "15:00:00"), t["description"]])
        slots(t["guid"], t["slots"])
        for s in t["splits"]:
            insert("splits", [s["guid"], t["guid"], s["account"]["guid"], s["memo"], s["action"],
                              "n", None] + num_cols(s["value"]) + num_cols(s["quantity"])
                   + [ref(s["lot"])])
    for term in TERMS:
        kind = "GNC_TERM_TYPE_DAYS" if term["kind"] == "days" else "GNC_TERM_TYPE_PROXIMO"
        insert("billterms", [term["guid"], term["name"], term["description"], term["refcount"],
                             int(term["invisible"]), ref(term["parent"]), kind, term["due"],
                             term["disc_days"]] + num_cols(term["discount"]) + [term["cutoff"]])
    for table in TAX_TABLES:
        insert("taxtables", [table["guid"], table["name"], table["refcount"],
                             int(table["invisible"]), ref(table["parent"])])
        for acc, kind, amount in table["lines"]:
            rows.append("INSERT INTO taxtable_entries (taxtable, account, amount_num, "
                        "amount_denom, type) VALUES (%s, %s, %d, 100000, %d);"
                        % (q(table["guid"]), q(acc["guid"]), amount * 100000,
                           1 if kind == "VALUE" else 2))
    for c in CUSTOMERS:
        insert("customers", [c["guid"], c["name"], c["id"], c["notes"], int(c["active"])]
               + num_cols(c["discount"]) + num_cols(c["credit"])
               + [c["currency"]["guid"], int(c["use_tt"])] + addr_cols(c["addr"])
               + addr_cols(c["shipaddr"])
               + [ref(c["terms"]), TAX_INCLUDED[c["taxincluded"]], ref(c["taxtable"])])
    for v in VENDORS:
        insert("vendors", [v["guid"], v["name"], v["id"], v["notes"], v["currency"]["guid"],
                           int(v["active"]), int(v["use_tt"])] + addr_cols(v["addr"])
               + [ref(v["terms"]), v["taxincluded"], ref(v["taxtable"])])
    for e in EMPLOYEES:
        insert("employees", [e["guid"], e["username"], e["id"], e["language"], e["acl"],
                             int(e["active"]), e["currency"]["guid"], ref(e["ccard"])]
               + num_cols(e["workday"]) + num_cols(e["rate"]) + addr_cols(e["addr"]))
    for j in JOBS:
        insert("jobs", [j["guid"], j["id"], j["name"], j["reference"], int(j["active"])]
               + owner_cols(j["owner"]))
        slots(j["guid"], [("job-rate", "numeric", j["rate"])])
    for inv in INVOICES:
        insert("invoices", [inv["guid"], inv["id"], sql_time(inv["opened"]),
                            None if inv["posted"] is None else sql_time(inv["posted"]),
                            inv["notes"], int(inv["active"]), inv["currency"]["guid"]]
               + owner_cols(inv["owner"])
               + [ref(inv["terms"]), inv["billing_id"], ref(inv["txn"]), ref(inv["lot"]),
                  ref(inv["post_account"]) if inv["txn"] is not None else None, None, None, 0, 1])
        slots(inv["guid"], [("credit-note", "integer", int(inv["credit_note"]))])
    for e in ENTRIES:
        entered = sql_time(e["date"], "16:%02d:00" % (int(e["guid"][-2:], 16) % 60))
        insert("entries", [e["guid"], sql_time(e["date"]), entered, e["description"],
                           e["action"], e["notes"]] + num_cols(e["qty"])
               + [ref(e["i_acct"])] + num_cols(e["i_price"]) + num_cols(e["i_discount"])
               + [ref(e["invoice"]), e["i_disc_type"], e["i_disc_how"], int(e["i_taxable"]),
                  int(e["i_taxincluded"]), ref(e["i_taxtable"]), ref(e["b_acct"])]
               + num_cols(e["b_price"])
               + [ref(e["bill"]), int(e["b_taxable"]), int(e["b_taxincluded"]),
                  ref(e["b_taxtable"]), 2 if e["b_pay"] == "CARD" else 1, int(e["billable"])]
               + owner_cols(e["billto"]) + [None])
    for o in ORDERS:
        insert("orders", [o["guid"], o["id"], o["notes"], o["reference"], int(o["active"]),
                          sql_time(o["opened"]), "1970-01-01 00:00:00"] + owner_cols(o["owner"]))
    header = ["-- The business book of business.gnucash, as GnuCash's SQLite backend keeps it.",
              "-- Written by tools/gnucash-crosscheck/make_business_fixture.py: invented, not one",
              "-- of GnuCash's own files."]
    path.write_text("\n".join(header) + "\n" + SCHEMA.strip() + "\n\n" + "\n".join(rows) + "\n",
                    encoding="utf-8", newline="\n")


def report():
    print("Documents:")
    for inv in INVOICES:
        if inv["txn"] is None:
            print("  %-10s draft" % inv["id"])
            continue
        print("  %-10s %-12s net %9s  tax %7s  total %9s  due %s  posted split %s" % (
            inv["id"], TYPE_NAMES[(end_owner(inv["owner"])[0], inv["credit_note"])],
            money(inv["net"]), money(inv["tax"]), money(inv["total"]), inv["due"],
            money(inv["posted_split"]["value"])))
    print("Lots:")
    for a in ACCOUNTS:
        for lot in a["lots"]:
            print("  %s %-28s %-24s %9s  (%d splits)" % (
                lot["guid"][-4:], a["name"], lot["title"] or ("owner " + owner_name(lot["owner"])),
                money(balance(lot)), len(lot["splits"])))


def main():
    root = pathlib.Path(sys.argv[1])
    fixtures = root / "crates" / "books-import" / "tests" / "fixtures"
    write_xml(fixtures / "business.gnucash")
    write_sql(fixtures / "business-sqlite.sql")
    report()


if __name__ == "__main__":
    main()
