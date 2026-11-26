"""An independent reading of a GnuCash XML book, to check the importer against.

For every account it works out the balance GnuCash would show once it has loaded the
book, as an exact fraction. It shares no code with the Rust importer. It applies the two
corrections GnuCash itself makes on load:

  - in an account that holds the transaction's currency, a split's quantity is its value;
  - a transaction whose values do not sum to zero gets the difference in Imbalance-<cur>.

It prints JSON: balances by account guid, imbalance totals by currency, and the
transactions it found that the importer is expected to set aside (an account missing from
the file, or an amount no number of decimal places can write exactly).

For investments it also counts the prices the importer should keep (one a day from each
kind of source for each commodity and currency, above nought and in a currency), the lots
that hold a split, and the gains GnuCash posted: the value of each split that names, in its
`gains-source` slot, the sale it is the gain of, added up by account.
"""

import gzip
import json
import sys
from fractions import Fraction

import xml.etree.ElementTree as ET

NS = "http://www.gnucash.org/XML/"


def q(prefix, local):
    return "{" + NS + prefix + "}" + local


def text(element, prefix, local):
    found = element.find(q(prefix, local))
    return (found.text or "") if found is not None else ""


CURRENCY_SPACES = {"CURRENCY", "ISO4217", "GNC_LEGACY_CURRENCIES"}


def commodity(element, prefix, local):
    found = element.find(q(prefix, local))
    if found is None:
        return None
    space = text(found, "cmdty", "space").strip()
    # GnuCash reads every name its currency namespace has had as the same namespace.
    if space in CURRENCY_SPACES:
        space = "CURRENCY"
    return (space, text(found, "cmdty", "id").strip())


def fraction(value):
    num, den = value.strip().split("/")
    return Fraction(int(num), int(den))


# What kind of source each price came from, as the importer keeps them apart: fetched by
# Finance::Quote, typed in the price editor, or else recorded by GnuCash from a transaction.
SOURCE_KIND = {
    "Finance::Quote": "fetched",
    "user:price-editor": "typed",
    "user:price": "typed",
}


def slot(element, prefix, key):
    """The text of a slot, by its key, among an element's slots; empty if it has none."""
    slots = element.find(q(prefix, "slots"))
    for entry in (slots if slots is not None else []):
        if text(entry, "slot", "key").strip() == key:
            value = entry.find(q("slot", "value"))
            return (value.text or "").strip() if value is not None else ""
    return ""


def kept_prices(container):
    """How many prices the importer should keep: one a day from each kind of source."""
    pricedb = container.find(q("gnc", "pricedb"))
    kept = set()
    for price in (pricedb.findall("price") if pricedb is not None else []):
        subject = commodity(price, "price", "commodity")
        currency = commodity(price, "price", "currency")
        time = price.find(q("price", "time"))
        date = text(time, "ts", "date").strip()[:10] if time is not None else ""
        try:
            value = fraction(text(price, "price", "value"))
        except (ValueError, ZeroDivisionError):
            continue
        if not date or subject is None or currency is None or subject == currency:
            continue
        if currency[0] != "CURRENCY" or value <= 0:
            continue
        source = SOURCE_KIND.get(text(price, "price", "source").strip(), "gnucash")
        kept.add((subject, currency, date, source))
    return len(kept)


def terminating(value):
    den = value.denominator
    for prime in (2, 5):
        while den % prime == 0:
            den //= prime
    return den == 1


def main(path):
    with open(path, "rb") as handle:
        data = handle.read()
    if data[:2] == b"\x1f\x8b":
        data = gzip.decompress(data)
    root = ET.fromstring(data)
    if root.tag != "gnc-v2":
        print(json.dumps({"format": root.tag}))
        return

    book = root.find(q("gnc", "book"))
    container = book if book is not None else root
    # Template transactions live inside their own element and are not read here.
    accounts = {}
    for account in container.findall(q("gnc", "account")):
        guid = text(account, "act", "id").strip()
        accounts[guid] = {
            "type": text(account, "act", "type").strip(),
            "commodity": commodity(account, "act", "commodity"),
        }

    lots = set()
    for account in container.findall(q("gnc", "account")):
        found = account.find(q("act", "lots"))
        for lot in (found if found is not None else []):
            lots.add(text(lot, "lot", "id").strip())

    balances = {guid: Fraction(0) for guid, info in accounts.items() if info["type"] != "ROOT"}
    imbalance = {}
    set_aside = []
    count = 0
    lots_used = set()
    gains = {}
    for transaction in container.findall(q("gnc", "transaction")):
        count += 1
        description = text(transaction, "trn", "description")
        currency = commodity(transaction, "trn", "currency")
        splits = []
        problem = None
        in_lots = []
        posted = []
        splits_element = transaction.find(q("trn", "splits"))
        for split in (splits_element if splits_element is not None else []):
            account = text(split, "split", "account").strip()
            value = fraction(text(split, "split", "value"))
            quantity = fraction(text(split, "split", "quantity"))
            lot = text(split, "split", "lot").strip()
            if lot:
                in_lots.append(lot)
            if slot(split, "split", "gains-source"):
                posted.append((account, value))
            if account not in balances:
                problem = "unknown account"
            elif not terminating(value) or not terminating(quantity):
                problem = "inexact amount"
            else:
                if accounts[account]["commodity"] == currency:
                    quantity = value
                splits.append((account, value, quantity))
        if problem is None and not splits:
            problem = "no splits"
        if problem:
            set_aside.append({"description": description, "reason": problem})
            continue
        for account, value, quantity in splits:
            balances[account] += quantity
        lots_used.update(lot for lot in in_lots if lot in lots)
        for account, value in posted:
            gains[account] = gains.get(account, Fraction(0)) + value
        total = sum(value for _, value, _ in splits)
        if total != 0:
            code = currency[1]
            imbalance[code] = imbalance.get(code, Fraction(0)) - total

    print(json.dumps({
        "format": "gnc-v2",
        "transactions": count,
        "balances": {guid: f"{value.numerator}/{value.denominator}" for guid, value in balances.items()},
        "imbalance": {code: f"{value.numerator}/{value.denominator}" for code, value in imbalance.items()},
        "set_aside": set_aside,
        "prices": kept_prices(container),
        "lots": len(lots_used),
        "gains": {guid: f"{value.numerator}/{value.denominator}" for guid, value in gains.items()},
    }))


if __name__ == "__main__":
    main(sys.argv[1])
