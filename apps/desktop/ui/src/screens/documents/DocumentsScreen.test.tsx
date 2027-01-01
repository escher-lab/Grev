// The documents screens as a person meets them, with a stand-in for the engine: reviewing what
// waits, adding files, a document in full, and the documents a transaction keeps.

import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine, SCANS_FOLDER } from "../../test/fakeEngine";
import { letScroll } from "../../test/scroll";
import { expectWraps, loadStylesheets } from "../../test/styles";

/** Opens Documents, with as many scans added to those the book has. */
async function openDocuments(options: Parameters<typeof fakeEngine>[0] = {}, scans = 0) {
  const fake = fakeEngine(options);
  if (scans > 0) {
    const files = Array.from({ length: scans }, (_, at) => ({
      fileName: `scan-${at + 1}.pdf`,
      content: "",
    }));
    await fake.engine.dispatch({ type: "addDocuments", origin: "added", files });
  }
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: /^Documents/ }));
  expect(await screen.findByRole("heading", { name: "Documents", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const rowFor = (title: string) => screen.findByRole("row", { name: new RegExp(title) });
const lineFor = (title: string) => screen.findByRole("option", { name: new RegExp(title) });

async function openAllDocuments(scans = 0) {
  const opened = await openDocuments({}, scans);
  await opened.user.click(screen.getByRole("link", { name: "All documents" }));
  return opened;
}

function fileField(): HTMLInputElement {
  const input = document.querySelector<HTMLInputElement>('main input[type="file"]');
  if (!input) {
    throw new Error("The screen has no file field.");
  }
  return input;
}

describe("documents", () => {
  it("says in the bar how many documents wait to be reviewed", async () => {
    render(<App engine={fakeEngine().engine} />);
    expect(
      await screen.findByRole("link", { name: /^Documents.*2 documents to review/ }),
    ).toBeVisible();
  });

  it("lists what waits to be reviewed, and files one with F", async () => {
    const { user, dispatched } = await openDocuments();

    const receipt = await lineFor("Corner Grocer");
    expect(within(receipt).getByText("Matches")).toBeVisible();
    expect(receipt).toHaveAttribute("aria-selected", "true");
    expect(within(await lineFor("photo.jpg")).getByText("Could not be read")).toBeVisible();
    expect(screen.queryByRole("option", { name: /Electricity/ })).toBeNull();

    await user.click(receipt);
    await user.keyboard("f");
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({ type: "confirmDocument", id: "d1", action: { type: "file" } }),
      ),
    );
    expect(await screen.findByText("Filed “Corner Grocer”")).toBeVisible();
    await waitFor(() => expect(screen.queryByRole("option", { name: /Corner Grocer/ })).toBeNull());
    expect(await screen.findByRole("heading", { name: "photo.jpg", level: 2 })).toBeVisible();
  });

  it("shows a document's name in full, in the review and among all of them", async () => {
    loadStylesheets();
    const { user } = await openDocuments();
    // In a window as narrow as the test's, the list to review is there but out of sight.
    const supplier = await waitFor(() => {
      const line = document.querySelector(".review-line-name");
      expect(line).toHaveTextContent("Corner Grocer");
      return line;
    });
    expectWraps(supplier);

    await user.click(screen.getByRole("link", { name: "All documents" }));
    const name = (await rowFor("Electricity, October")).querySelector(".row-words");
    expect(name).toHaveTextContent(/^Electricity, October/);
    expectWraps(name);
  });

  it("keeps files chosen, and says what came of them", async () => {
    const { user, dispatched } = await openDocuments();

    await user.upload(fileField(), [
      new File(["%PDF-1.4 one"], "one.pdf", { type: "application/pdf" }),
      new File(["%PDF-1.4 two"], "two.pdf", { type: "application/pdf" }),
    ]);

    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "addDocuments",
        origin: "added",
        files: [
          { fileName: "one.pdf", content: btoa("%PDF-1.4 one") },
          { fileName: "two.pdf", content: btoa("%PDF-1.4 two") },
        ],
      }),
    );
    expect(await screen.findByText("Kept 2 documents.")).toBeVisible();
    expect(within(await lineFor("one.pdf")).getByText("Reading")).toBeVisible();
  });

  it("keeps a file pasted anywhere on the screen", async () => {
    const { dispatched } = await openDocuments();

    const paste = new Event("paste", { bubbles: true, cancelable: true });
    Object.defineProperty(paste, "clipboardData", {
      value: { files: [new File(["png"], "image.png", { type: "image/png" })] },
    });
    fireEvent(window, paste);

    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({ type: "addDocuments", origin: "pasted" }),
      ),
    );
  });

  it("opens a document in full, saves what is typed in, and deletes it after asking", async () => {
    const { user, dispatched } = await openAllDocuments();

    await user.click(await rowFor("corner-grocer.pdf"));
    await user.keyboard("{Enter}");
    const drawer = await screen.findByRole("dialog", { name: "corner-grocer.pdf" });
    expect(within(drawer).getByText(/PDF · 24 KB/)).toBeVisible();

    const title = within(drawer).getByLabelText("Title");
    await user.type(title, "Weekly shop");
    const total = within(drawer).getByLabelText("Total (USD)");
    await user.clear(total);
    await user.type(total, "54.2");
    await user.click(within(drawer).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "editDocument",
          id: "d1",
          title: "Weekly shop",
          total: "54.20",
          kind: "receipt",
        }),
      ),
    );

    await user.click(within(drawer).getByRole("button", { name: "Delete" }));
    const confirm = await screen.findByRole("alertdialog", { name: /Delete “Weekly shop”/ });
    await user.click(within(confirm).getByRole("button", { name: "Delete" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "deleteDocuments", ids: ["d1"] }),
    );
  });

  it("shows every document, with what each is linked to, narrowed by kind", async () => {
    const { user } = await openDocuments();

    await user.click(screen.getByRole("link", { name: "All documents" }));
    const invoice = await rowFor("Electricity, October");
    expect(within(invoice).getByText("1 link")).toBeVisible();
    expect(within(invoice).getByText("Filed")).toBeVisible();
    expect(await rowFor("corner-grocer.pdf")).toBeVisible();
    // One with no date of its own goes by the day it was added, which is the reader's own.
    const photo = await rowFor("photo.jpg");
    expect(within(photo).getByText("11/16/2026")).toBeVisible();
    expect(within(photo).getByText("(when it was added)")).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Kind of document"), "Invoice");
    await waitFor(() => expect(screen.queryByRole("row", { name: /corner-grocer/ })).toBeNull());
    expect(await rowFor("Electricity, October")).toBeVisible();
  });
});

describe("a long list of documents", () => {
  it("starts from its top on another search, and stays where it is as the book changes", async () => {
    const { user, dispatched } = await openAllDocuments(60);
    const table = await screen.findByRole("grid", { name: "Documents" });
    const list = table.parentElement as HTMLElement;
    const scrollPast = letScroll(list);
    const cursor = () => within(table).getByRole("row", { selected: true });

    // Filing the document with the cursor leaves the list where it was scrolled.
    scrollPast(30);
    await user.click(await rowFor("scan-25.pdf"));
    await user.keyboard("f");
    await waitFor(() =>
      expect(dispatched).toContainEqual(expect.objectContaining({ type: "fileDocuments" })),
    );
    expect(await screen.findByText("Filed 1 document")).toBeVisible();
    expect(list.scrollTop).toBe(44 * 30);
    expect(cursor()).toHaveAccessibleName(/scan-25\.pdf/);

    // What a search finds is shown from its top, with the cursor there: the next stop for Tab.
    await user.type(screen.getByLabelText("Filter documents"), "scan-1");
    await waitFor(() => expect(table).toHaveAttribute("aria-rowcount", "12"));
    expect(list.scrollTop).toBe(0);
    expect(cursor()).toHaveAccessibleName(/scan-19\.pdf/);
    expect(screen.getByLabelText("Filter documents")).toHaveFocus();
  });

  it("moves a screenful with Page Down and Page Up", async () => {
    const { user } = await openAllDocuments(60);
    await user.click(await rowFor("scan-60.pdf"));
    const row = () => Number(document.activeElement?.getAttribute("aria-rowindex")) - 1;
    // Eighteen rows of 44 pixels fit in the list's 800.
    const first = row();
    await user.keyboard("{PageDown}");
    await waitFor(() => expect(row()).toBe(first + 17));
    await user.keyboard("{PageUp}");
    await waitFor(() => expect(row()).toBe(first));
  });

  it("keeps the keyboard in it when going back makes it another", async () => {
    const { user } = await openAllDocuments(60);
    const table = await screen.findByRole("grid", { name: "Documents" });
    const list = table.parentElement as HTMLElement;
    await user.selectOptions(screen.getByLabelText("Kind of document"), "Other");
    // The scans, and a photograph the book had.
    await waitFor(() => expect(table).toHaveAttribute("aria-rowcount", "62"));
    letScroll(list)(30);
    await user.click(await rowFor("scan-25.pdf"));
    expect(document.activeElement).toHaveAccessibleName(/scan-25\.pdf/);

    act(() => window.history.back());
    await waitFor(() => expect(Number(table.getAttribute("aria-rowcount"))).toBeGreaterThan(62));
    expect(list.scrollTop).toBe(0);
    fireEvent.scroll(list);
    await waitFor(() => expect(document.activeElement).toHaveAttribute("aria-rowindex", "2"));
    expect(document.activeElement).toHaveAttribute("aria-selected", "true");
  });

  it("keeps the keyboard in it when its last document is deleted", async () => {
    const { user } = await openAllDocuments(3);
    const table = await screen.findByRole("grid", { name: "Documents" });
    await user.type(screen.getByLabelText("Filter documents"), "scan-");
    await waitFor(() => expect(table).toHaveAttribute("aria-rowcount", "4"));
    // The latest is first.
    await user.click(await rowFor("scan-1.pdf"));
    await user.keyboard("{Delete}");
    const asked = await screen.findByRole("alertdialog");
    await user.click(within(asked).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByRole("row", { name: /scan-1\.pdf/ })).toBeNull());
    await waitFor(async () => expect(await rowFor("scan-2.pdf")).toHaveFocus());
  });
});

describe("reviewing documents", () => {
  it("shows what a receipt says beside its page, and links it to its match", async () => {
    const { user, dispatched } = await openDocuments();

    const proposal = await screen.findByRole("form", { name: "Corner Grocer" });
    expect(
      within(proposal).getByText("It is a transaction already in the book. Link them."),
    ).toBeVisible();
    const total = within(proposal).getByLabelText("Total (USD)");
    expect(total).toHaveValue("54.20");
    expect(within(proposal).getByText("Found on page 1, so check it")).toBeVisible();
    expect(within(proposal).getByRole("radio", { name: /Weekly shop/ })).toBeChecked();

    const page = screen.getByRole("region", { name: "The document" });
    expect(
      await within(page).findByRole("img", { name: "Page 1 of “Corner Grocer”" }),
    ).toBeVisible();
    await user.click(total);
    expect(page.querySelectorAll(".field-box-lit")).toHaveLength(1);

    await user.click(within(proposal).getByRole("button", { name: "Link" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "confirmDocument",
        id: "d1",
        fields: {
          kind: "receipt",
          issuedOn: "2026-11-14",
          dueOn: null,
          supplier: "Corner Grocer",
          number: null,
          currency: "USD",
          total: "54.20",
          tax: null,
        },
        action: { type: "link", transaction: "t2" },
      }),
    );
    expect(await screen.findByText("Linked “Corner Grocer”")).toBeVisible();
  });

  it("goes on from the name of the next document once a button has dealt with one", async () => {
    const { user } = await openDocuments({}, 1);
    await user.click(await lineFor("Corner Grocer"));
    const proposal = await screen.findByRole("form", { name: "Corner Grocer" });
    act(() => within(proposal).getByRole("button", { name: "Link" }).focus());
    await user.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("option", { name: /Corner Grocer/ })).toBeNull());
    const next = await screen.findByRole("heading", { name: "photo.jpg", level: 2 });
    await waitFor(() => expect(next).toHaveFocus());
    // The keys that go through the review work from there.
    await user.keyboard("{ArrowUp}");
    expect(await screen.findByRole("heading", { name: "scan-1.pdf", level: 2 })).toBeVisible();
  });

  it("enters a supplier's e-invoice as a bill of its own lines, each with its tax code", async () => {
    const { user, dispatched } = await openDocuments({ einvoiceWaiting: true });

    await user.click(await lineFor("Papier Nord"));
    const proposal = await screen.findByRole("form", { name: "Papier Nord (made up)" });
    await user.click(
      within(proposal).getByRole("radio", { name: "Enter it as a supplier’s bill" }),
    );

    // The e-invoice's lines are entered as they are, so no tax code is asked for.
    expect(
      within(proposal).getByText(
        "Its e-invoice gives 4 lines, entered as they are, each with the tax code of its rate:",
      ),
    ).toBeVisible();
    const lines = within(proposal).getByRole("table", {
      name: "The bill’s lines, from the e-invoice",
    });
    const rows = within(lines).getAllByRole("row");
    expect(rows.map((row) => row.textContent)).toEqual([
      "DescriptionQuantityAmountTax code",
      "Copy paper, ream2085.00DE19",
      "Binding112.00DE7",
      "Delivery15.00None",
      "Deposit given back-1(20.00)minus 20.00DE19",
    ]);
    expect(within(proposal).queryByRole("combobox", { name: "Tax on it" })).toBeNull();

    await user.click(within(proposal).getByRole("button", { name: "Enter the bill" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "confirmDocument",
          id: "d-einvoice",
          action: { type: "bill", supplier: "", account: "Expenses:Groceries", taxCode: "" },
        }),
      ),
    );
    expect(await screen.findByText("Entered “Papier Nord (made up)” as a bill")).toBeVisible();
  });

  it("enters a bill in another currency than its cost's account, at a rate typed", async () => {
    const { user, dispatched } = await openDocuments({
      einvoiceWaiting: true,
      einvoiceInEuros: true,
    });
    await user.click(await lineFor("Papier Nord"));
    const proposal = await screen.findByRole("form", { name: "Papier Nord (made up)" });
    // A rate is only for a bill, whose cost is kept in dollars.
    expect(within(proposal).queryByLabelText("Rate")).toBeNull();
    await user.click(
      within(proposal).getByRole("radio", { name: "Enter it as a supplier’s bill" }),
    );
    const rate = within(proposal).getByLabelText("Rate");
    expect(rate).toHaveAccessibleDescription(
      "What one EUR is worth in USD. Left empty, the price list’s rate on the day.",
    );
    const enter = within(proposal).getByRole("button", { name: "Enter the bill" });
    expect(enter).toBeEnabled();
    await user.type(rate, "-1");
    expect(enter).toBeDisabled();
    await user.clear(rate);
    await user.type(rate, "1.1");
    await user.click(enter);
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "confirmDocument",
          id: "d-einvoice",
          action: {
            type: "bill",
            supplier: "",
            account: "Expenses:Groceries",
            taxCode: "",
            rate: "1.1",
          },
        }),
      ),
    );
  });

  it("enters a new transaction between the accounts it learned", async () => {
    const { user, dispatched } = await openDocuments();

    const proposal = await screen.findByRole("form", { name: "Corner Grocer" });
    await user.click(within(proposal).getByRole("radio", { name: /enter a new transaction/ }));
    expect(within(proposal).getByRole("combobox", { name: "Paid from" })).toHaveValue(
      "Assets:Checking",
    );
    expect(within(proposal).getByRole("combobox", { name: "Spent on" })).toHaveValue(
      "Expenses:Groceries",
    );
    expect(
      within(proposal).getByText("Accounts learned from 3 earlier transactions"),
    ).toBeVisible();

    await user.click(within(proposal).getByRole("button", { name: "Enter and link" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "confirmDocument",
          id: "d1",
          action: {
            type: "enter",
            date: "2026-11-14",
            description: "Corner Grocer",
            amount: "54.20",
            paidFrom: "Assets:Checking",
            other: "Expenses:Groceries",
            incoming: false,
          },
        }),
      ),
    );
    expect(await screen.findByText("Entered and linked “Corner Grocer”")).toBeVisible();
  });

  it("links every sure match at once", async () => {
    const { user, dispatched } = await openDocuments();

    await user.click(await screen.findByRole("button", { name: "Link 1 sure match" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(expect.objectContaining({ type: "linkSureMatches" })),
    );
    expect(await screen.findByText("Linked 1 document to its transaction")).toBeVisible();
  });

  it("moves through the queue by keyboard and by stepper, and narrows it by status", async () => {
    const { user } = await openDocuments();

    await user.click(await lineFor("Corner Grocer"));
    expect(await screen.findByText("100%")).toBeVisible();
    await user.keyboard("+");
    expect(await screen.findByText("125%")).toBeVisible();
    await user.keyboard("-");
    expect(await screen.findByText("100%")).toBeVisible();
    await user.keyboard("{ArrowDown}");
    expect(await screen.findByRole("heading", { name: "photo.jpg", level: 2 })).toBeVisible();
    expect(await lineFor("photo.jpg")).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("Document 2 of 2")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Previous document" }));
    expect(await screen.findByRole("heading", { name: "Corner Grocer", level: 2 })).toBeVisible();

    await user.selectOptions(screen.getByLabelText("Where in review"), "Could not be read");
    await waitFor(() => expect(screen.queryByRole("option", { name: /Corner Grocer/ })).toBeNull());
    const photo = await screen.findByRole("form", { name: "photo.jpg" });
    expect(within(photo).getByText(/It could not be read:/)).toBeVisible();
    expect(within(photo).getByRole("button", { name: "Enter and link" })).toBeDisabled();
  });

  it("starts another search from the first document it finds", async () => {
    const { user } = await openDocuments({}, 60);
    await user.click(await lineFor("scan-60.pdf"));
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(await screen.findByRole("heading", { name: "scan-57.pdf", level: 2 })).toBeVisible();
    expect(screen.getByText("Document 4 of 62")).toBeInTheDocument();

    await user.type(screen.getByLabelText("Filter documents"), "scan-1");
    expect(await screen.findByText("Document 1 of 11")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "scan-19.pdf", level: 2 })).toBeVisible();
    expect(await lineFor("scan-19.pdf")).toHaveAttribute("aria-selected", "true");
  });
});

describe("what reading found", () => {
  it("shows an e-invoice's pages one at a time, the text read and its own data", async () => {
    const { user } = await openAllDocuments();
    await user.click(await rowFor("Electricity, October"));
    await user.keyboard("{Enter}");

    const drawer = await screen.findByRole("dialog", { name: "Electricity, October" });
    const found = within(drawer).getByRole("region", { name: "What reading found" });
    expect(
      await within(found).findByRole("img", { name: "Page 1 of “Electricity, October”" }),
    ).toBeVisible();
    expect(within(found).getByText("Page 1 of 2")).toBeVisible();
    await user.click(within(found).getByRole("button", { name: "Next page" }));
    expect(await within(found).findByText("Page 2 of 2")).toBeVisible();
    // There is no page after this one: the button says so, does nothing, and still has the focus.
    const next = within(found).getByRole("button", { name: "Next page" });
    expect(next).toHaveAttribute("aria-disabled", "true");
    expect(next).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(within(found).getByText("Page 2 of 2")).toBeVisible();

    expect(within(found).getByRole("heading", { name: "From the e-invoice" })).toBeVisible();
    expect(within(found).getByText("Bright Power Ltd")).toBeVisible();
    expect(within(found).getAllByText("INV-2026-1107")[0]).toBeVisible();
    expect(within(found).getByText("GB33QQQQ99012312345678")).toBeVisible();

    await user.click(within(found).getByText("Text read from it"));
    expect(within(found).getByText(/Total due 80.00/)).toBeVisible();
  });

  it("says why a document could not be read, and reads it again", async () => {
    const { user, dispatched } = await openAllDocuments();
    await user.click(await rowFor("photo.jpg"));
    await user.keyboard("{Enter}");

    const drawer = await screen.findByRole("dialog", { name: "photo.jpg" });
    const found = within(drawer).getByRole("region", { name: "What reading found" });
    expect(
      within(found).getByText("It could not be read: the file is damaged, or not what it seems."),
    ).toBeVisible();
    await user.click(within(found).getByRole("button", { name: "Read again" }));
    await waitFor(() => expect(dispatched).toContainEqual({ type: "readAgain", ids: ["d2"] }));
    expect(await within(found).findByText("Waiting its turn to be read.")).toBeVisible();
    expect(await screen.findByText("Reading 1 document")).toBeVisible();
  });

  it("shows a thumbnail once a document is read, and says so when it is not", async () => {
    await openAllDocuments();
    const receipt = await rowFor("corner-grocer.pdf");
    await waitFor(() => expect(receipt.querySelector("img.document-thumb")).not.toBeNull());
    const photo = await rowFor("photo.jpg");
    expect(within(photo).getByText("Not read")).toBeVisible();
    expect(photo.querySelector("img.document-thumb")).toBeNull();
  });
});

describe("where the reading helper cannot be locked in", () => {
  const WHY = "Windows would not let pdfium.dll be read inside the lock: Access is denied";

  it("says that reading is off, and why, wherever documents are listed", async () => {
    const { user } = await openDocuments({ readingOff: WHY });

    const says = await screen.findByText("Reading is off");
    const banner = says.closest(".banner") as HTMLElement;
    expect(banner).toHaveTextContent(/Documents are still kept, and you can fill in what they say/);
    expect(banner).toHaveTextContent(`What went wrong: ${WHY}. Grev tries again`);
    await user.click(screen.getByRole("link", { name: "All documents" }));
    expect(await rowFor("corner-grocer.pdf")).toBeVisible();
    expect(screen.getByText("Reading is off")).toBeVisible();
    // How long documents are kept has nothing to do with it.
    await user.click(screen.getByRole("link", { name: "Keeping" }));
    expect(
      await screen.findByRole("heading", { name: "How long each kind is kept" }),
    ).toBeVisible();
    expect(screen.queryByText("Reading is off")).toBeNull();
  });

  it("keeps a document, opens its original, and enters what is filled in by hand", async () => {
    const { user, dispatched, opened } = await openDocuments({ readingOff: WHY });

    await user.upload(fileField(), new File(["%PDF-1.4 one"], "one.pdf"));
    expect(await screen.findByText("Kept 1 document.")).toBeVisible();
    const line = await lineFor("one.pdf");
    expect(within(line).getByText("Needs details")).toBeVisible();
    await user.click(line);
    const page = screen.getByRole("region", { name: "The document" });
    expect(
      await within(page).findByText(
        "Reading is off, so its page cannot be shown here. Open the original to see what it says.",
      ),
    ).toBeVisible();
    await user.click(within(page).getByRole("button", { name: "Open original" }));
    await waitFor(() => expect(opened).toEqual(["new-document-1"]));

    const proposal = await screen.findByRole("form", { name: "one.pdf" });
    expect(within(proposal).getByText("Still to give: the date, the total.")).toBeVisible();
    fireEvent.change(within(proposal).getByLabelText("Date on it"), {
      target: { value: "2026-11-18" },
    });
    await user.type(within(proposal).getByLabelText("Total (USD)"), "12.5");
    await user.type(within(proposal).getByRole("combobox", { name: "Paid from" }), "Checking");
    await user.keyboard("{Enter}");
    await user.type(within(proposal).getByRole("combobox", { name: "Spent on" }), "Groceries");
    await user.keyboard("{Enter}");
    await user.click(within(proposal).getByRole("button", { name: "Enter and link" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "confirmDocument",
          id: "new-document-1",
          action: expect.objectContaining({ type: "enter", date: "2026-11-18", amount: "12.50" }),
        }),
      ),
    );
  });

  it("says so of a document that has not been read, and of one asked to be read again", async () => {
    const { user } = await openDocuments({ readingOff: WHY }, 1);
    await user.click(screen.getByRole("link", { name: "All documents" }));

    await user.click(await rowFor("scan-1.pdf"));
    await user.keyboard("{Enter}");
    const scan = await screen.findByRole("dialog", { name: "scan-1.pdf" });
    expect(
      within(scan).getByText(
        "It has not been read, as reading is off. Fill in what it says below.",
      ),
    ).toBeVisible();
    expect(within(scan).queryByRole("button", { name: "Read again" })).toBeNull();
    await user.click(within(scan).getByRole("button", { name: "Close" }));

    await user.click(await rowFor("corner-grocer.pdf"));
    await user.keyboard("{Enter}");
    const receipt = await screen.findByRole("dialog", { name: "corner-grocer.pdf" });
    await user.click(within(receipt).getByRole("button", { name: "Read again" }));
    expect(
      await screen.findByText(
        `Nothing can be read, because the helper that reads documents could not be locked in: ${WHY}.`,
      ),
    ).toBeInTheDocument();
    // What was read before is still there.
    expect(within(receipt).getByText("Page 1 of 1")).toBeVisible();
  });
});

describe("a transaction's documents", () => {
  it("lists the receipt kept with it and links one waiting for review", async () => {
    const fake = fakeEngine();
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: "Accounts" }));
    await user.click(await screen.findByRole("link", { name: "Checking" }));
    await user.click(await screen.findByRole("row", { name: /Weekly shop/ }));
    await user.keyboard("h");

    const drawer = await screen.findByRole("dialog", { name: "Details of “Weekly shop”" });
    const section = within(drawer).getByRole("region", { name: "Documents" });
    expect(within(section).getByRole("link", { name: "Electricity, October" })).toBeVisible();

    await user.selectOptions(
      within(section).getByLabelText("Or one waiting to be reviewed"),
      "corner-grocer.pdf",
    );
    await user.click(within(section).getByRole("button", { name: "Link it" }));
    await waitFor(() =>
      expect(fake.dispatched).toContainEqual({
        type: "linkDocument",
        document: "d1",
        target: { type: "transaction", id: "t2" },
      }),
    );
    expect(await within(section).findByText("Linked “corner-grocer.pdf”")).toBeVisible();
  });
});

describe("keeping documents", () => {
  async function openKeeping() {
    const opened = await openDocuments();
    await opened.user.click(screen.getByRole("link", { name: "Keeping" }));
    expect(
      await screen.findByRole("heading", { name: "How long each kind is kept" }),
    ).toBeVisible();
    return opened;
  }

  it("sets how long a kind is kept, and deletes what is past its period after asking", async () => {
    const { user, dispatched } = await openKeeping();

    const years = screen.getByLabelText("Years to keep receipts");
    expect(years).toHaveValue(6);
    expect(screen.getByRole("button", { name: "Save the period for receipts" })).toBeDisabled();
    await user.clear(years);
    await user.type(years, "7");
    await user.click(screen.getByRole("button", { name: "Save the period for receipts" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "setRetention",
        kind: "receipt",
        years: 7,
        countedFrom: "date",
      }),
    );
    expect(await screen.findByText("Receipts are kept for 7 years from now on.")).toBeVisible();

    const past = screen.getByRole("table", { name: "Documents past their keeping period" });
    expect(within(past).getByRole("link", { name: "old-receipt.pdf" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Delete this document" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Delete this document?" });
    await user.click(within(confirm).getByRole("button", { name: "Delete" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "deleteDocuments", ids: ["d4"] }),
    );
    expect(await screen.findByText("No document is past its period.")).toBeVisible();
  });

  it("removes files no document holds for good, only once asked", async () => {
    const { user, dispatched } = await openKeeping();

    const files = await screen.findByRole("table", { name: "Files no document holds" });
    expect(within(files).getByText("A file the book has no record of")).toBeVisible();
    const remove = screen.getByRole("button", { name: "Remove 0 files for good" });
    expect(remove).toBeDisabled();
    await user.click(within(files).getByRole("checkbox", { name: "Choose old-statement.pdf" }));
    await user.click(screen.getByRole("button", { name: "Remove 1 file for good" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Remove 1 file for good?" });
    expect(within(confirm).getByText(/Undo will not go back past it/)).toBeVisible();
    await user.click(within(confirm).getByRole("button", { name: "Remove for good" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "removeOriginals", hashes: ["a".repeat(64)] }),
    );
    expect(await screen.findByText("Removed 1 file for good, giving back 30 KB.")).toBeVisible();
    await waitFor(() => expect(screen.queryByText("old-statement.pdf")).toBeNull());
  });

  it("watches the folder chosen, and stops", async () => {
    const { user } = await openKeeping();

    expect(await screen.findByText("No folder is watched.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Choose a folder" }));
    expect(await screen.findByText(`Watching ${SCANS_FOLDER}`)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Stop watching" }));
    expect(await screen.findByText("No folder is watched.")).toBeVisible();
  });

  it("says how long a filed document is kept, and replaces it with a newer version", async () => {
    const { user, dispatched } = await openAllDocuments();

    await user.click(await rowFor("Electricity, October"));
    await user.keyboard("{Enter}");
    const drawer = await screen.findByRole("dialog", { name: "Electricity, October" });
    expect(
      within(drawer).getByText(
        "Kept until 01/01/2037. It cannot be deleted or sent back to review before then.",
      ),
    ).toBeVisible();
    expect(within(drawer).getByRole("button", { name: "Delete" })).toBeDisabled();
    expect(within(drawer).getByRole("button", { name: "Back to review" })).toBeDisabled();

    const input = drawer.querySelector<HTMLInputElement>('input[type="file"]');
    if (!input) {
      throw new Error("The drawer has no file field.");
    }
    await user.upload(
      input,
      new File(["%PDF-1.4 corrected"], "power-october-2.pdf", { type: "application/pdf" }),
    );
    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "supersedeDocument",
        id: "d3",
        file: { fileName: "power-october-2.pdf", content: btoa("%PDF-1.4 corrected") },
        origin: "added",
      }),
    );
    expect(
      await screen.findByText("Replaced “Electricity, October” with a newer version"),
    ).toBeVisible();
    expect(
      await within(await screen.findByRole("dialog")).findByText(
        "A newer version of “Electricity, October”",
      ),
    ).toBeVisible();
  });
});
