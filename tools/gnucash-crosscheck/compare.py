"""Compares the importer's balances with the independent reading, book by book.

Usage: compare.py <books.exe> <samples folder> <work folder> <oracle.py>

The samples folder holds GnuCash books to import: for instance the test files and
examples in GnuCash's own source. Those are licensed under the GPL, so they are never
copied into this repository; fetch them where you run this.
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


def main(books, samples, work, oracle):
    os.makedirs(work, exist_ok=True)
    env_dir = os.path.join(work, "settings")
    os.environ["BOOKS_CONFIG_DIR"] = env_dir
    totals = {"books": 0, "accounts": 0, "matched": 0, "mismatched": 0, "transactions": 0}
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
            f"{report['transactions']:5} transactions, {set_aside} set aside"
            + (f"  [{notes}]" if notes else "")
        )
        for problem in problems[:5]:
            print(f"    {problem}")
    print(
        f"\n{totals['books']} books, {totals['transactions']} transactions: "
        f"{totals['matched']} of {totals['accounts']} account balances identical, "
        f"{totals['mismatched']} differences"
    )


if __name__ == "__main__":
    main(*sys.argv[1:5])
