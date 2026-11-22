// Schedules as a person meets them, with a stand-in for the engine: a weekly veg box that
// asks first and is due on 16 November, and a monthly gym membership entered without asking.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { fakeEngine } from "../../test/fakeEngine";

async function openSchedules(fake = fakeEngine()) {
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: /^Schedules/ }));
  expect(await screen.findByRole("heading", { name: "Schedules", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const allTable = () => screen.getByRole("table", { name: "Every schedule, by description" });

/** The veg box's row among the dates due now. */
async function dueRow() {
  const table = await screen.findByRole("table", { name: "Dates due now, earliest first" });
  return within(within(table).getByRole("row", { name: /Veg box/ }));
}

describe("schedules", () => {
  it("say in the bar how many dates are due", async () => {
    render(<App engine={fakeEngine().engine} />);
    expect(await screen.findByRole("link", { name: /^Schedules.*1 date due/ })).toBeVisible();
  });

  it("list what is due, and every schedule with how it repeats", async () => {
    await openSchedules();

    const due = await dueRow();
    expect(due.getByRole("textbox", { name: /Amount for “Veg box”/ })).toHaveValue("25.00");
    expect(due.getByRole("button", { name: /Enter “Veg box”/ })).toBeVisible();

    const all = within(allTable());
    const gym = within(all.getByRole("row", { name: /Gym/ }));
    expect(gym.getByText("Every month on day 1")).toBeVisible();
    expect(gym.getByText("Without asking")).toBeVisible();
    expect(within(all.getByRole("row", { name: /Veg box/ })).getByText("Every week")).toBeVisible();
  });

  it("enter a due date with its amount changed", async () => {
    const { user, dispatched } = await openSchedules();

    const row = await dueRow();
    const amount = row.getByRole("textbox", { name: /Amount for “Veg box”/ });
    await user.clear(amount);
    await user.type(amount, "30");
    await user.click(row.getByRole("button", { name: /Enter “Veg box”/ }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "enterScheduled",
        items: [{ schedule: "schedule-1", date: "2026-11-16", amounts: ["30.00", "-30.00"] }],
      }),
    );
    expect(await screen.findByText("Entered 1 date")).toBeVisible();
    expect(await screen.findByText("Nothing is due.")).toBeVisible();
  });

  it("skip a date", async () => {
    const { user, dispatched } = await openSchedules();

    const row = await dueRow();
    await user.click(row.getByRole("button", { name: /Skip “Veg box”/ }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "skipScheduled",
        items: [{ schedule: "schedule-1", date: "2026-11-16" }],
      }),
    );
    expect(await screen.findByText("Nothing is due.")).toBeVisible();
  });

  it("make a new one, from one account to another, monthly from its first date", async () => {
    const { user, dispatched } = await openSchedules();

    await user.click(screen.getByRole("button", { name: "New schedule" }));
    const drawer = within(await screen.findByRole("dialog", { name: "New schedule" }));
    await user.type(drawer.getByRole("textbox", { name: "Description" }), "Rent");
    await user.selectOptions(
      drawer.getByRole("combobox", { name: "Comes from 1" }),
      "Assets:Checking",
    );
    await user.selectOptions(
      drawer.getByRole("combobox", { name: "Goes to 1" }),
      "Expenses:Dining out",
    );
    await user.type(drawer.getByRole("textbox", { name: "Amount" }), "1,450");
    const first = drawer.getByLabelText("First date");
    await user.clear(first);
    await user.type(first, "2026-12-01");
    expect(drawer.getByRole("combobox", { name: "On" })).toHaveValue("1");
    const preview = `${formatDate("2026-12-01", readerLocale())} · ${formatDate("2027-01-01", readerLocale())}`;
    expect(await drawer.findByText((text) => text.startsWith(preview))).toBeVisible();

    await user.click(drawer.getByRole("button", { name: "Save schedule" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "createSchedule",
        description: "Rent",
        currency: "USD",
        splits: [
          { account: "Expenses:Dining out", amount: "1450.00" },
          { account: "Assets:Checking", amount: "-1450.00" },
        ],
        startsOn: "2026-12-01",
        repeat: {
          every: "monthly",
          interval: 1,
          monthDay: 1,
          weekend: "keep",
          times: null,
          endsOn: null,
        },
        entry: "ask",
        daysAhead: 0,
        enabled: true,
      }),
    );
    expect(await screen.findByText("Saved the schedule “Rent”")).toBeVisible();
  });

  it("split a payment across accounts, each with its own amount", async () => {
    const { user, dispatched } = await openSchedules();

    await user.click(screen.getByRole("button", { name: "New schedule" }));
    const drawer = within(await screen.findByRole("dialog", { name: "New schedule" }));
    await user.type(drawer.getByRole("textbox", { name: "Description" }), "Shopping");
    await user.selectOptions(
      drawer.getByRole("combobox", { name: "Comes from 1" }),
      "Assets:Checking",
    );
    await user.selectOptions(
      drawer.getByRole("combobox", { name: "Goes to 1" }),
      "Expenses:Groceries",
    );
    await user.type(drawer.getByRole("textbox", { name: "Amount" }), "50");
    await user.click(drawer.getByRole("button", { name: "Another account it goes to" }));
    await user.selectOptions(
      drawer.getByRole("combobox", { name: "Goes to 2" }),
      "Expenses:Dining out",
    );
    // The one amount was carried to each existing row; the new row and the source wait.
    await user.type(drawer.getByRole("textbox", { name: "Amount for Expenses:Dining out" }), "20");
    await user.click(drawer.getByRole("button", { name: "Save schedule" }));
    expect(
      await drawer.findByText("What it comes from and what it goes to differ by 20.00."),
    ).toBeVisible();

    const source = drawer.getByRole("textbox", { name: "Amount for Assets:Checking" });
    await user.clear(source);
    await user.type(source, "70");
    await user.click(drawer.getByRole("button", { name: "Save schedule" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "createSchedule",
          splits: [
            { account: "Expenses:Groceries", amount: "50.00" },
            { account: "Expenses:Dining out", amount: "20.00" },
            { account: "Assets:Checking", amount: "-70.00" },
          ],
        }),
      ),
    );
  });

  it("change or delete one", async () => {
    const { user, dispatched } = await openSchedules();

    const gym = within(within(allTable()).getByRole("row", { name: /Gym/ }));
    await user.click(gym.getByRole("button", { name: "Change “Gym”" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Change schedule" }));
    expect(drawer.getByRole("textbox", { name: "Description" })).toHaveValue("Gym");
    expect(drawer.getByRole("textbox", { name: "Amount" })).toHaveValue("40.00");
    expect(drawer.getByRole("combobox", { name: "When a date falls due" })).toHaveValue(
      "automatic",
    );

    await user.click(drawer.getByRole("button", { name: "Delete schedule" }));
    const asking = await screen.findByRole("alertdialog", { name: "Delete this schedule?" });
    await user.click(within(asking).getByRole("button", { name: "Delete schedule" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "deleteSchedule", id: "schedule-2" }),
    );
  });

  it("are entered when the book opens if they enter without asking, with a way back", async () => {
    const fake = fakeEngine({ dueOnOpen: 2 });
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);

    expect(await screen.findByText("Entered 2 scheduled transactions that were due")).toBeVisible();
    expect(fake.dispatched).toContainEqual(expect.objectContaining({ type: "enterDueSchedules" }));
    await user.click(screen.getByRole("button", { name: "Undo them" }));
    await waitFor(() => expect(fake.dispatched).toContainEqual({ type: "undo" }));
  });

  it("can be made from a transaction with Repeat this", async () => {
    const user = userEvent.setup();
    render(<App engine={fakeEngine().engine} />);
    await user.click(await screen.findByRole("link", { name: "Accounts" }));
    await user.click(await screen.findByRole("link", { name: "Checking" }));
    await user.click(await screen.findByRole("row", { name: /Weekly shop/ }));
    await user.keyboard("h");
    const details = within(await screen.findByRole("dialog"));
    await user.click(details.getByRole("link", { name: "Repeat this" }));

    const drawer = within(await screen.findByRole("dialog", { name: "New schedule" }));
    expect(drawer.getByRole("textbox", { name: "Description" })).toHaveValue("Weekly shop");
    expect(drawer.getByRole("combobox", { name: "Comes from 1" })).toHaveValue("Assets:Checking");
    expect(drawer.getByRole("combobox", { name: "Goes to 1" })).toHaveValue("Expenses:Groceries");
    expect(drawer.getByRole("textbox", { name: "Amount" })).toHaveValue("54.20");
    expect(drawer.getByLabelText("First date")).toHaveValue("2026-12-14");
  });
});
