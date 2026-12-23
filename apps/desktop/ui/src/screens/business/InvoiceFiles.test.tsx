// Business documents and the business's paper as a person meets them, with a stand-in for the
// engine and the desktop app: an issued invoice saved as a PDF and kept as the copy sent, which
// Undo then asks about; an e-invoice offered first to a contact who takes one, and refused while
// it lacks something; a draft saved marked as a draft, with nothing recorded; the logo chosen
// from a picture; and a book's own invoice template, tried before it is kept. Every name and
// figure is made up.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine, SAVE_FOLDER } from "../../test/fakeEngine";

async function openBusiness(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Business" }));
  expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const lastOf = (dispatched: { type: string }[], type: string) =>
  [...dispatched].reverse().find((command) => command.type === type);

/** The hidden file chooser a button opens, inside `within`. */
function chooser(within: HTMLElement | Document = document): HTMLInputElement {
  const found = within.querySelector<HTMLInputElement>('input[type="file"]');
  if (!found) {
    throw new Error("no file chooser");
  }
  return found;
}

describe("a document saved as a file", () => {
  it("keeps an issued invoice's file as the copy sent, and Undo asks before taking it back", async () => {
    const { user, dispatched, savedInvoices } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2027-0001", level: 1 }),
    ).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Save as" }));
    const pdf = await screen.findByRole("menuitem", { name: "PDF document" });
    // The choice says what it does besides saving.
    expect(pdf).toHaveAccessibleDescription("Kept with the book as the copy sent");
    await user.click(pdf);

    expect(
      await screen.findByText(
        `Saved ${SAVE_FOLDER}\\INV-2027-0001.pdf. The book keeps a copy as the one sent.`,
      ),
    ).toBeVisible();
    expect(savedInvoices).toEqual([
      {
        id: "doc-january",
        format: "pdf",
        name: "INV-2027-0001",
        label: "PDF document",
        record: true,
      },
    ]);
    expect(lastOf(dispatched, "saveInvoiceFile")).toMatchObject({
      id: "doc-january",
      format: "pdf",
    });

    // The page says when it went out, and how, and leads to the copy kept.
    expect(await screen.findByText(/Saved as a PDF document on 01\/15\/2027/)).toBeVisible();
    expect(screen.getByRole("link", { name: "Open the copy kept" })).toBeVisible();

    // Undo asks first, since the file has gone out, and goes ahead only when told.
    await user.click(screen.getByRole("button", { name: "Undo" }));
    const question = within(
      await screen.findByRole("alertdialog", { name: /Undo: Save the file of INV-2027-0001/ }),
    );
    await user.click(question.getByRole("button", { name: "Undo it" }));
    await waitFor(() => expect(lastOf(dispatched, "undoConfirmed")).toBeDefined());
    await waitFor(() => expect(screen.queryByText(/Saved as a PDF document on/)).toBeNull());
  });

  it("offers first the e-invoice the contact takes, and says what one still needs", async () => {
    // The file takes a moment to make, as it does in the app.
    let release = () => {};
    const fileWait = new Promise<void>((resolve) => {
      release = resolve;
    });
    const { user, dispatched, savedInvoices } = await openBusiness({
      bakeryTakes: "xrechnung",
      fileWait,
    });
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2027-0001", level: 1 }),
    ).toBeVisible();

    // The bakery takes XRechnung, so it comes first and says so; then a PDF, then Factur-X.
    await user.click(screen.getByRole("button", { name: "Save as" }));
    const [first, second, third] = await screen.findAllByRole("menuitem");
    expect(first).toHaveAccessibleName("XRechnung (XML)");
    expect(first).toHaveAccessibleDescription(
      "What Harbor Lane Bakery (made up) takes. Kept with the book as the copy sent",
    );
    expect(second).toHaveAccessibleName("PDF document");
    expect(third).toHaveAccessibleName("Factur-X (PDF with data)");
    expect(third).toHaveAccessibleDescription("Kept with the book as the copy sent");

    // The invoice went out naming no reference for the bakery, which XRechnung needs: that is
    // said before any place is asked for, and nothing is kept. Chosen by keyboard, the menu
    // gives focus back to the button, which keeps it while the file is made.
    await user.keyboard("{Escape}");
    const saveAs = screen.getByRole("button", { name: "Save as" });
    await waitFor(() => expect(saveAs).toHaveFocus());
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("menuitem", { name: "XRechnung (XML)" })).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(saveAs).toHaveTextContent("Making the file…");
    await waitFor(() => expect(saveAs).toHaveFocus());
    release();
    expect(
      await screen.findByText(
        "This invoice was issued without the reference the contact asks for (such as a " +
          "Leitweg-ID), which XRechnung needs, and it keeps the details it was issued with. " +
          "Add what is missing, then cancel it and issue a new one.",
      ),
    ).toBeVisible();
    await waitFor(() => expect(saveAs).toHaveFocus());
    expect(savedInvoices).toEqual([]);
    expect(lastOf(dispatched, "saveInvoiceFile")).toBeUndefined();

    // Factur-X needs nothing more, and is kept as the copy sent.
    await user.click(screen.getByRole("button", { name: "Save as" }));
    await user.click(await screen.findByRole("menuitem", { name: "Factur-X (PDF with data)" }));
    expect(
      await screen.findByText(
        `Saved ${SAVE_FOLDER}\\INV-2027-0001.pdf. The book keeps a copy as the one sent.`,
      ),
    ).toBeVisible();
    expect(savedInvoices).toEqual([
      {
        id: "doc-january",
        format: "factur_x",
        name: "INV-2027-0001",
        label: "Factur-X (PDF with data)",
        record: true,
      },
    ]);
    expect(lastOf(dispatched, "saveInvoiceFile")).toMatchObject({
      id: "doc-january",
      format: "factur_x",
    });
    expect(await screen.findByText(/Saved as a Factur-X PDF on/)).toBeVisible();
  });

  it("saves a draft's file marked as a draft, and records nothing", async () => {
    const { user, dispatched, savedInvoices } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Save as" }));
    const pdf = await screen.findByRole("menuitem", { name: "PDF document" });
    expect(pdf).toHaveAccessibleDescription("Marked as a draft, with no number");
    // A draft has no number, so it cannot be an e-invoice.
    expect(screen.getAllByRole("menuitem")).toHaveLength(1);
    await user.click(pdf);

    const name = "Draft invoice for Harbor Lane Bakery (made up)";
    expect(await screen.findByText(`Saved ${SAVE_FOLDER}\\${name}.pdf`)).toBeVisible();
    expect(savedInvoices).toEqual([
      { id: "doc-draft", format: "pdf", name, label: "PDF document", record: false },
    ]);
    expect(lastOf(dispatched, "saveInvoiceFile")).toBeUndefined();
  });

  it("says why a draft's file could not be made, though the draft was saved on the way", async () => {
    let refuse: (reason: unknown) => void = () => {};
    const fileWait = new Promise<void>((_, reject) => {
      refuse = reject;
    });
    const { user, dispatched, savedInvoices } = await openBusiness({ fileWait });
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    const quantity = await screen.findByLabelText("Line 1: Quantity");
    await user.clear(quantity);
    await user.type(quantity, "4");
    await user.click(screen.getByRole("button", { name: "Save as" }));
    await user.click(await screen.findByRole("menuitem", { name: "PDF document" }));
    expect(await screen.findByText("Saved the draft.")).toBeVisible();
    expect(lastOf(dispatched, "saveInvoice")).toMatchObject({ lines: [{ quantity: "4" }] });

    refuse({ code: "print.template", message: "", details: { detail: "line 3: no such word" } });
    const why = "The template could not set the document: line 3: no such word";
    expect(await screen.findByText(why)).toBeVisible();
    expect(savedInvoices).toEqual([]);
  });

  it("is not offered for a supplier's bill, which is their paper", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Purchases" }));
    await user.click(await screen.findByRole("link", { name: "BILL-2027-0001" }));
    expect(await screen.findByRole("button", { name: "Back to a draft" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Save as" })).toBeNull();
  });
});

describe("the business's paper", () => {
  it("takes its logo from a picture, kept with the details when they are saved", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Settings" }));
    expect(await screen.findByText("No logo")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Change the details" }));
    const drawer = await screen.findByRole("dialog", { name: "Business details" });
    const inside = within(drawer);
    expect(inside.getByRole("group", { name: "Logo" })).toHaveAccessibleDescription(
      /A PNG, JPEG, GIF or WebP picture/,
    );

    // A picture chosen is shown at once, and kept only when the details are saved.
    const picture = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], "studio-logo.png", {
      type: "image/png",
    });
    await user.click(inside.getByRole("button", { name: "Choose a picture" }));
    await user.upload(chooser(drawer), picture);
    expect(await inside.findByText("studio-logo.png, kept when you save")).toBeVisible();
    expect(inside.getByRole("img", { name: "The business’s logo" })).toBeVisible();
    await user.click(inside.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Saved the business’s details.")).toBeVisible();
    expect(lastOf(dispatched, "setBusinessDetails")).toMatchObject({
      logoFile: { fileName: "studio-logo.png", content: "iVBORw==" },
    });
    // The settings show the logo kept.
    expect(await screen.findByRole("img", { name: "The business’s logo" })).toBeVisible();
    expect(screen.queryByText("No logo")).toBeNull();

    // It can be taken away again.
    await user.click(screen.getByRole("button", { name: "Change the details" }));
    const again = within(await screen.findByRole("dialog", { name: "Business details" }));
    await user.click(again.getByRole("button", { name: "Remove the logo" }));
    expect(again.getByText("No logo")).toBeVisible();
    // The keyboard's place moves to the button that is left.
    expect(again.getByRole("button", { name: "Choose a picture" })).toHaveFocus();
    await user.click(again.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(lastOf(dispatched, "setBusinessDetails")).toMatchObject({ logo: "" }),
    );
    const removed = lastOf(dispatched, "setBusinessDetails") as { logoFile?: unknown };
    expect(removed.logoFile).toBeUndefined();
  });

  it("refuses a file that is not a picture, saying why", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "Change the details" }));
    const drawer = await screen.findByRole("dialog", { name: "Business details" });
    const inside = within(drawer);
    // A picture with the wrong ending, as the stand-in judges pictures by their names.
    const notPicture = new File(["not a picture"], "logo.txt", { type: "image/png" });
    await user.upload(chooser(drawer), notPicture);
    await user.click(inside.getByRole("button", { name: "Save" }));
    expect(
      await inside.findByText(
        "logo.txt is not a picture a document can show. Use a PNG, JPEG, GIF or WebP file.",
      ),
    ).toBeVisible();
  });

  it("sets invoices with the book's own template, tried first, and goes back", async () => {
    const { user, dispatched, savedTemplates } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Settings" }));
    const section = await screen.findByRole("region", { name: "Invoice template" });
    const inside = within(section);
    expect(
      inside.getByText(
        "Invoices, credit notes and expense claims are set with the template Books comes with.",
      ),
    ).toBeVisible();

    // The built-in one is saved to start from.
    await user.click(inside.getByRole("button", { name: "Save the built-in template" }));
    expect(await screen.findByText(`Saved ${SAVE_FOLDER}\\invoice-template.typ`)).toBeVisible();
    expect(savedTemplates).toEqual([
      { kind: "invoice", builtIn: true, name: "invoice-template", label: "Typst template" },
    ]);

    // A template that fails says why, with the line, and is not kept.
    const broken = new File(['#set page(paper: "a4")\n\n#broken\n'], "broken.typ");
    await user.upload(chooser(section), broken);
    expect(
      await inside.findByText(
        "The template could not set the document: line 3: unknown variable: broken",
      ),
    ).toBeVisible();

    // One that works is kept, and named.
    const own = new File(['#set page(paper: "a4")\n'], "studio-invoice.typ");
    await user.upload(chooser(section), own);
    expect(await screen.findByText("Invoices are now set with studio-invoice.typ.")).toBeVisible();
    expect(lastOf(dispatched, "setTemplate")).toMatchObject({
      kind: "invoice",
      template: { fileName: "studio-invoice.typ", content: '#set page(paper: "a4")\n' },
    });
    expect(
      await inside.findByText(
        /set with this book’s own template, studio-invoice\.typ, brought in on 01\/15\/2027\./,
      ),
    ).toBeVisible();

    // The book's own is saved under its own name, and the built-in one taken back.
    await user.click(inside.getByRole("button", { name: "Save this book’s template" }));
    await waitFor(() =>
      expect(savedTemplates.at(-1)).toEqual({
        kind: "invoice",
        builtIn: false,
        name: "studio-invoice",
        label: "Typst template",
      }),
    );
    await user.click(inside.getByRole("button", { name: "Use the built-in template" }));
    expect(
      await screen.findByText("Invoices are set with the built-in template again."),
    ).toBeVisible();
    expect(lastOf(dispatched, "setTemplate")).toEqual({ type: "setTemplate", kind: "invoice" });
    // The button went with the book's own template; the keyboard's place moves to the heading.
    await waitFor(() =>
      expect(inside.getByRole("heading", { name: "Invoice template" })).toHaveFocus(),
    );
  });
});
