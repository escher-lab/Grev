// What an import report says, in words: every note reads for one thing and for several.
// And every way an import can fail has words of its own.

import { describe, expect, it } from "vitest";
import appErrors from "../../../../../crates/books-app/src/error.rs?raw";
import importErrors from "../../../../../crates/books-import/src/error.rs?raw";
import { EngineError } from "../engine";
import { createI18n, describeError, type MessageId, type Translate } from ".";
import { english, isMessageId } from "./en";

const i18n = createI18n();
const t: Translate = (id, values) => i18n._(id, values);

const notes = Object.keys(english).filter((id) => id.startsWith("import.note.")) as MessageId[];

// The engine's codes for a failed import, read from where it gives them, so that a new one
// without words fails here.
const failures = [importErrors, appErrors].flatMap((source) =>
  Array.from(source.matchAll(/=>\s*"(import\.[a-z_]+)"/g), (found) => found[1] ?? ""),
);

describe("import failures in words", () => {
  it("are read from the engine", () => {
    expect(failures).toEqual(
      expect.arrayContaining([
        "import.io",
        "import.not_gnucash",
        "import.database",
        "import.no_currency",
        "import.balance_mismatch",
      ]),
    );
  });

  it.each(failures)("%s has words", (code) => {
    expect(isMessageId(`error.${code}`)).toBe(true);
    const words = describeError(t, new EngineError({ code, message: code, details: {} }));
    expect(words).not.toBe(code);
    expect(words).not.toMatch(/[{}#]|undefined/);
  });

  it("say what to do when a file or a database cannot be read", () => {
    const told = (code: string) =>
      describeError(t, new EngineError({ code, message: code, details: {} }));
    expect(told("import.io")).toBe(
      "That file could not be read. Check that it is still there, then try again.",
    );
    expect(told("import.database")).toBe(
      "That GnuCash database could not be read. If GnuCash opens it, save a copy as XML there " +
        "and import that.",
    );
    expect(told("import.no_currency")).toBe(
      "That GnuCash book holds no currency to keep the books in.",
    );
  });
});

describe("import notes in words", () => {
  it.each(notes)("%s counts one and several", (id) => {
    for (const count of [1, 3]) {
      const words = t(id, { count });
      expect(words).toMatch(new RegExp(`(^|\\D)${count}(\\D|$)`));
      expect(words).not.toMatch(/[{}#]|undefined/);
    }
    expect(t(id, { count: 1 })).not.toBe(t(id, { count: 3 }).replace("3", "1"));
  });

  it("say what became of GnuCash's business records", () => {
    expect(t("import.note.orders", { count: 1 })).toBe(
      "1 order, not brought across: Books has no orders",
    );
    expect(t("import.note.invoices_left_out", { count: 1 })).toBe(
      "1 document or line not brought across: the file does not say whose it is",
    );
    expect(t("import.note.invoices_left_out", { count: 2 })).toBe(
      "2 documents or lines not brought across: the file does not say whose they are",
    );
    expect(t("import.note.invoices_unposted", { count: 1 })).toBe(
      "1 posted document brought across as a draft; the accounts hold what was posted",
    );
    expect(t("import.note.tax_tables_changed", { count: 2 })).toBe(
      "2 earlier versions of tax tables, which have since changed; documents keep the tax they were charged",
    );
    expect(t("import.note.allocation_capped", { count: 1 })).toBe(
      "1 settlement that could not be made in full; what is left stays open",
    );
  });

  it("count what came across for the Business screen", () => {
    expect(t("import.contacts", { count: 1 })).toBe(
      "1 contact came across, for the Business screen.",
    );
    expect(t("import.invoices", { count: 1 })).toBe(
      "1 invoice, bill or other business document came across, with what is still open on it.",
    );
    expect(t("import.invoices", { count: 1200 })).toBe(
      "1,200 invoices, bills and other business documents came across, with what is still open on each.",
    );
  });
});
