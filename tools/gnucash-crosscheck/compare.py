"""Compares the importer's balances with the independent reading, book by book.

Usage: compare.py <books.exe> <samples folder> <work folder> <oracle.py>

The samples folder holds GnuCash books to import: for instance the test files and
examples in GnuCash's own source. Those are licensed under the GPL, so they are never
copied into this repository; fetch them where you run this. Books' own made-up fixtures,
such as crates/books-import/tests/fixtures/investments.gnucash, can go in beside them.

Beyond balances, it compares the prices and lots brought across with the counts the
reading expects, and each account's realized gains, as Books works them out from the lots,
with the gains GnuCash posted. A difference the import itself reported, as
`import.gains_differ`, is shown as reported rather than counted as a fault.

For business it compares how many contacts and documents came across, what each posted
document came to and what is still open on it, and what is open with each contact, from
`books open-items`. What is open may differ where the import said so, as
`import.lots_differ`; that too is shown as reported.
"""

import json
import os
import shutil
import subprocess
import sys
from fractions import Fraction

SIGN = {"asset": 1, "expense": 1, "liability": -1, "equity": -1, "income": -1}


def hyphenated(guid):
    guid = guid.strip().lower()
    return f"{guid[0:8]}-{guid[8:12]}-{guid[12:16]}-{guid[16:20]}-{guid[20:32]}"


def run(command):
    return subprocess.run(command, capture_output=True, text=True, encoding="utf-8")


def compare_business(books, target, report, expected):
    """How the business records compare: documents posted and alike, faults, and the
    differences the import reported itself."""
    problems = []
    reported = []
    for what, count in (("contacts", expected["contacts"]), ("invoices", len(expected["documents"]))):
        if report.get(what, 0) != count:
            problems.append(f"{count} {what} expected, {report.get(what, 0)} brought across")

    # Every item in an account for what is owed, settled or not, the way GnuCash signs it.
    answer = run([books, "--json", "open-items", target, "--settled"])
    ours = {}
    open_with = {}
    for item in json.loads(answer.stdout)["items"]:
        sign = SIGN[item["account"]["kind"]]
        still_open = sign * Fraction(item["open"])
        ours[(item["account"]["id"], item["transaction"])] = (
            item["invoice"],
            sign * Fraction(item["amount"]),
            still_open,
        )
        whose = (item["account"]["id"], item["contact"])
        open_with[whose] = open_with.get(whose, Fraction(0)) + still_open

    said = any(note["code"] == "import.lots_differ" for note in report["notes"])
    posted = [document for document in expected["documents"] if "transaction" in document]
    agree = 0
    for document in posted:
        name = f"document {document['id']}"
        key = (hyphenated(document["account"]), hyphenated(document["transaction"]))
        invoice, total, still_open = ours.get(key, (None, Fraction(0), Fraction(0)))
        if invoice != hyphenated(document["guid"]):
            problems.append(f"{name} is not what its transaction posts")
        elif total != Fraction(document["total"]):
            problems.append(f"{name}: comes to {total}, GnuCash posted {Fraction(document['total'])}")
        elif still_open != Fraction(document["open"]):
            line = f"{name}: {still_open} open, {Fraction(document['open'])} in GnuCash"
            (reported if said else problems).append(line)
        else:
            agree += 1
    for owed in expected["owed"]:
        whose = (hyphenated(owed["account"]), hyphenated(owed["contact"]))
        still_open = open_with.get(whose, Fraction(0))
        if still_open != Fraction(owed["open"]):
            line = (
                f"contact {owed['contact']}: {still_open} open, "
                f"{Fraction(owed['open'])} in GnuCash"
            )
            (reported if said else problems).append(line)
    return len(posted), agree, problems, reported


def main(books, samples, work, oracle):
    os.makedirs(work, exist_ok=True)
    env_dir = os.path.join(work, "settings")
    os.environ["BOOKS_CONFIG_DIR"] = env_dir
    totals = {
        "books": 0,
        "accounts": 0,
        "matched": 0,
        "mismatched": 0,
        "transactions": 0,
        "gains": 0,
        "gains_matched": 0,
        "gains_reported": 0,
        "documents": 0,
        "documents_matched": 0,
        "open_reported": 0,
    }
    for name in sorted(os.listdir(samples)):
        path = os.path.join(samples, name)
        expected = json.loads(run([sys.executable, "-I", oracle, path]).stdout)
        target = os.path.join(work, name + ".book")
        shutil.rmtree(target, ignore_errors=True)
        imported = run([books, "--json", "import", path, target])
        short = name.split("__")[-1]

        if expected["format"] != "gnc-v2":
            refused = json.loads(imported.stderr or "{}").get("error", {}).get("code")
            print(f"{short:42} root <{expected['format']}>: importer said {refused}")
            continue
        if imported.returncode != 0:
            print(f"{short:42} IMPORT FAILED: {imported.stderr.strip()}")
            totals["mismatched"] += 1
            continue

        report = json.loads(imported.stdout)
        ours = json.loads(run([books, "--json", "accounts", target]).stdout)["accounts"]
        by_id = {account["id"]: account for account in ours}
        problems = []
        matched = 0
        for guid, balance in expected["balances"].items():
            account = by_id.get(hyphenated(guid))
            if account is None:
                problems.append(f"account {guid} is missing")
                continue
            raw = Fraction(account["balance"]) * SIGN[account["kind"]]
            if raw == Fraction(balance):
                matched += 1
            else:
                problems.append(f"{account['path']}: ours {raw}, GnuCash {Fraction(balance)}")
        for code, amount in expected["imbalance"].items():
            account = next((a for a in ours if a["path"] == f"Imbalance-{code}"), None)
            raw = Fraction(account["balance"]) * SIGN[account["kind"]] if account else Fraction(0)
            if raw != Fraction(amount):
                problems.append(f"Imbalance-{code}: ours {raw}, GnuCash {Fraction(amount)}")

        for what in ("prices", "lots"):
            if report.get(what, 0) != expected.get(what, 0):
                problems.append(
                    f"{expected.get(what, 0)} {what} expected, {report.get(what, 0)} brought across"
                )

        # Realized gains: Books' worked out from the lots, against GnuCash's posted.
        reported = any(note["code"] == "import.gains_differ" for note in report["notes"])
        gains_line = ""
        if expected.get("gains"):
            sales = json.loads(run([books, "--json", "lots", target]).stdout)["sales"]
            worked = {}
            for sale in sales:
                if sale.get("gain") is not None:
                    key = sale["account"]["id"]
                    worked[key] = worked.get(key, Fraction(0)) + Fraction(sale["gain"])
            agree = 0
            for guid, posted in expected["gains"].items():
                ours = worked.get(hyphenated(guid), Fraction(0))
                totals["gains"] += 1
                if ours == Fraction(posted):
                    agree += 1
                    totals["gains_matched"] += 1
                    continue
                path = by_id.get(hyphenated(guid), {}).get("path", guid)
                line = f"gains in {path}: worked out {ours}, GnuCash posted {Fraction(posted)}"
                if reported:
                    totals["gains_reported"] += 1
                    print(f"    {line} (the import reported it)")
                else:
                    problems.append(line)
            gains_line = f", gains agree in {agree}/{len(expected['gains'])}"

        business_line = ""
        business = expected["business"]
        if business["contacts"] or business["documents"] or report.get("contacts", 0):
            posted, agree, faults, reported_open = compare_business(books, target, report, business)
            problems += faults
            for line in reported_open:
                print(f"    {line} (the import reported it)")
            totals["documents"] += posted
            totals["documents_matched"] += agree
            totals["open_reported"] += len(reported_open)
            business_line = (
                f", {report.get('contacts', 0)} contacts, "
                f"{agree}/{posted} posted documents agree"
            )

        set_aside = len(expected["set_aside"])
        accounted = report["transactions"] + set_aside
        if accounted != expected["transactions"]:
            problems.append(
                f"{expected['transactions']} transactions in the file, "
                f"{report['transactions']} imported and {set_aside} set aside"
            )

        totals["books"] += 1
        totals["accounts"] += len(expected["balances"])
        totals["matched"] += matched
        totals["mismatched"] += len(problems)
        totals["transactions"] += report["transactions"]
        status = "OK" if not problems else "DIFFERS"
        notes = ", ".join(f"{n['code'].split('.')[1]} {n['count']}" for n in report["notes"])
        print(
            f"{short:42} {status:7} {matched:4}/{len(expected['balances']):<4} accounts, "
            f"{report['transactions']:5} transactions, {set_aside} set aside, "
            f"{report.get('prices', 0)} prices, {report.get('lots', 0)} lots"
            f"{gains_line}{business_line}"
            + (f"  [{notes}]" if notes else "")
        )
        for problem in problems[:5]:
            print(f"    {problem}")
    print(
        f"\n{totals['books']} books, {totals['transactions']} transactions: "
        f"{totals['matched']} of {totals['accounts']} account balances identical, "
        f"{totals['mismatched']} differences"
    )
    if totals["gains"]:
        print(
            f"Realized gains: {totals['gains_matched']} of {totals['gains']} accounts agree with "
            f"GnuCash's posted gains; {totals['gains_reported']} differ as the import reported"
        )
    if totals["documents"]:
        print(
            f"Business: {totals['documents_matched']} of {totals['documents']} posted documents "
            f"come to what GnuCash posted, with as much still open; {totals['open_reported']} "
            f"differences as the import reported"
        )


if __name__ == "__main__":
    main(*sys.argv[1:5])
