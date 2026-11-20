"""Writes CORD v2's test receipts as pictures, each with a JSON file of what it says, for the
text recognition trial (crates/books-reader/examples/ocr-trial.rs).

CORD v2 (huggingface.co/datasets/naver-clova-ix/cord-v2, CC BY 4.0) is photographs of receipts
from shops in Indonesia, with the words of each annotated. Only part of each receipt is
annotated, the items and totals, so its files are marked partial: the trial counts the
annotated words found rather than a character error rate.

    python -I tools/trial/cord.py <test parquet file> <folder>

It needs pyarrow, and is run with -I so that nothing beside the downloaded file is imported.
"""

import json
import pathlib
import sys

import pyarrow.parquet as pq


def first(value):
    """CORD gives a field once as text, or several times as a list."""
    if isinstance(value, list):
        return value[0] if value else None
    return value


def main(parquet, folder):
    out = pathlib.Path(folder)
    out.mkdir(parents=True, exist_ok=True)
    table = pq.read_table(parquet)
    for index, row in enumerate(table.to_pylist()):
        data = row["image"]["bytes"]
        extension = "png" if data[:4] == b"\x89PNG" else "jpg"
        truth = json.loads(row["ground_truth"])

        # Words on one row of the receipt share a row id: each row is a line, read left to
        # right, and the rows run from the top down.
        rows = {}
        for line in truth["valid_line"]:
            for word in line["words"]:
                quad = word["quad"]
                middle = (quad["y1"] + quad["y3"]) / 2
                rows.setdefault(word["row_id"], []).append((quad["x1"], middle, word["text"]))
        ordered = sorted(rows.values(), key=lambda words: sum(w[1] for w in words) / len(words))
        lines = [" ".join(word[2] for word in sorted(words)) for words in ordered]

        total = first(truth["gt_parse"].get("total")) or {}
        name = f"cord-{index:03d}"
        (out / f"{name}.{extension}").write_bytes(data)
        said = {
            "lines": lines,
            "partial": True,
            "look": "cord",
            "locale": "id-ID",
            "kind": "receipt",
            "total_text": first(total.get("total_price")),
        }
        (out / f"{name}.json").write_text(
            json.dumps(said, ensure_ascii=False, indent=2), encoding="utf-8"
        )
    print(f"Wrote {table.num_rows} receipts to {out}.")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
