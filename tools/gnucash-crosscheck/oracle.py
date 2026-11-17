"""An independent reading of a GnuCash XML book, to check the importer against.

For every account it works out the balance GnuCash would show once it has loaded the
book, as an exact fraction. It shares no code with the Rust importer. It applies the two
corrections GnuCash itself makes on load:

  - in an account that holds the transaction's currency, a split's quantity is its value;
  - a transaction whose values do not sum to zero gets the difference in Imbalance-<cur>.

It prints JSON: balances by account guid, imbalance totals by currency, and the
transactions it found that the importer is expected to set aside (an account missing from
the file, or an amount no number of decimal places can write exactly).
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

    balances = {guid: Fraction(0) for guid, info in accounts.items() if info["type"] != "ROOT"}
    imbalance = {}
    set_aside = []
    count = 0
    for transaction in container.findall(q("gnc", "transaction")):
        count += 1
        description = text(transaction, "trn", "description")
        currency = commodity(transaction, "trn", "currency")
        splits = []
        problem = None
        splits_element = transaction.find(q("trn", "splits"))
        for split in (splits_element if splits_element is not None else []):
            account = text(split, "split", "account").strip()
            value = fraction(text(split, "split", "value"))
            quantity = fraction(text(split, "split", "quantity"))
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
    }))


if __name__ == "__main__":
    main(sys.argv[1])
