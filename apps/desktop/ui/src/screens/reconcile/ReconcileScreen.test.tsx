// Reconciling an account as a person does it, with a stand-in for the engine. Its Checking
// account has one transaction reconciled, one cleared and one not, and an imported
// statement that closes at 1,500.00: right once the cleared and the uncleared are ticked.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";
import { expectWraps, loadStylesheets } from "../../test/styles";

async function openReconcile(fake = fakeEngine()) {
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Accounts" }));
  await user.click(await screen.findByRole("link", { name: "Checking" }));
  await user.click(await screen.findByRole("link", { name: "Reconcile" }));
  expect(
    await screen.findByRole("heading", { name: "Reconcile Checking", level: 1 }),
  ).toBeVisible();
  return { ...fake, user };
}

const rowFor = (description: string) => screen.findByRole("row", { name: new RegExp(description) });

describe("reconciling an account", () => {
  it("starts from the imported statement, with the cleared transactions ticked", async () => {
    await openReconcile();

    expect(screen.getByLabelText("Statement date")).toHaveValue("2026-11-18");
    expect(screen.getByLabelText("Closing balance")).toHaveValue("1500.00");
    expect(screen.getByText("From checking.ofx")).toBeVisible();
    expect(within(await rowFor("Opening deposit")).getByRole("checkbox")).toBeChecked();
    expect(within(await rowFor("Weekly shop")).getByRole("checkbox")).not.toBeChecked();
    // The reconciled dinner is not offered again.
    expect(screen.queryByRole("row", { name: /Dinner/ })).toBeNull();
    expect(screen.getByText("Out by 54.20")).toBeVisible();
    expect(screen.getByRole("button", { name: "Finish" })).toBeDisabled();
  });

  it("shows all that a transaction says, on as many lines as that takes", async () => {
    loadStylesheets();
    await openReconcile();

    const words = (await rowFor("Opening deposit")).querySelectorAll(".register-text");
    expect([...words].map((cell) => cell.textContent)).toEqual([
      "101",
      expect.stringMatching(/^Opening deposit/),
    ]);
    for (const cell of words) {
      expectWraps(cell);
    }
  });

  it("moves a screenful with Page Down and Page Up", async () => {
    const fake = fakeEngine();
    for (let at = 1; at <= 40; at++) {
      await fake.engine.dispatch({
        type: "postTransaction",
        date: "2026-11-15",
        description: `Stamp ${at}`,
        splits: [
          { account: "Assets:Checking", quantity: "-1.00" },
          { account: "Expenses:Groceries", quantity: "1.00" },
        ],
      });
    }
    const { user } = await openReconcile(fake);
    await user.click(await rowFor("Opening deposit"));
    const row = () => Number(document.activeElement?.getAttribute("aria-rowindex")) - 1;
    // Eighteen rows of 44 pixels fit in the list's 800.
    const first = row();
    await user.keyboard("{PageDown}");
    await waitFor(() => expect(row()).toBe(first + 17));
    await user.keyboard("{PageUp}");
    await waitFor(() => expect(row()).toBe(first));
  });

  it("ticks with a click or Space until it balances, then finishes", async () => {
    const { user, dispatched } = await openReconcile();

    await user.click(await rowFor("Weekly shop"));
    expect(await screen.findByText("Balanced")).toBeVisible();
    await user.keyboard(" ");
    expect(await screen.findByText("Out by 54.20")).toBeVisible();
    await user.keyboard(" ");
    expect(await screen.findByText("Balanced")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Finish" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "finishReconciliation",
        account: "Assets:Checking",
        statementDate: "2026-11-18",
        closing: "1500.00",
        splits: ["t1-a", "t2-b"],
        statement: "s1",
      }),
    );
    expect(await screen.findByText("Reconciled Checking to $1,500.00")).toBeVisible();
    expect(await screen.findByText("Everything is reconciled")).toBeVisible();
    const past = within(screen.getByRole("table", { name: /Reconciliations of this account/ }));
    expect(past.getByText("Adds up")).toBeVisible();
    expect(past.getByText("checking.ofx")).toBeVisible();
  });

  it("posts what still differs as an adjustment to an account chosen", async () => {
    const { user, dispatched } = await openReconcile();

    const closing = screen.getByLabelText("Closing balance");
    await user.clear(closing);
    await user.type(closing, "1,510.00");
    await user.click(await rowFor("Weekly shop"));
    expect(await screen.findByText("Out by 10.00")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Add an adjustment" }));
    const dialog = await screen.findByRole("dialog", { name: "Add an adjustment" });
    await user.selectOptions(
      within(dialog).getByRole("combobox", { name: "Post the difference to" }),
      "Expenses:Groceries",
    );
    await user.click(within(dialog).getByRole("button", { name: "Add and finish" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "finishReconciliation",
          closing: "1510.00",
          adjustment: { account: "Expenses:Groceries", description: "Balance adjustment" },
        }),
      ),
    );
  });

  it("keeps the ticks for later, and asks before leaving with ticks not kept", async () => {
    const { user, dispatched } = await openReconcile();

    await user.click(await rowFor("Weekly shop"));
    await user.click(screen.getByRole("link", { name: "Back to the register" }));
    const asking = await screen.findByRole("alertdialog", {
      name: "Leave without saving the ticks?",
    });
    await user.click(within(asking).getByRole("button", { name: "Stay" }));
    expect(screen.getByRole("heading", { name: "Reconcile Checking", level: 1 })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Save for later" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "saveReconciliation",
        account: "Assets:Checking",
        cleared: ["t1-a", "t2-b"],
        uncleared: [],
      }),
    );
    expect(await screen.findByText("Kept the ticks: 1 transaction changed")).toBeVisible();

    // With the ticks kept, leaving asks nothing.
    await user.click(screen.getByRole("link", { name: "Back to the register" }));
    expect(await screen.findByRole("heading", { name: "Checking", level: 1 })).toBeVisible();
  });

  it("reopens the latest reconciliation, after asking", async () => {
    const { user, dispatched } = await openReconcile();
    await user.click(await rowFor("Weekly shop"));
    await user.click(screen.getByRole("button", { name: "Finish" }));
    await screen.findByText("Everything is reconciled");

    await user.click(screen.getByRole("button", { name: "Reopen" }));
    const asking = await screen.findByRole("alertdialog", {
      name: /Reopen the reconciliation of/,
    });
    await user.click(within(asking).getByRole("button", { name: "Reopen" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "reopenReconciliation",
        id: "reconciliation-1",
      }),
    );
    expect(await rowFor("Weekly shop")).toBeVisible();
  });
});

describe("statements to reconcile against", () => {
  it("are offered in the inbox once all their lines are dealt with", async () => {
    const fake = fakeEngine();
    await fake.engine.dispatch({ type: "dismissLines", lines: ["l1", "l2", "l3", "l4"] });
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: /^Inbox/ }));

    expect(
      await screen.findByText(
        "Everything from checking.ofx is in the book. Reconcile Assets:Checking to its closing balance of $1,500.00?",
      ),
    ).toBeVisible();
    await user.click(screen.getByRole("link", { name: "Reconcile" }));
    expect(
      await screen.findByRole("heading", { name: "Reconcile Checking", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("From checking.ofx")).toBeVisible();
  });

  it("can be reconciled against from the statements tab", async () => {
    const user = userEvent.setup();
    render(<App engine={fakeEngine().engine} />);
    await user.click(await screen.findByRole("link", { name: /^Inbox/ }));
    await user.click(screen.getByRole("link", { name: "Statements" }));
    const statement = await screen.findByRole("row", { name: /checking\.ofx/ });
    await user.click(within(statement).getByRole("link", { name: "Reconcile to it" }));
    expect(
      await screen.findByRole("heading", { name: "Reconcile Checking", level: 1 }),
    ).toBeVisible();
  });
});
