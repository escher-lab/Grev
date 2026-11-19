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

  it("name what a budget change was about", () => {
    expect(describeAction(t, { command: "budget.create", detail: "2027" })).toBe(
      "Add the budget “2027”",
    );
    expect(describeAction(t, { command: "budget.set", detail: "Expenses:Groceries" })).toBe(
      "Change the budget for Expenses:Groceries",
    );
  });
});
