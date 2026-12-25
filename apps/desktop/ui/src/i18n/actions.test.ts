// Recorded actions in words, as the history, undo and redo name them.

import { describe, expect, it } from "vitest";
import { createI18n, describeAction, type Translate } from ".";

const i18n = createI18n();
const t: Translate = (id, values) => i18n._(id, values);

describe("actions in words", () => {
  it("count the dates entered because they fell due, one or several", () => {
    expect(describeAction(t, { command: "schedule.enter_due", detail: "1" })).toBe(
      "Enter 1 scheduled date that was due",
    );
    expect(describeAction(t, { command: "schedule.enter_due", detail: "3" })).toBe(
      "Enter 3 scheduled dates that were due",
    );
  });

  it("name the kind of document a keeping period is for, and count files removed", () => {
    expect(describeAction(t, { command: "retention.set", detail: "credit_note" })).toBe(
      "Change how long credit notes are kept",
    );
    expect(describeAction(t, { command: "document.remove_original", detail: "scan.pdf" })).toBe(
      "Remove “scan.pdf” for good",
    );
    expect(describeAction(t, { command: "document.remove_originals", detail: "1" })).toBe(
      "Remove 1 file for good",
    );
    expect(describeAction(t, { command: "document.remove_originals", detail: "4" })).toBe(
      "Remove 4 files for good",
    );
  });

  it("name the account that was changed, and how", () => {
    const told = (command: string) => describeAction(t, { command, detail: "Savings" });
    expect(told("account.edit")).toBe("Change account “Savings”");
    expect(told("account.move")).toBe("Move account “Savings”");
    expect(told("account.close")).toBe("Close account “Savings”");
    expect(told("account.reopen")).toBe("Reopen account “Savings”");
    expect(told("account.delete")).toBe("Delete account “Savings”");
  });

  it("name what a budget change was about", () => {
    expect(describeAction(t, { command: "budget.create", detail: "2027" })).toBe(
      "Add the budget “2027”",
    );
    expect(describeAction(t, { command: "budget.set", detail: "Expenses:Groceries" })).toBe(
      "Change the budget for Expenses:Groceries",
    );
  });
});
