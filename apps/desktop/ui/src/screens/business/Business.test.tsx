// The Business screen as a person meets it, with a stand-in for the engine: setting the
// business up, its contacts, its tax codes and rates, and its terms and numbering. Every
// name and figure is made up.

import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openBusiness(options: { business?: boolean; fromGnucash?: boolean } = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Business" }));
  expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
  return { ...fake, user };
}

/** The Business screen, on its Contacts tab. */
async function openContacts() {
  const opened = await openBusiness();
  await opened.user.click(await screen.findByRole("link", { name: "Contacts" }));
  expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
  return opened;
}

const lastOf = (dispatched: { type: string }[], type: string) =>
  [...dispatched].reverse().find((command) => command.type === type);

describe("the business", () => {
  it("is set up first, with its accounts, before its documents are shown", async () => {
    const { user, dispatched } = await openBusiness({ business: false });

    expect(await screen.findByRole("heading", { name: "Set up the business" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Set up business" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Set up the business" }));
    // What customers and suppliers owe is kept in accounts proposed by name.
    expect(drawer.getByLabelText("Account for what customers owe")).toHaveValue(
      "Assets:Accounts receivable",
    );
    expect(drawer.getByLabelText("Account for what is owed to suppliers")).toHaveValue(
      "Liabilities:Accounts payable",
    );
    await user.type(drawer.getByLabelText("Business name"), "Harbor Lane Studio (made up)");
    await user.type(drawer.getByLabelText("Town or city"), "Seattle");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Saved the business’s details.")).toBeVisible();
    expect(lastOf(dispatched, "setBusinessDetails")).toMatchObject({
      name: "Harbor Lane Studio (made up)",
      address: { city: "Seattle" },
      receivable: "Assets:Accounts receivable",
      payable: "Liabilities:Accounts payable",
      language: "en",
    });
    // Its sales follow, empty, with what to do next.
    expect(await screen.findByRole("heading", { name: "No invoices yet" })).toBeVisible();
    expect(screen.getByRole("button", { name: "New invoice" })).toBeVisible();
  });

  it("lists contacts with their numbers and roles, and finds them by words and role", async () => {
    const { user } = await openContacts();

    const table = within(await screen.findByRole("table", { name: "Contacts" }));
    const bakery = within(table.getByRole("row", { name: /Harbor Lane Bakery/ }));
    expect(bakery.getByText("C-0001")).toBeVisible();
    expect(bakery.getByText("Customer")).toBeVisible();
    expect(bakery.getByText("Seattle, US")).toBeVisible();
    // A contact no longer active is left out until asked for.
    expect(table.queryByRole("row", { name: /Old Pier Cafe/ })).toBeNull();
    const tiles = within(
      screen.getByText("Customers", { selector: ".label" }).closest(".tiles") as HTMLElement,
    );
    expect(tiles.getByText("Next number C-0003")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Suppliers" }));
    await waitFor(() =>
      expect(
        within(screen.getByRole("table", { name: "Contacts" })).getAllByRole("row"),
      ).toHaveLength(2),
    );
    expect(screen.getByRole("row", { name: /Northmill Paper/ })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "All" }));
    await user.click(screen.getByLabelText("Show those no longer active"));
    const inactive = within(await screen.findByRole("row", { name: /Old Pier Cafe/ }));
    // Inactive is said with an icon and a word, not by colour alone.
    expect(inactive.getByText("No longer active")).toBeVisible();

    await user.type(screen.getByLabelText("Find contacts"), "bakery");
    await waitFor(() => expect(screen.queryByRole("row", { name: /Old Pier Cafe/ })).toBeNull());
    expect(screen.getByRole("row", { name: /Harbor Lane Bakery/ })).toBeVisible();
    // The search box stays while each answer comes, so every letter typed lands in it.
    expect(screen.getByLabelText("Find contacts")).toHaveValue("bakery");
    expect(screen.getByLabelText("Find contacts")).toHaveFocus();
    await user.type(screen.getByLabelText("Find contacts"), " nothing like it");
    expect(await screen.findByText("No contact matches.")).toBeVisible();
    expect(screen.getByLabelText("Find contacts")).toHaveValue("bakery nothing like it");
    expect(screen.getByLabelText("Find contacts")).toHaveFocus();
  });

  it("adds a contact, offering the next number, and opens one to change it", async () => {
    const { user, dispatched } = await openContacts();

    await user.click(await screen.findByRole("button", { name: "Add a contact" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Add a contact" }));
    expect(drawer.getByText("Left empty, the next in the series: C-0003.")).toBeVisible();
    await user.type(drawer.getByLabelText("Name"), "Westmarch Books (made up)");
    await user.click(drawer.getByLabelText("A supplier"));
    expect(drawer.getByLabelText("Supplier number")).toBeVisible();
    await user.type(drawer.getByLabelText("Email"), "accounts@example.com");
    await user.selectOptions(drawer.getByLabelText("Exempt from sales tax because"), "resale");
    await user.type(drawer.getByLabelText("Exemption certificate number"), "R-123 (made up)");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Saved Westmarch Books (made up).")).toBeVisible();
    expect(lastOf(dispatched, "createContact")).toMatchObject({
      name: "Westmarch Books (made up)",
      customer: true,
      supplier: true,
      email: "accounts@example.com",
      exemptReason: "resale",
      exemptCertificate: "R-123 (made up)",
    });
    const row = within(await screen.findByRole("row", { name: /Westmarch Books/ }));
    // Each of its numbers is kept whole, wrapping between them and never inside one.
    expect(row.getByText("C-0003")).toHaveClass("contact-number");
    expect(row.getByText("S-0002")).toHaveClass("contact-number");
    expect(row.getAllByRole("cell")[0]).toHaveTextContent("C-0003 · S-0002");

    await user.click(screen.getByRole("button", { name: "Change Harbor Lane Bakery (made up)" }));
    const editing = within(
      await screen.findByRole("dialog", { name: "Change Harbor Lane Bakery (made up)" }),
    );
    expect(editing.getByLabelText("Customer number")).toHaveValue("C-0001");
    await user.click(editing.getByLabelText("Still active"));
    await user.click(editing.getByRole("button", { name: "Save" }));
    expect(lastOf(dispatched, "editContact")).toMatchObject({
      id: "contact-bakery",
      contact: { active: false, customerNumber: "C-0001" },
    });
  });

  it("deletes a contact from their own page, and says so on the list it goes back to", async () => {
    const { user, dispatched } = await openContacts();
    await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    await user.click(await screen.findByRole("button", { name: "Change details" }));
    const drawer = within(
      await screen.findByRole("dialog", { name: "Change Harbor Lane Bakery (made up)" }),
    );
    await user.click(drawer.getByRole("button", { name: "Delete" }));
    const question = within(
      await screen.findByRole("alertdialog", { name: "Delete Harbor Lane Bakery (made up)?" }),
    );
    await user.click(question.getByRole("button", { name: "Delete" }));

    expect(await screen.findByText("Deleted Harbor Lane Bakery (made up).")).toBeVisible();
    expect(screen.getByRole("heading", { name: "Business", level: 1 })).toBeVisible();
    expect(lastOf(dispatched, "deleteContact")).toMatchObject({ id: "contact-bakery" });
    await waitFor(() =>
      expect(screen.queryByRole("link", { name: "Harbor Lane Bakery (made up)" })).toBeNull(),
    );
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("refuses a contact with no name, and says why in words", async () => {
    const { user } = await openContacts();
    await user.click(await screen.findByRole("button", { name: "Add a contact" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Add a contact" }));
    await user.type(drawer.getByLabelText("Name"), " ");
    await user.click(drawer.getByRole("button", { name: "Save" }));
    expect(await drawer.findByText("A contact needs a name.")).toBeVisible();
  });
});

describe("tax codes", () => {
  it("install from a pack, and list each code with the rates it adds up", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Tax codes" }));
    expect(await screen.findByRole("heading", { name: "No tax codes yet" })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Add a tax pack" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Add a tax pack" }));
    expect(
      drawer.getByText("Its rates were checked against their sources on 12/01/2026."),
    ).toBeVisible();
    // A state with no sales tax says so, and cannot be chosen.
    expect(drawer.getByLabelText(/Oregon/)).toBeDisabled();
    expect(drawer.getByText("No sales tax")).toBeVisible();
    await user.click(drawer.getByLabelText(/Washington/));
    await user.click(
      drawer.getByLabelText("Keep each rate’s tax in an account of its own, under that one"),
    );
    await user.click(drawer.getByRole("button", { name: "Install" }));

    expect(await screen.findByText("Installed 1 code and 1 rate.")).toBeVisible();
    expect(lastOf(dispatched, "installTaxPack")).toMatchObject({
      pack: "us",
      choices: ["WA"],
      salesAccount: "Liabilities:Sales tax payable",
      accountPerRate: true,
    });
    const codes = within(
      await screen.findByRole("table", {
        name: "Tax codes, each with the rates it adds up and what it charges",
      }),
    );
    const wa = within(codes.getByRole("row", { name: /Washington/ }));
    expect(wa.getByText("6.5%")).toBeVisible();
    expect(wa.getByText("None: not VAT")).toBeVisible();
    const rates = within(
      screen.getByRole("table", {
        name: "Tax rates, each with what it is on the day and its account",
      }),
    );
    expect(rates.getByText("Liabilities:Sales tax payable:WA")).toBeVisible();
  });

  it("adds a rate with its values, and a code that adds rates up in order", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Tax codes" }));

    await user.click(await screen.findByRole("button", { name: "Add a rate" }));
    const rate = within(await screen.findByRole("dialog", { name: "Add a rate" }));
    await user.type(rate.getByLabelText("Code"), "ZZ-TOWN");
    await user.type(rate.getByLabelText("Name"), "A made-up town");
    await user.type(rate.getByRole("textbox", { name: "Rate (%)" }), "2.375");
    // Dates are typed into a date field as the browser writes them.
    const from = rate.getByLabelText("From");
    await user.clear(from);
    await user.type(from, "2027-01-01");
    await user.click(rate.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Saved ZZ-TOWN.")).toBeVisible();
    expect(lastOf(dispatched, "saveTaxRate")).toMatchObject({
      rate: { code: "ZZ-TOWN", values: [{ from: "2027-01-01", rate: "2.375" }] },
    });

    await user.click(screen.getByRole("button", { name: "Add a code" }));
    const code = within(await screen.findByRole("dialog", { name: "Add a tax code" }));
    await user.type(code.getByLabelText("Code"), "TOWN");
    await user.selectOptions(code.getByLabelText("Rate to add"), "ZZ-TOWN · A made-up town");
    await user.click(code.getByRole("button", { name: "Add the rate" }));
    expect(code.getByRole("button", { name: "Take ZZ-TOWN out" })).toBeVisible();
    await user.selectOptions(code.getByLabelText("E-invoice category"), "S");
    await user.click(code.getByRole("button", { name: "Save" }));
    expect(lastOf(dispatched, "saveTaxCode")).toMatchObject({
      code: { code: "TOWN", rates: [expect.stringMatching(/^rate-/)], category: "S" },
    });
    const codes = within(
      await screen.findByRole("table", {
        name: "Tax codes, each with the rates it adds up and what it charges",
      }),
    );
    const row = within(await codes.findByRole("row", { name: /^TOWN/ }));
    expect(row.getByText("2.375%")).toBeVisible();
    expect(row.getByText("ZZ-TOWN")).toBeVisible();
  });

  it("previews a file of rates before bringing it in", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Tax codes" }));
    await user.click(await screen.findByRole("button", { name: "Import tax rates" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Import tax rates" }));
    const file = new File(["Location,Location Code,Rate,Effective Date\n"], "local-rates.csv", {
      type: "text/csv",
    });
    const chooser = document.querySelector<HTMLInputElement>('input[type="file"]');
    if (!chooser) {
      throw new Error("no file chooser");
    }
    await user.upload(chooser, file);

    expect(
      await drawer.findByRole("heading", { name: "1 line read: 1 changes the book" }),
    ).toBeVisible();
    const line = within(drawer.getByRole("row", { name: /A1/ }));
    expect(line.getByText("2.25%")).toBeVisible();
    expect(line.getByText("A new rate")).toBeVisible();
    expect(drawer.getByText("Line 3 left out: its rate cannot be read")).toBeVisible();
    expect(drawer.getByLabelText("Code")).toHaveValue("1");
    await user.click(drawer.getByRole("button", { name: "Import" }));
    expect(await screen.findByText("Brought in 2 rate values.")).toBeVisible();
    expect(lastOf(dispatched, "importTaxRates")).toMatchObject({ fileName: "local-rates.csv" });
  });

  it("keep the day the rates are shown on as it is typed, and follow the address", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Tax codes" }));
    const day = await screen.findByLabelText("Rates on");
    const engineDay = (day as HTMLInputElement).value;
    expect(engineDay).toMatch(/^\d{4}-\d{2}-\d{2}$/);

    // A date box given back its old day before the new address comes forgets the digits
    // typed so far, so the day typed shows straight away.
    fireEvent.change(day, { target: { value: "2025-06-30" } });
    expect(day).toHaveValue("2025-06-30");
    await waitFor(() => expect(window.location.hash).toContain("on=2025-06-30"));
    expect(screen.getByLabelText("Rates on")).toHaveValue("2025-06-30");

    // A part cleared stays cleared while the day is typed again, and the day the rates are
    // shown on comes back when the box is left.
    fireEvent.change(day, { target: { value: "" } });
    expect(day).toHaveValue("");
    fireEvent.blur(day);
    expect(day).toHaveValue("2025-06-30");

    // The Tax codes tab goes back to the engine's day, and the box goes with the address.
    await user.click(screen.getByRole("link", { name: "Tax codes" }));
    await waitFor(() => expect(window.location.hash).not.toContain("on="));
    expect(screen.getByLabelText("Rates on")).toHaveValue(engineDay);
  });
});

describe("the business's settings", () => {
  it("show its details, and keep its terms and numbering", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Settings" }));

    expect(await screen.findByText("Harbor Lane Studio (made up)")).toBeVisible();
    expect(screen.getByText("Assets:Accounts receivable")).toBeVisible();
    // An address in the United States is written as it is there, and everything given is shown.
    expect(screen.getByText("1 Example Street")).toBeVisible();
    expect(screen.getByText("Seattle, WA 98101")).toBeVisible();
    expect(screen.getByText("+1 555 0100")).toBeVisible();
    expect(screen.getByText("Sales tax permit")).toBeVisible();
    expect(screen.getByText("000-111-222")).toBeVisible();
    const series = within(screen.getByRole("table", { name: "The series numbers come from" }));
    const invoices = within(series.getByRole("row", { name: /Invoices/ }));
    expect(invoices.getByText("INV-2027-0001")).toBeVisible();
    expect(invoices.getByText("In use")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Add terms" }));
    const terms = within(await screen.findByRole("dialog", { name: "Add terms" }));
    await user.type(terms.getByLabelText("Name"), "Net 30, 2% in 10");
    await user.type(terms.getByLabelText("Discount for paying early (%)"), "2");
    await user.type(terms.getByLabelText("Paid within so many days"), "10");
    await user.click(terms.getByRole("button", { name: "Save" }));
    expect(lastOf(dispatched, "saveTerms")).toMatchObject({
      terms: { name: "Net 30, 2% in 10", kind: "days", due: 30, discount: "2", discountDays: 10 },
    });
    const row = within(await screen.findByRole("row", { name: /Net 30, 2% in 10/ }));
    expect(row.getByText(/Dated 01\/15\/2027, due 02\/14\/2027/)).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Change Invoices" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Change Invoices" }));
    expect(drawer.getByLabelText("How numbers are written")).toHaveValue("INV-{year}-{number:4}");
    expect(
      drawer.getByText(
        "{number} or {number:4} for the number, padded with noughts to so many digits; {year} or {yy} for the year.",
      ),
    ).toBeVisible();
  });
});

describe("a business that came from GnuCash", () => {
  it("keeps every account for what customers owe, and asks for none of them", async () => {
    const { user, dispatched } = await openBusiness({ fromGnucash: true });
    await user.click(screen.getByRole("link", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "Change the details" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Business details" }));

    const owed = within(drawer.getByRole("list", { name: "Account for what customers owe" }));
    expect(owed.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Assets:Accounts receivable",
      "Assets:Trade debtors",
    ]);
    expect(
      drawer.getByText(
        "This book has several, as GnuCash allows. A new invoice goes to the one its customer’s last invoice went to, or else to Assets:Accounts receivable.",
      ),
    ).toBeVisible();
    // Where there is one, it can still be changed.
    expect(drawer.getByLabelText("Account for what is owed to suppliers")).toHaveValue(
      "Liabilities:Accounts payable",
    );

    await user.click(drawer.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Saved the business’s details.")).toBeVisible();
    expect(lastOf(dispatched, "setBusinessDetails")).toMatchObject({
      receivable: "Assets:Accounts receivable",
      payable: "Liabilities:Accounts payable",
    });
    expect(screen.getByText(/Assets:Accounts receivable.*Assets:Trade debtors/)).toBeVisible();
  });

  it("says which taxes only its past documents charge, and offers them for nothing new", async () => {
    const { user, dispatched } = await openBusiness({ fromGnucash: true });
    await user.click(screen.getByRole("link", { name: "Tax codes" }));
    const codes = within(
      await screen.findByRole("table", {
        name: "Tax codes, each with the rates it adds up and what it charges",
      }),
    );
    const recycling = within(codes.getByRole("row", { name: /^RECYCLING/ }));
    // An icon and words, and no warning: there is nothing to put right.
    expect(recycling.getByText("Past documents only")).toHaveClass("status");
    expect(recycling.getByText("Past documents only")).not.toHaveClass("status-warning");
    expect(codes.getByText("8.75%")).toBeVisible();

    // Its rate has no values to give, and can still be renamed.
    await user.click(screen.getByRole("button", { name: "Change the rate RECYCLING-0.50" }));
    const rate = within(
      await screen.findByRole("dialog", { name: "Change the rate RECYCLING-0.50" }),
    );
    expect(
      rate.getByText(
        "From GnuCash: a fixed amount, or a percentage taken off, so it has no rate to give. It is kept for the documents that charged it.",
      ),
    ).toBeVisible();
    expect(rate.queryByRole("button", { name: "Add a value" })).toBeNull();
    await user.clear(rate.getByLabelText("Name"));
    await user.type(rate.getByLabelText("Name"), "Recycling levy");
    await user.click(rate.getByRole("button", { name: "Save" }));
    expect(lastOf(dispatched, "saveTaxRate")).toMatchObject({
      rate: { code: "RECYCLING-0.50", name: "Recycling levy", values: [] },
    });

    // The code says why, and what would free it; a new code cannot add the rate up.
    await user.click(await screen.findByRole("button", { name: "Change the code RECYCLING" }));
    const code = within(await screen.findByRole("dialog", { name: "Change the code RECYCLING" }));
    expect(
      code.getByText(
        "RECYCLING-0.50 is a fixed amount from GnuCash, or a percentage taken off. While this code adds it up, only past documents can be taxed under it.",
      ),
    ).toBeVisible();
    await user.click(code.getByRole("button", { name: "Take RECYCLING-0.50 out" }));
    expect(code.queryByText(/is a fixed amount from GnuCash/)).toBeNull();
    expect(code.queryByLabelText("Rate to add")).toBeNull();
    await user.click(code.getByRole("button", { name: "Cancel" }));

    // Nor is it offered as what a contact is usually taxed.
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("button", { name: "Add a contact" }));
    const contact = within(await screen.findByRole("dialog", { name: "Add a contact" }));
    const offered = within(contact.getByLabelText("Tax code for their lines"));
    expect(await offered.findByRole("option", { name: "SALES-TAX · SALES-TAX" })).toBeVisible();
    expect(offered.queryByRole("option", { name: /RECYCLING/ })).toBeNull();
  });

  it("shows that GnuCash's own numbering gives no more", async () => {
    const { user } = await openBusiness({ fromGnucash: true });
    await user.click(screen.getByRole("link", { name: "Settings" }));
    const series = within(
      await screen.findByRole("table", { name: "The series numbers come from" }),
    );
    const closed = within(series.getByRole("row", { name: /GnuCash invoices/ }));
    expect(closed.getByText("No more")).toBeVisible();
    expect(closed.getByText("Closed")).toBeVisible();
  });
});
