// The inbox as a person meets it, with a stand-in for the engine: its waiting lines, the
// import drawer, the statements and the rules.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";
import { CSV_LAYOUT } from "../../test/fakeInbox";

async function openInbox() {
  const fake = fakeEngine();
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: /^Inbox/ }));
  expect(await screen.findByRole("heading", { name: "Inbox", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const rowFor = (payee: string) => screen.findByRole("row", { name: new RegExp(payee) });

async function openImport(user: ReturnType<typeof userEvent.setup>, fileName: string) {
  await user.click(screen.getByRole("button", { name: "Import a statement" }));
  const drawer = await screen.findByRole("dialog", { name: "Import a statement" });
  const input = drawer.querySelector<HTMLInputElement>('input[type="file"]');
  if (!input) {
    throw new Error("The drawer has no file field.");
  }
  await user.upload(input, new File(["statement"], fileName));
  return drawer;
}

describe("the inbox", () => {
  it("says in the bar how many lines wait", async () => {
    render(<App engine={fakeEngine().engine} />);
    expect(await screen.findByRole("link", { name: /^Inbox.*4 lines waiting/ })).toBeVisible();
  });

  it("lists each line with how sure it is, and enters the ready ones", async () => {
    const { user, dispatched } = await openInbox();

    const grocer = await rowFor("CORNER GROCER");
    expect(within(grocer).getByText("Ready")).toBeVisible();
    expect(within(grocer).getByText("Expenses:Groceries")).toBeVisible();
    expect(within(await rowFor("Bistro Nord")).getByText("Check")).toBeVisible();
    expect(within(await rowFor("ACME PAYROLL")).getByText("Choose")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Enter 2 ready lines" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "enterLines", lines: [], ready: true }),
    );
    expect(await screen.findByText("Entered 2 lines")).toBeVisible();
    await waitFor(() => expect(screen.queryByRole("row", { name: /CORNER GROCER/ })).toBeNull());
    expect(await rowFor("Bistro Nord")).toBeVisible();
  });

  it("puts a line aside with D, and puts it back from the lines put aside", async () => {
    const { user, dispatched } = await openInbox();

    await user.click(await rowFor("Bistro Nord"));
    await user.keyboard("d");
    await waitFor(() => expect(dispatched).toContainEqual({ type: "dismissLines", lines: ["l3"] }));
    expect(await screen.findByText("Put aside 1 line")).toBeVisible();
    await waitFor(() => expect(screen.queryByRole("row", { name: /Bistro Nord/ })).toBeNull());

    await user.click(screen.getByRole("button", { name: "Put aside" }));
    const aside = await rowFor("Bistro Nord");
    await user.click(within(aside).getByRole("button", { name: "Put back" }));
    await waitFor(() => expect(dispatched).toContainEqual({ type: "restoreLines", lines: ["l3"] }));
  });

  it("chooses the account for a line with A", async () => {
    const { user, dispatched } = await openInbox();

    await user.click(await rowFor("ACME PAYROLL"));
    await user.keyboard("a");
    const field = await screen.findByRole("combobox", {
      name: "Account for the line from ACME PAYROLL",
    });
    await user.type(field, "cash");
    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "chooseForLine",
        line: "l4",
        account: "Assets:Cash",
      }),
    );
    expect(await screen.findByText("Chose Assets:Cash for “ACME PAYROLL”")).toBeVisible();
  });

  it("makes a rule from a line with R, counting what it would match", async () => {
    const { user, dispatched } = await openInbox();

    await user.click(await rowFor("CORNER GROCER"));
    await user.keyboard("r");
    const drawer = await screen.findByRole("dialog", { name: "New rule" });
    expect(within(drawer).getByRole("textbox", { name: "When a line has" })).toHaveValue(
      "corner grocer",
    );
    expect(within(drawer).getByRole("combobox", { name: "Only lines from" })).toHaveValue(
      "Assets:Checking",
    );
    expect(within(drawer).getByRole("combobox", { name: "File it under" })).toHaveValue(
      "Expenses:Groceries",
    );
    expect(
      await within(drawer).findByText(/Matches 1 waiting line and 3 earlier transactions/),
    ).toBeVisible();

    await user.click(within(drawer).getByRole("button", { name: "Save rule" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "createRule",
        name: "",
        condition: "corner grocer",
        account: "Expenses:Groceries",
        enabled: true,
        fromAccount: "Assets:Checking",
      }),
    );
  });

  it("shows a line in full with I, with why the inbox proposes what it does", async () => {
    const { user } = await openInbox();

    await user.click(await rowFor("Bistro Nord"));
    await user.keyboard("i");
    const drawer = await screen.findByRole("dialog", { name: "Bistro Nord" });
    expect(await within(drawer).findByText("FIT-l3")).toBeVisible();
    expect(
      within(drawer).getByText(
        "3 earlier transactions like it were filed under Expenses:Dining out. 62% sure.",
      ),
    ).toBeVisible();
    expect(within(drawer).getByText("checking.ofx")).toBeVisible();
  });
});

describe("importing a statement", () => {
  it("reads the file, proposes its account, and adds only its new lines", async () => {
    const { user, dispatched } = await openInbox();

    const drawer = await openImport(user, "checking.ofx");
    expect(await within(drawer).findByText("1 new line")).toBeVisible();
    expect(within(drawer).getByText("1 line already in the book")).toBeVisible();
    expect(within(drawer).getByRole("combobox", { name: "Into account" })).toHaveValue(
      "Assets:Checking",
    );
    expect(within(drawer).getByRole("row", { name: /HARDWARE STORE.*New/ })).toBeVisible();

    await user.click(within(drawer).getByRole("button", { name: "Add 1 line to the inbox" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "importStatement",
          account: "Assets:Checking",
          file: expect.objectContaining({ fileName: "checking.ofx" }),
        }),
      ),
    );
    expect(await screen.findByText("Added 1 line from checking.ofx")).toBeVisible();
    expect(await rowFor("HARDWARE STORE")).toBeVisible();
  });

  it("reads a CSV file column by column, and saves its layout for next time", async () => {
    const { user, dispatched } = await openInbox();

    const drawer = await openImport(user, "bank.csv");
    expect(
      await within(drawer).findByRole("heading", { name: "How to read this file" }),
    ).toBeVisible();
    // Nothing says where a CSV file belongs, so the account is asked for first.
    const add = within(drawer).getByRole("button", { name: "Add 1 line to the inbox" });
    expect(add).toBeDisabled();
    await user.selectOptions(
      within(drawer).getByRole("combobox", { name: "Into account" }),
      "Assets:Checking",
    );
    expect(add).toBeEnabled();

    // Money out chosen before money in is kept while the pair is half made.
    const amount = within(drawer).getByRole("combobox", { name: "What Amount holds" });
    await user.selectOptions(amount, "moneyOut");
    expect(amount).toHaveValue("moneyOut");
    expect(
      await within(drawer).findByText("Say which column holds the date and which the amount."),
    ).toBeVisible();
    await user.selectOptions(amount, "amount");
    await waitFor(() =>
      expect(
        within(drawer).queryByText("Say which column holds the date and which the amount."),
      ).toBeNull(),
    );

    await user.type(
      within(drawer).getByRole("textbox", { name: "Save this layout as" }),
      "My bank",
    );
    await user.click(within(drawer).getByRole("button", { name: "Save layout" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "saveCsvLayout",
        name: "My bank",
        signature: "date\u001fdescription\u001famount",
        layout: CSV_LAYOUT,
      }),
    );
    expect(await within(drawer).findByText("Saved the layout “My bank”")).toBeVisible();
  });
});

describe("the statements", () => {
  it("lists each statement with what became of its lines, and renames a layout", async () => {
    const { user, dispatched } = await openInbox();

    await user.click(screen.getByRole("link", { name: "Statements" }));
    const statement = await screen.findByRole("row", { name: /checking\.ofx/ });
    expect(within(statement).getByText("4 waiting, 0 entered, 0 put aside")).toBeVisible();
    expect(within(statement).getByText("Lines still waiting")).toBeVisible();

    const layout = screen.getByRole("row", { name: /Big Bank/ });
    await user.click(within(layout).getByRole("button", { name: "Rename" }));
    const field = within(layout).getByRole("textbox", { name: "New name for “Big Bank”" });
    await user.clear(field);
    await user.type(field, "Big Bank current account{Enter}");
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "saveCsvLayout",
        id: "layout-1",
        name: "Big Bank current account",
        signature: "date\u001fdescription\u001famount",
        layout: CSV_LAYOUT,
      }),
    );
    expect(await screen.findByRole("row", { name: /Big Bank current account/ })).toBeVisible();
  });
});

describe("the rules", () => {
  it("lists the rules in order, and moves one by button and by key", async () => {
    const { user, dispatched } = await openInbox();

    await user.click(screen.getByRole("link", { name: "Rules" }));
    const first = await screen.findByRole("row", { name: /corner grocer/ });
    expect(within(first).getByText("On")).toBeVisible();
    expect(within(screen.getByRole("row", { name: /coffee/ })).getByText("Off")).toBeVisible();

    await user.click(within(first).getByRole("button", { name: "Move “Corner grocer” down" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "moveRule", id: "r1", position: 1 }),
    );
    // At the bottom it can go no further down, so focus stays with it on the way up.
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Move “Corner grocer” up" })).toHaveFocus(),
    );

    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "moveRule", id: "r1", position: 0 }),
    );
  });
});

describe("the register", () => {
  it("says when lines for the account wait in the inbox, and leads there", async () => {
    const user = userEvent.setup();
    render(<App engine={fakeEngine().engine} />);
    await user.click(await screen.findByRole("link", { name: "Accounts" }));
    await user.click(await screen.findByRole("link", { name: "Checking" }));

    await user.click(
      await screen.findByRole("link", { name: "4 lines from the bank are waiting in the inbox" }),
    );
    expect(await screen.findByRole("heading", { name: "Inbox", level: 1 })).toBeVisible();
    expect(screen.getByRole("button", { name: /Assets:Checking/ })).toHaveAttribute(
      "aria-current",
      "true",
    );
  });
});

describe("a payment from the bank", () => {
  it("is proposed against what the customer has open, and recorded as a payment", async () => {
    const fake = fakeEngine({ payments: true });
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: /^Inbox/ }));
    expect(await screen.findByRole("heading", { name: "Inbox", level: 1 })).toBeVisible();

    const row = within(await rowFor("HARBOR LANE BAKERY"));
    expect(
      row.getByText("Payment from Harbor Lane Bakery (made up) for INV-2027-0001"),
    ).toBeVisible();
    expect(row.getByText(/their open items/)).toBeVisible();

    await user.click(await rowFor("HARBOR LANE BAKERY"));
    await user.keyboard("i");
    const line = within(await screen.findByRole("dialog", { name: "HARBOR LANE BAKERY" }));
    expect(
      line.getByText(/Its amount and a number it gives both agree with what Harbor Lane Bakery/),
    ).toBeVisible();
    expect(line.getByText(/Entered, it settles INV-2027-0001/)).toBeVisible();
    await user.click(line.getByRole("button", { name: "Record as a payment" }));

    // The payment is the line: its date, amount and account, shown and not asked for.
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    expect(
      await drawer.findByText("From the bank: HARBOR LANE BAKERY, 850.00 on 01/14/2027."),
    ).toBeVisible();
    expect(drawer.queryByLabelText("Amount")).toBeNull();
    expect(await drawer.findByLabelText("Amount set against Invoice INV-2027-0001")).toHaveValue(
      "850.00",
    );
    const save = drawer.getByRole("button", { name: "Record the payment" });
    await waitFor(() => expect(save).toBeEnabled());
    await user.click(save);
    expect(
      [...fake.dispatched].reverse().find((command) => command.type === "recordPayment"),
    ).toMatchObject({
      contact: "contact-bakery",
      kind: "received",
      date: "2027-01-14",
      account: "Assets:Checking",
      amount: "850.00",
      shares: [{ item: "txn-doc-january", amount: "850.00", discount: "" }],
      line: "l5",
    });
    expect(
      await screen.findByText("Recorded a payment with Harbor Lane Bakery (made up)."),
    ).toBeVisible();
    // The line in full that held the button is gone, so focus goes back to the list.
    const grid = screen.getByRole("grid", { name: "Lines waiting in the inbox" });
    await waitFor(() => expect(grid).toContainElement(document.activeElement as HTMLElement));
  });
});
