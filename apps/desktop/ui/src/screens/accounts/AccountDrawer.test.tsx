// The account drawer as a person meets it, from the list of accounts and from a register, with a
// stand-in for the engine.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "../../app/App";
import { today } from "../../format/entry";
import { fakeEngine } from "../../test/fakeEngine";

async function openAccounts(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Accounts" }));
  await screen.findByRole("heading", { name: "All accounts", level: 1 });
  return { ...fake, user };
}

/** Opens the drawer for a new account. */
async function openNew(options: Parameters<typeof fakeEngine>[0] = {}) {
  const opened = await openAccounts(options);
  await opened.user.click(screen.getByRole("button", { name: "Add account" }));
  return { ...opened, drawer: await drawerFor("Add an account") };
}

/** Opens the drawer for one of the accounts listed. */
async function openFor(path: string, options: Parameters<typeof fakeEngine>[0] = {}) {
  const opened = await openAccounts(options);
  await opened.user.click(await screen.findByRole("button", { name: `Edit ${path}` }));
  return { ...opened, drawer: await drawerFor(`Edit ${path.split(":").at(-1)}`) };
}

/** What is in the drawer, once its form is there. */
async function drawerFor(title: string) {
  const drawer = within(await screen.findByRole("dialog", { name: title }));
  await drawer.findByRole("textbox", { name: "Name" });
  return drawer;
}

const drawerGone = () =>
  waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

/** The buttons that open each account's drawer, by the account's path, in the order of the list. */
const listed = () =>
  screen
    .getAllByRole("button", { name: /^Edit .+/ })
    .map((button) => button.getAttribute("aria-label")?.replace("Edit ", ""));

/** Moves with Tab alone until something has the focus. */
async function tabTo(user: UserEvent, element: HTMLElement) {
  for (let step = 0; step < 60 && document.activeElement !== element; step++) {
    await user.tab();
  }
  expect(element).toHaveFocus();
}

describe("adding an account", () => {
  it("is done with the keyboard alone", async () => {
    const { user, dispatched } = await openAccounts();
    const add = screen.getByRole("button", { name: "Add account" });
    await tabTo(user, add);
    await user.keyboard("{Enter}");
    const drawer = await drawerFor("Add an account");
    expect(drawer.getByRole("textbox", { name: "Name" })).toHaveFocus();
    await user.keyboard("Rainy day");

    // Something you have, among the others, until told otherwise.
    expect(drawer.getByRole("combobox", { name: "Inside" })).toHaveDisplayValue("Assets");
    expect(drawer.getByRole("combobox", { name: "Type" })).toHaveDisplayValue("Asset");
    await tabTo(user, drawer.getByRole("textbox", { name: "Opening balance" }));
    await user.keyboard("200+50");
    await tabTo(user, drawer.getByRole("button", { name: "Add account" }));
    await user.keyboard("{Enter}");

    await drawerGone();
    expect(dispatched).toEqual([
      {
        type: "createAccount",
        name: "Rainy day",
        parent: "Assets",
        kind: "asset",
        commodity: "USD",
        placeholder: false,
        opening: { amount: "250.00", date: today() },
      },
    ]);
    expect(await screen.findByText("Rainy day is added.")).toBeVisible();
    expect(screen.getByRole("link", { name: "Rainy day" })).toBeVisible();
    await waitFor(() => expect(add).toHaveFocus());
  });

  it("has its type and what it is inside follow each other, until one is chosen", async () => {
    const { user, drawer } = await openNew();
    const inside = drawer.getByRole("combobox", { name: "Inside" });
    const type = drawer.getByRole("combobox", { name: "Type" });

    await user.selectOptions(inside, "Expenses");
    expect(type).toHaveDisplayValue("Expense");
    // What was spent before the book began is not in it.
    expect(drawer.queryByRole("textbox", { name: "Opening balance" })).not.toBeInTheDocument();

    await user.selectOptions(type, "Liability");
    expect(inside).toHaveDisplayValue("Liabilities");
    expect(
      drawer.getByText("What is owed to begin with. Leave empty for nothing."),
    ).toBeInTheDocument();
    // A liability can be among the assets, so it stays one.
    await user.selectOptions(inside, "Assets");
    expect(type).toHaveDisplayValue("Liability");

    await user.selectOptions(type, "Equity");
    expect(inside).toHaveDisplayValue("No other account, at the top level");
  });

  it("offers the day's rate for an opening balance in another currency", async () => {
    const { user, drawer, dispatched } = await openNew();
    await user.type(drawer.getByRole("textbox", { name: "Name" }), "Lisbon");
    // Something you have can also be shares, where the book has any securities.
    const held = drawer.getByRole("combobox", { name: "Currency or security" });
    expect(within(held).getByRole("group", { name: "Securities" })).toBeInTheDocument();
    await user.selectOptions(held, "EUR · Euro");
    expect(drawer.queryByRole("textbox", { name: "Rate" })).not.toBeInTheDocument();
    await user.type(drawer.getByRole("textbox", { name: "Opening balance" }), "100");
    const rate = await drawer.findByRole("textbox", { name: "Rate" });
    await waitFor(() => expect(rate).toHaveValue("1.08"));

    await user.clear(rate);
    await user.type(rate, "nought");
    expect(drawer.getByRole("button", { name: "Add account" })).toBeDisabled();
    await user.clear(rate);
    await user.type(rate, "1.1");
    await user.click(drawer.getByRole("button", { name: "Add account" }));

    await drawerGone();
    expect(dispatched).toEqual([
      expect.objectContaining({
        commodity: "EUR",
        opening: { amount: "100.00", date: today(), rate: "1.1" },
      }),
    ]);
  });

  it("says what is wrong and keeps what was typed", async () => {
    const { user, drawer, dispatched } = await openNew();
    const name = drawer.getByRole("textbox", { name: "Name" });
    await user.type(name, "Checking");
    await user.type(drawer.getByRole("textbox", { name: "Opening balance" }), "12 apples");
    await user.click(drawer.getByRole("button", { name: "Add account" }));
    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "12 apples can’t be read as a figure.",
    );
    expect(dispatched).toEqual([]);

    await user.clear(drawer.getByRole("textbox", { name: "Opening balance" }));
    await user.click(drawer.getByRole("button", { name: "Add account" }));
    await waitFor(() =>
      expect(drawer.getByRole("alert")).toHaveTextContent(
        "There is already an account named “Checking” there, open or closed. Give this one " +
          "another name.",
      ),
    );
    expect(name).toHaveValue("Checking");
  });
});

describe("changing an account", () => {
  it("sends only what was changed, and shows in words what must stay", async () => {
    const { user, drawer, dispatched } = await openFor("Expenses:Groceries");
    expect(drawer.queryByRole("combobox", { name: "Type" })).not.toBeInTheDocument();
    expect(drawer.getByText("USD · US Dollar")).toBeVisible();
    expect(
      drawer.getByText(
        "Its type and what it holds stay as they are, because it is used by 1 transaction.",
      ),
    ).toBeVisible();
    // What it is inside can change, among accounts of a type that fits.
    const inside = within(drawer.getByRole("combobox", { name: "Inside" }));
    expect(inside.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "No other account, at the top level",
      "Expenses",
      "Expenses:Dining out",
    ]);

    const name = drawer.getByRole("textbox", { name: "Name" });
    await user.clear(name);
    await user.type(name, "Food");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    await drawerGone();
    expect(dispatched).toEqual([
      { type: "editAccount", account: "Expenses:Groceries", name: "Food" },
    ]);
    expect(await screen.findByText("Food is saved.")).toBeVisible();
    expect(screen.getByRole("link", { name: "Food" })).toBeVisible();
  });

  it("moves it to another place, and sends nothing where nothing changed", async () => {
    const { user, drawer, dispatched } = await openFor("Assets:Cash");
    await user.click(drawer.getByRole("button", { name: "Save" }));
    await drawerGone();
    expect(dispatched).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Edit Assets:Cash" }));
    const again = await drawerFor("Edit Cash");
    await user.click(again.getByText("Number, place and notes"));
    const place = again.getByRole("combobox", { name: "Place in the list" });
    expect(place).toHaveDisplayValue("After Checking");
    await user.selectOptions(place, "After Euro account");
    await user.click(again.getByRole("button", { name: "Save" }));
    await drawerGone();
    expect(dispatched).toEqual([{ type: "moveAccount", account: "Assets:Cash", position: 2 }]);
  });

  it("gives a new one its place among those the list shows", async () => {
    const { user, drawer, dispatched } = await openNew({ closed: true });
    await user.type(drawer.getByRole("textbox", { name: "Name" }), "Pets");
    await user.selectOptions(drawer.getByRole("combobox", { name: "Inside" }), "Expenses");
    await user.click(drawer.getByText("Number, place and notes"));
    const place = drawer.getByRole("combobox", { name: "Place in the list" });
    // “Cinema” is there too, but closed, and so not in the list.
    expect(
      within(place)
        .getAllByRole("option")
        .map((option) => option.textContent),
    ).toEqual(["First", "After Groceries", "After Dining out"]);
    expect(place).toHaveDisplayValue("After Dining out");
    await user.click(drawer.getByRole("button", { name: "Add account" }));
    await drawerGone();
    // Last of all, unless a place is chosen.
    expect(dispatched).toHaveLength(1);
    expect(dispatched[0]).toMatchObject({ type: "createAccount", name: "Pets" });
    expect(dispatched[0]).not.toHaveProperty("position");
  });

  it("names the saved reports that would no longer find it", async () => {
    const { user, drawer } = await openFor("Expenses:Groceries", {
      uses: {
        "Expenses:Groceries": {
          reports: [
            { id: "r1", name: "Food by month", terms: [{ text: "groceries", whole: false }] },
          ],
        },
      },
    });
    const name = drawer.getByRole("textbox", { name: "Name" });
    const told = () =>
      drawer.queryByText(
        "A saved report looks for this account by its old name, and will no longer find it: " +
          "Food by month.",
      );
    expect(told()).not.toBeInTheDocument();
    await user.clear(name);
    await user.type(name, "Food");
    expect(told()).toBeVisible();
    await user.type(name, " and groceries");
    expect(told()).not.toBeInTheDocument();
  });
});

describe("closing an account", () => {
  it("says what stands in the way, and does nothing", async () => {
    const { user, drawer, dispatched } = await openFor("Assets:Checking", {
      uses: {
        "Assets:Checking": {
          blocks: [
            { kind: "rules", count: 1 },
            { kind: "schedules", count: 2 },
          ],
        },
      },
    });
    await user.click(drawer.getByRole("button", { name: "Close account" }));
    const told = await drawer.findByRole("alert");
    expect(told).toHaveTextContent(
      "It still stands at $1,500.00. Bring that to nought first, for example with a transfer, " +
        "then close it.",
    );
    expect(told).toHaveTextContent(
      "It is still needed by 1 rule and 2 schedules. Change or close those first, then close it.",
    );
    expect(dispatched).toEqual([]);
  });

  it("saves what was changed first, and takes it off the list", async () => {
    const { user, drawer, dispatched } = await openFor("Expenses:Dining out");
    const name = drawer.getByRole("textbox", { name: "Name" });
    await user.clear(name);
    await user.type(name, "Eating out");
    await user.click(drawer.getByRole("button", { name: "Close account" }));

    await drawerGone();
    expect(dispatched).toEqual([
      { type: "editAccount", account: "Expenses:Dining out", name: "Eating out" },
      { type: "closeAccount", account: "Expenses:Dining out" },
    ]);
    expect(await screen.findByText("Eating out is closed.")).toBeVisible();
    expect(screen.queryByRole("link", { name: "Eating out" })).not.toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Show closed accounts (1)" })).not.toBeChecked();
  });

  it("leaves the keyboard at the account now in its place", async () => {
    const { user } = await openAccounts();
    const before = listed();
    const at = before.indexOf("Expenses:Groceries");
    const button = screen.getByRole("button", { name: "Edit Expenses:Groceries" });
    await tabTo(user, button);
    await user.keyboard("{Enter}");
    await drawerFor("Edit Groceries");

    // Leaving it as it was goes back to the same account.
    await user.keyboard("{Escape}");
    await drawerGone();
    await waitFor(() => expect(button).toHaveFocus());

    await user.keyboard("{Enter}");
    const again = await drawerFor("Edit Groceries");
    await tabTo(user, again.getByRole("button", { name: "Close account" }));
    await user.keyboard("{Enter}");
    await drawerGone();
    expect(listed()).toEqual(before.filter((path) => path !== "Expenses:Groceries"));
    const next = before[at + 1] ?? before[at - 1];
    await waitFor(() => expect(screen.getByRole("button", { name: `Edit ${next}` })).toHaveFocus());
  });

  it("is taken back by reopening it", async () => {
    const { user, dispatched } = await openAccounts({ closed: true });
    await user.click(await screen.findByRole("checkbox", { name: "Show closed accounts (2)" }));
    await user.click(await screen.findByRole("button", { name: "Edit Assets:Old savings" }));
    const drawer = await drawerFor("Edit Old savings");
    expect(drawer.getByText(/^This account is closed\. It is left out of the lists/)).toBeVisible();
    expect(drawer.queryByRole("button", { name: "Close account" })).not.toBeInTheDocument();

    await user.click(drawer.getByRole("button", { name: "Reopen account" }));
    await drawerGone();
    expect(dispatched).toEqual([{ type: "reopenAccount", account: "Assets:Old savings" }]);
    expect(await screen.findByText("Old savings is open again.")).toBeVisible();
  });
});

describe("deleting an account", () => {
  it("says what uses it, and offers to close it instead", async () => {
    const { user, drawer, dispatched } = await openFor("Expenses:Groceries");
    await user.click(drawer.getByRole("button", { name: "Delete account" }));
    const told = await drawer.findByRole("alert");
    expect(told).toHaveTextContent("It cannot be deleted, because it is used by 1 transaction.");
    expect(told).toHaveTextContent("it then leaves the lists, and its history stays.");
    expect(dispatched).toEqual([]);

    await user.click(within(told).getByRole("button", { name: "Close it instead" }));
    await drawerGone();
    expect(dispatched).toEqual([{ type: "closeAccount", account: "Expenses:Groceries" }]);
  });

  it("offers no closing where that is not possible yet, or is done already", async () => {
    const { user, drawer } = await openFor("Assets:Checking");
    await user.click(drawer.getByRole("button", { name: "Delete account" }));
    const told = await drawer.findByRole("alert");
    expect(told).toHaveTextContent("because it is used by 3 transactions.");
    expect(told).toHaveTextContent("It still stands at $1,500.00.");
    expect(within(told).queryByRole("button")).not.toBeInTheDocument();
  });

  it("asks first where nothing uses it", async () => {
    const { user, drawer, dispatched } = await openFor("Assets:Euro account");
    await user.click(drawer.getByRole("button", { name: "Delete account" }));
    const question = within(
      await screen.findByRole("alertdialog", { name: "Delete Euro account?" }),
    );
    expect(question.getByText("Nothing uses it. Undo brings it back.")).toBeVisible();
    // Enter alone changes nothing.
    expect(question.getByRole("button", { name: "Keep it" })).toHaveFocus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(dispatched).toEqual([]);

    await user.click(drawer.getByRole("button", { name: "Delete account" }));
    const again = within(await screen.findByRole("alertdialog"));
    await user.click(again.getByRole("button", { name: "Delete account" }));
    await drawerGone();
    expect(dispatched).toEqual([{ type: "deleteAccount", account: "Assets:Euro account" }]);
    expect(await screen.findByText("Euro account is deleted.")).toBeVisible();
    expect(screen.queryByRole("link", { name: "Euro account" })).not.toBeInTheDocument();
    // The keyboard goes on from the account after it.
    await waitFor(() => expect(document.activeElement).not.toBe(document.body));
    expect(listed()).toContain(document.activeElement?.getAttribute("aria-label")?.slice(5));
  });

  it("asks nothing more about it, though the book says first that it has changed", async () => {
    const { user, drawer, engine, queried, announceChange } = await openFor("Assets:Euro account");
    const dispatch = engine.dispatch.bind(engine);
    vi.spyOn(engine, "dispatch").mockImplementation(async (command) => {
      const outcome = await dispatch(command);
      announceChange();
      await new Promise((done) => setTimeout(done, 20));
      return outcome;
    });
    const asked = () => queried.filter((query) => query.type === "accountUses").length;
    const before = asked();
    await user.click(drawer.getByRole("button", { name: "Delete account" }));
    const question = within(await screen.findByRole("alertdialog"));
    await user.click(question.getByRole("button", { name: "Delete account" }));
    await drawerGone();
    expect(await screen.findByText("Euro account is deleted.")).toBeVisible();
    expect(asked()).toBe(before);
  });

  it("leaves its register for the list of accounts", async () => {
    const { user } = await openAccounts();
    await user.click(await screen.findByRole("link", { name: "Euro account" }));
    await user.click(await screen.findByRole("button", { name: "Edit account" }));
    const drawer = await drawerFor("Edit Euro account");
    await user.click(drawer.getByRole("button", { name: "Delete account" }));
    const question = within(await screen.findByRole("alertdialog"));
    await user.click(question.getByRole("button", { name: "Delete account" }));

    const heading = await screen.findByRole("heading", { name: "All accounts", level: 1 });
    expect(await screen.findByText("Euro account is deleted.")).toBeVisible();
    expect(screen.queryByRole("link", { name: "Euro account" })).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await waitFor(() => expect(heading).toHaveFocus());

    // Coming back to the list does not say it again.
    await user.click(screen.getByRole("link", { name: "Overview" }));
    await user.click(await screen.findByRole("link", { name: "Accounts" }));
    await screen.findByRole("heading", { name: "All accounts", level: 1 });
    expect(screen.queryByText("Euro account is deleted.")).not.toBeInTheDocument();
  });
});
