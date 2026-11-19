// Budgets as a person meets them, with a stand-in for the engine: a budget for 2026 by the
// month, planning 400.00 of groceries and 3,850.00 of pay, seen in November, when 420.50
// went on groceries, 23.10 on dining out, and the pay came in.

import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openBudgets(fake = fakeEngine()) {
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Budgets" }));
  expect(await screen.findByRole("heading", { name: "Budgets", level: 1 })).toBeVisible();
  return { ...fake, user };
}

/** The table for a span, such as November 2026. */
const tableFor = (span: string) =>
  screen.findByRole("table", { name: `What is planned and what happened in ${span}, by account` });

async function rowOf(span: string, account: string) {
  const table = within(await tableFor(span));
  return within(table.getByRole("row", { name: new RegExp(`^${account}`) }));
}

describe("budgets", () => {
  it("set what is planned against what happened, each standing in words", async () => {
    await openBudgets();

    expect((await rowOf("November 2026", "Groceries")).getByText("Over by 20.50")).toBeVisible();
    expect((await rowOf("November 2026", "Salary")).getByText("Reached")).toBeVisible();
    expect((await rowOf("November 2026", "Dining out")).getByText("Not planned")).toBeVisible();
    // 400.00 planned for spending, 443.60 spent.
    expect(screen.getByText("of $400.00 planned")).toBeVisible();
    expect(screen.getByText("More has been spent than planned")).toBeVisible();
  });

  it("move to the month before, and to the whole year", async () => {
    const { user } = await openBudgets();

    await user.click(await screen.findByRole("button", { name: "Previous month" }));
    expect((await rowOf("October 2026", "Groceries")).getByText("On track")).toBeVisible();
    expect(within(await tableFor("October 2026")).queryByRole("row", { name: /^Dining out/ })).toBe(
      null,
    );

    await user.click(screen.getByRole("button", { name: "Year" }));
    expect(screen.getByRole("button", { name: "Year" })).toHaveAttribute("aria-pressed", "true");
    expect((await rowOf("2026", "Salary")).getByText("38,500.00 to come")).toBeVisible();
    expect((await rowOf("2026", "Groceries")).getByText("On track")).toBeVisible();
  });

  it("plan an account, the same each month", async () => {
    const { user, dispatched } = await openBudgets();

    await user.click(await screen.findByRole("button", { name: "Plan an account" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Plan an account" }));
    await user.selectOptions(
      drawer.getByRole("combobox", { name: "Account" }),
      "Expenses:Dining out",
    );
    await user.type(drawer.getByRole("textbox", { name: "Each month" }), "50");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "setBudgetAmounts",
        budget: "budget-1",
        account: "Expenses:Dining out",
        amounts: Array(12).fill("50.00"),
      }),
    );
    expect(await screen.findByText("Saved the plan for Expenses:Dining out")).toBeVisible();
    expect((await rowOf("November 2026", "Dining out")).getByText("On track")).toBeVisible();
  });

  it("change one month of a plan", async () => {
    const { user, dispatched } = await openBudgets();

    await user.click(
      await screen.findByRole("button", { name: "Change the plan for Expenses:Groceries" }),
    );
    const drawer = within(
      await screen.findByRole("dialog", { name: "Plan for Expenses:Groceries" }),
    );
    expect(drawer.getByRole("textbox", { name: "Each month" })).toHaveValue("400.00");
    await user.click(drawer.getByRole("button", { name: "Month by month" }));
    const december = drawer.getByRole("textbox", { name: "Amount for December 2026" });
    expect(december).toHaveValue("400.00");
    await user.clear(december);
    await user.type(december, "600");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "setBudgetAmounts",
        budget: "budget-1",
        account: "Expenses:Groceries",
        amounts: [...Array(11).fill("400.00"), "600.00"],
      }),
    );
  });

  it("take an account out of the budget", async () => {
    const { user, dispatched } = await openBudgets();

    await user.click(
      await screen.findByRole("button", { name: "Change the plan for Expenses:Groceries" }),
    );
    const drawer = within(
      await screen.findByRole("dialog", { name: "Plan for Expenses:Groceries" }),
    );
    await user.click(drawer.getByRole("button", { name: "Take it out of the budget" }));

    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "setBudgetAmounts",
        budget: "budget-1",
        account: "Expenses:Groceries",
        amounts: [],
      }),
    );
    expect(await screen.findByText("Took Expenses:Groceries out of the budget")).toBeVisible();
    // Money was still spent on it, so it stays, as not planned.
    expect((await rowOf("November 2026", "Groceries")).getByText("Not planned")).toBeVisible();
  });

  it("make a new budget from the twelve months before", async () => {
    const { user, dispatched } = await openBudgets(fakeEngine({ budgets: false }));

    expect(await screen.findByText("No budgets yet")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "New budget" }));
    const drawer = within(await screen.findByRole("dialog", { name: "New budget" }));
    const name = drawer.getByRole("textbox", { name: "Name" });
    await user.clear(name);
    await user.type(name, "Next year");
    fireEvent.change(drawer.getByLabelText("First month"), { target: { value: "2027-01" } });
    expect(
      drawer.getByRole("checkbox", { name: /Start from the twelve months before/ }),
    ).toBeChecked();
    await user.click(drawer.getByRole("button", { name: "Save budget" }));

    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "createBudget",
        name: "Next year",
        period: "month",
        startsOn: "2027-01",
        periods: 12,
        fromLastYear: true,
      }),
    );
    expect(await screen.findByText("Saved the budget “Next year”")).toBeVisible();
    expect((await rowOf("January 2027", "Salary")).getByText("3,850.00 to come")).toBeVisible();
  });

  it("rename a budget, and delete it", async () => {
    const { user, dispatched } = await openBudgets();

    await user.click(await screen.findByRole("button", { name: "Change budget" }));
    let drawer = within(await screen.findByRole("dialog", { name: "Change budget" }));
    expect(drawer.getByRole("combobox", { name: "Each period is" })).toBeDisabled();
    const name = drawer.getByRole("textbox", { name: "Name" });
    expect(name).toHaveValue("2026");
    await user.clear(name);
    await user.type(name, "Household 2026");
    await user.click(drawer.getByRole("button", { name: "Save budget" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "editBudget",
        id: "budget-1",
        budget: {
          name: "Household 2026",
          period: "month",
          startsOn: "2026-01",
          periods: 12,
          fromLastYear: false,
        },
      }),
    );

    await user.click(await screen.findByRole("button", { name: "Change budget" }));
    drawer = within(await screen.findByRole("dialog", { name: "Change budget" }));
    await user.click(drawer.getByRole("button", { name: "Delete budget" }));
    const asking = await screen.findByRole("alertdialog", { name: "Delete this budget?" });
    await user.click(within(asking).getByRole("button", { name: "Delete budget" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "deleteBudget", id: "budget-1" }),
    );
    expect(await screen.findByText("No budgets yet")).toBeVisible();
  });
});
