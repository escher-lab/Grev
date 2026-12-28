// Every way that keeping, copying, moving, opening and taking out a book can fail has words of its
// own, whatever got in the way. The codes and the reasons are read from the engine, so that a new one without words
// fails here.

import { describe, expect, it } from "vitest";
import appErrors from "../../../../../crates/grev-app/src/error.rs?raw";
import storeErrors from "../../../../../crates/grev-store/src/error.rs?raw";
import { EngineError } from "../engine";
import { createI18n, describeError, type Translate } from ".";

const i18n = createI18n();
const t: Translate = (id, values) => i18n._(id, values);

const failure = (code: string, details: Record<string, string> = {}) =>
  describeError(t, new EngineError({ code, message: "For logs", details }));

const codes = [storeErrors, appErrors].flatMap((source) =>
  Array.from(
    source.matchAll(/=>\s*"((?:backup|book|check|export|move|place|settings|store)\.[a-z_]+)"/g),
    (found) => found[1] ?? "",
  ),
);
/** Faults of the program itself. Nobody can do anything about them, so the log's words will do. */
const INSIDE = ["store.unknown_table", "store.not_found"];

/** What can get in the way of a file. */
const reasons = Array.from(storeErrors.matchAll(/=>\s*"([a-z_]+)"/g), (found) => found[1] ?? "");

const FOLDER = "C:\\Books\\Household";

describe("failures to keep a book, in words", () => {
  it("are read from the engine", () => {
    expect(codes).toEqual(
      expect.arrayContaining([
        "store.io",
        "book.in_use",
        "backup.place",
        "settings.not_kept",
        "place.network",
        "move.failed",
        "export.failed",
      ]),
    );
    expect(new Set(reasons)).toEqual(
      new Set(["full", "denied", "damaged", "in_use", "missing", "in_cloud", "other"]),
    );
  });

  it.each(codes.filter((code) => !INSIDE.includes(code)))("%s", (code) => {
    for (const reason of [...reasons, "inside", "here"]) {
      const words = failure(code, {
        folder: FOLDER,
        file: `${FOLDER}\\book.db`,
        name: "copy",
        reason,
        why: "Access is denied.",
        found: "21",
        supported: "20",
        chart: "household",
        code: "XYZ",
      });
      expect(words).not.toMatch(/For logs|[{}#]|undefined/);
      expect(words).toMatch(/^[\dA-Z“].*\.$/);
    }
  });

  it("say what got in the way", () => {
    expect(failure("backup.failed", { folder: FOLDER, reason: "full" })).toBe(
      "No copy of the book could be made in C:\\Books\\Household: the disk is full.",
    );
    expect(failure("backup.place", { folder: "E:\\Copies", reason: "missing" })).toBe(
      "E:\\Copies is not there.",
    );
    expect(failure("store.io", { file: `${FOLDER}\\book.db`, reason: "denied" })).toBe(
      "Grev is not allowed to use C:\\Books\\Household\\book.db.",
    );
    expect(failure("move.failed", { folder: "D:\\Accounts", reason: "full" })).toBe(
      "There is not enough room in D:\\Accounts. The book is where it was.",
    );
    // A book in use is told without its folder where the engine did not know it.
    expect(failure("book.in_use")).toBe(
      "Another program has this book open. Close it there, then try again.",
    );
  });
});
