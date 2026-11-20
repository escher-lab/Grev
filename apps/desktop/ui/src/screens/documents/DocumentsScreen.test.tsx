// The documents screens as a person meets them, with a stand-in for the engine: what waits to
// be reviewed, adding files, a document in full, and the documents a transaction keeps.

import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openDocuments() {
  const fake = fakeEngine();
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: /^Documents/ }));
  expect(await screen.findByRole("heading", { name: "Documents", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const rowFor = (title: string) => screen.findByRole("row", { name: new RegExp(title) });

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

    const receipt = await rowFor("corner-grocer.pdf");
    expect(within(receipt).getByText("To review")).toBeVisible();
    expect(within(receipt).getByText("Receipt")).toBeVisible();
    expect(within(receipt).getByText(/Corner Grocer/)).toBeVisible();
    expect(screen.queryByRole("row", { name: /Electricity/ })).toBeNull();

    await user.click(receipt);
    await user.keyboard("f");
    await waitFor(() => expect(dispatched).toContainEqual({ type: "fileDocuments", ids: ["d1"] }));
    expect(await screen.findByText("Filed 1 document")).toBeVisible();
    await waitFor(() => expect(screen.queryByRole("row", { name: /corner-grocer/ })).toBeNull());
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
    expect(await rowFor("one.pdf")).toBeVisible();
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
    const { user, dispatched } = await openDocuments();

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

    await user.selectOptions(screen.getByLabelText("Kind of document"), "Invoice");
    await waitFor(() => expect(screen.queryByRole("row", { name: /corner-grocer/ })).toBeNull());
    expect(await rowFor("Electricity, October")).toBeVisible();
  });
});

describe("what reading found", () => {
  it("shows an e-invoice's pages one at a time, the text read and its own data", async () => {
    const { user } = await openDocuments();
    await user.click(screen.getByRole("link", { name: "All documents" }));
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
    expect(within(found).getByRole("button", { name: "Next page" })).toBeDisabled();

    expect(within(found).getByRole("heading", { name: "From the e-invoice" })).toBeVisible();
    expect(within(found).getByText("Bright Power Ltd")).toBeVisible();
    expect(within(found).getAllByText("INV-2026-1107")[0]).toBeVisible();
    expect(within(found).getByText("GB33QQQQ99012312345678")).toBeVisible();

    await user.click(within(found).getByText("Text read from it"));
    expect(within(found).getByText(/Total due 80.00/)).toBeVisible();
  });

  it("says why a document could not be read, and reads it again", async () => {
    const { user, dispatched } = await openDocuments();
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
    await openDocuments();
    const receipt = await rowFor("corner-grocer.pdf");
    await waitFor(() => expect(receipt.querySelector("img.document-thumb")).not.toBeNull());
    const photo = await rowFor("photo.jpg");
    expect(within(photo).getByText("Not read")).toBeVisible();
    expect(photo.querySelector("img.document-thumb")).toBeNull();
  });
});

describe("a transaction's documents", () => {
  it("lists the receipt kept with it and links one waiting for review", async () => {
    const fake = fakeEngine();
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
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
