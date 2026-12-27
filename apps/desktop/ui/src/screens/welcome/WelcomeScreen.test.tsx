// The first screen as a person meets it, with a stand-in for the engine: the books opened lately,
// where a new book and one from GnuCash go, a book that does not open, and one that is brought back
// from a copy.

import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { type BackupOptions, bookCopy, FOUND, TROUBLE } from "../../test/fakeBackups";
import { fakeEngine } from "../../test/fakeEngine";
import { GNUCASH_FILE, type PlaceOptions, RECENT, SYNCED } from "../../test/fakePlaces";

async function openWelcome(backups: BackupOptions = {}, places: PlaceOptions = {}) {
  const fake = fakeEngine({ open: false, backups, places });
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await screen.findByRole("button", { name: "Bring back a book from a copy" });
  return { ...fake, user };
}

const overview = () => screen.findByRole("heading", { name: "Overview", level: 1 });

/** What the window that asks for a folder is given: its title, whether the book is moved, and where
 * it opens. */
const asksForFolder = (from: string | null) => [
  "chooseBooksPlace",
  "Choose where to keep the book",
  false,
  from,
];

describe("the books opened lately", () => {
  const recent = async () => within(await screen.findByRole("region", { name: "Opened lately" }));

  it("are named, with where they are, and one press opens one", async () => {
    const { user, places } = await openWelcome({}, { recent: RECENT });
    const books = (await recent()).getAllByRole("button");
    expect(books.map((book) => book.textContent)).toEqual([
      "HouseholdC:\\Users\\Sam\\Grev\\Household",
      "WorkshopE:\\Books\\WorkshopThe disk it is on is not connected.",
    ]);

    await user.click((await recent()).getByRole("button", { name: /^Household/ }));

    expect(await overview()).toBeVisible();
    expect(places.asked).toEqual([["openRecentBook", "one"]]);
  });

  it("are not spoken of where there are none", async () => {
    await openWelcome();

    expect(screen.queryByText("Opened lately")).not.toBeInTheDocument();
  });

  it("lead to what to do about one that does not open, which is then named once", async () => {
    const { user, engine } = await openWelcome({}, { recent: RECENT });
    const workshop = { ...TROUBLE, name: "Workshop", folder: "E:\\Books\\Workshop", gone: true };
    engine.openRecentBook = async () => ({ ...(await engine.session()), trouble: workshop });

    await user.click((await recent()).getByRole("button", { name: /^Workshop/ }));

    const trouble = within(await screen.findByRole("region", { name: "“Workshop” did not open" }));
    expect(trouble.getByRole("button", { name: "Try again" })).toBeVisible();
    expect((await recent()).getAllByRole("button")).toHaveLength(1);
  });
});

describe("where a new book goes", () => {
  async function start(options: PlaceOptions = {}) {
    const opened = await openWelcome({}, options);
    await opened.user.click(screen.getByRole("button", { name: "Start a new book" }));
    const form = within(await screen.findByRole("dialog", { name: "Start a new book" }));
    await opened.user.type(form.getByRole("textbox", { name: "Name" }), "Workshop");
    return {
      ...opened,
      form,
      where: within(form.getByRole("group", { name: "Where to keep it" })),
    };
  }
  const create = { name: "Create the book" };

  it("is shown, and another place can be chosen", async () => {
    const { user, form, where, places } = await start();
    expect(await where.findByText("C:\\Users\\Sam\\Grev")).toBeVisible();

    await user.click(where.getByRole("button", { name: "Choose another place" }));
    expect(await where.findByText("D:\\Accounts")).toBeVisible();
    expect(where.queryByText("C:\\Users\\Sam\\Grev")).not.toBeInTheDocument();
    await user.click(form.getByRole("button", create));

    expect(await overview()).toBeVisible();
    expect(places.asked).toEqual([
      asksForFolder("C:\\Users\\Sam\\Grev"),
      ["createBook", expect.objectContaining({ name: "Workshop" }), "D:\\Accounts"],
    ]);
  });

  it("is warned about, before anything is made, if a service keeps it in the cloud", async () => {
    const { user, form, where, places } = await start({ chosen: SYNCED });
    await where.findByText("C:\\Users\\Sam\\Grev");
    expect(where.queryByText(/in the cloud/)).not.toBeInTheDocument();
    await user.click(where.getByRole("button", { name: "Choose another place" }));

    expect(
      await where.findByText(/^Dropbox keeps this folder in the cloud, which can damage a book/),
    ).toBeVisible();
    // It is their book, and theirs to say.
    expect(places.asked).toHaveLength(1);
    await user.click(form.getByRole("button", create));
    expect(await overview()).toBeVisible();
  });

  it("cannot be on a network: that is said, and the place stays what it was", async () => {
    const { user, where, places } = await start();
    await where.findByText("C:\\Users\\Sam\\Grev");
    const folder = "\\\\server\\books";
    places.refusals.chooseBooksPlace = {
      code: "place.network",
      message: "network",
      details: { folder },
    };
    await user.click(where.getByRole("button", { name: "Choose another place" }));

    expect(await where.findByRole("alert")).toHaveTextContent(
      `${folder} is on a network, where a book can be damaged. Choose a folder on this computer.`,
    );
    expect(where.getByText("C:\\Users\\Sam\\Grev")).toBeVisible();
  });

  it("stays what it was if no folder is chosen", async () => {
    const { user, where, places } = await start({ chosen: null });
    await user.click(await where.findByRole("button", { name: "Choose another place" }));

    await waitFor(() => expect(places.asked).toHaveLength(1));
    expect(where.getByText("C:\\Users\\Sam\\Grev")).toBeVisible();
    expect(where.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("has to be chosen where none can be suggested", async () => {
    const { user, form, where } = await start({ suggested: null });
    expect(await where.findByText("Choose a place for it on this computer.")).toBeVisible();
    expect(form.getByRole("button", create)).toBeDisabled();

    await user.click(where.getByRole("button", { name: "Choose a place" }));

    expect(await where.findByText("D:\\Accounts")).toBeVisible();
    expect(form.getByRole("button", create)).toBeEnabled();
  });

  it("is spoken of again if the book could not be made there", async () => {
    const { user, form, where, places } = await start();
    await where.findByText("C:\\Users\\Sam\\Grev");
    places.refusals.createBook = {
      code: "place.reserved",
      message: "reserved",
      details: { folder: "C:\\Users\\Sam\\Grev" },
    };
    await user.click(form.getByRole("button", create));

    expect(await form.findByRole("alert")).toHaveTextContent(/is deleted if Grev is uninstalled/);
    expect(form.getByRole("textbox", { name: "Name" })).toHaveValue("Workshop");
  });
});

describe("a book from GnuCash", () => {
  async function choose(options: PlaceOptions = {}) {
    const opened = await openWelcome({}, options);
    await opened.user.click(screen.getByRole("button", { name: "Import from GnuCash" }));
    return opened;
  }
  const drawer = async () =>
    within(await screen.findByRole("dialog", { name: "Import from GnuCash" }));

  it("is made from the file chosen, where it is to go, and says what came across", async () => {
    const { user, places } = await choose();
    const form = await drawer();
    expect(form.getByText("Household.gnucash")).toBeVisible();
    expect(await form.findByText("C:\\Users\\Sam\\Grev")).toBeVisible();

    await user.click(form.getByRole("button", { name: "Import it" }));

    expect(await screen.findByRole("dialog", { name: /^Imported/ })).toBeVisible();
    expect(places.asked).toEqual([
      ["chooseImportFile", "Choose a GnuCash file"],
      ["importBook", GNUCASH_FILE.path, "C:\\Users\\Sam\\Grev"],
    ]);
  });

  it("is not asked about if no file is chosen", async () => {
    const { places } = await choose({ file: null });

    await waitFor(() => expect(places.asked).toHaveLength(1));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("cannot be left half done, and says why it could not be made", async () => {
    let finish = () => {};
    const { user, places } = await choose({
      holds: {
        importBook: new Promise((resolve) => {
          finish = resolve;
        }),
      },
    });
    const form = await drawer();
    await form.findByText("C:\\Users\\Sam\\Grev");
    await user.click(form.getByRole("button", { name: "Import it" }));
    expect(await form.findByText("Importing. A large book takes a few seconds.")).toBeVisible();
    await user.keyboard("{Escape}");
    for (const name of ["Cancel", "Choose another file", "Choose another place"]) {
      expect(form.getByRole("button", { name })).toBeDisabled();
    }

    places.refusals.importBook = {
      code: "store.io",
      message: "full",
      details: { file: "C:\\Users\\Sam\\Grev\\Household\\book.db", reason: "full" },
    };
    await act(async () => finish());
    expect(await form.findByRole("alert")).toHaveTextContent("The disk is full.");
    // Another file starts afresh.
    await user.click(form.getByRole("button", { name: "Choose another file" }));
    await waitFor(() => expect(form.queryByRole("alert")).not.toBeInTheDocument());
    await user.click(form.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});

describe("a book that does not open", () => {
  it("is named, with where it is and why, and is tried again", async () => {
    const { user, backups } = await openWelcome({ trouble: TROUBLE });
    const trouble = within(screen.getByRole("region", { name: "“Household” did not open" }));
    expect(trouble.getByRole("alert")).toHaveTextContent(
      "The book’s file is damaged and cannot be read.",
    );
    expect(trouble.getByText("It is in D:\\Books\\Household")).toBeVisible();
    // Another book can still be opened.
    expect(screen.getByRole("heading", { name: "Or go on with another book" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Open a book" })).toBeEnabled();

    await user.click(trouble.getByRole("button", { name: "Try again" }));

    expect(await overview()).toBeVisible();
    expect(backups.asked).toEqual([["retryBook"]]);
  });

  it("says so when it still does not open", async () => {
    const { user, engine } = await openWelcome({ trouble: TROUBLE });
    // Tried again, it is found as it was.
    engine.retryBook = () => engine.session();

    await user.click(screen.getByRole("button", { name: "Try again" }));

    expect(await screen.findByText("It still does not open.")).toBeVisible();
  });

  it("may be on a disk that is not there", async () => {
    await openWelcome({ trouble: { ...TROUBLE, gone: true, copies: [] } });

    expect(screen.getByRole("alert")).toHaveTextContent(
      "There is no book in D:\\Books\\Household now. If it is on a disk that is not connected, connect that first.",
    );
    expect(screen.queryByRole("button", { name: "Go back to a copy" })).not.toBeInTheDocument();
  });

  it("was left as it was if no copy could be made of it first", async () => {
    await openWelcome({
      trouble: {
        ...TROUBLE,
        error: {
          code: "backup.failed",
          message: "no copy",
          details: { folder: "D:\\Books\\Household\\backups", reason: "full" },
        },
      },
    });

    expect(screen.getByRole("alert")).toHaveTextContent(
      "No copy of the book could be made in D:\\Books\\Household\\backups: the disk is full.",
    );
    expect(screen.getByText(/the book was left as it was\.$/)).toBeVisible();
  });

  it("is offered what helps first: a copy of a damaged file, or else another try", async () => {
    const offered = () =>
      within(screen.getByRole("region", { name: "“Household” did not open" }))
        .getAllByRole("button")
        .map((button) => button.textContent);
    const copy = "Go back to a copy";
    const secondPlace = "Bring it back from its second place";
    const damaged = { ...TROUBLE, secondPlace: "E:\\Copies\\Household" };
    await openWelcome({ trouble: damaged });
    expect(offered()).toEqual([copy, secondPlace, "Try again", "Put it away"]);
    expect(screen.getByRole("button", { name: copy })).toHaveClass("btn-primary");
    cleanup();

    const inUse = { code: "book.in_use", message: "in use", details: {} };
    await openWelcome({ trouble: { ...damaged, error: inUse } });
    expect(offered()).toEqual(["Try again", copy, secondPlace, "Put it away"]);
    expect(screen.getByRole("button", { name: "Try again" })).toHaveClass("btn-primary");
  });

  it("is taken back to one of its copies", async () => {
    const { user, backups } = await openWelcome({
      trouble: TROUBLE,
      aside: "D:\\Books\\Household\\damaged",
    });
    await user.click(screen.getByRole("button", { name: "Go back to a copy" }));
    const drawer = within(
      await screen.findByRole("dialog", { name: "Go back to an earlier copy" }),
    );
    expect(drawer.getByText(/The files that did not open are kept as well/)).toBeVisible();
    await user.click(drawer.getByRole("button", { name: /^Go back to Dec 20, 2026/ }));

    expect(
      await screen.findByRole("dialog", { name: "The book is back to an earlier copy" }),
    ).toHaveTextContent("The files of the book that did not open are kept in D:\\Books");
    expect(backups.asked).toEqual([["goBack", "by-hand"]]);
  });

  it("is brought back from its second place", async () => {
    const { user, backups } = await openWelcome({
      trouble: { ...TROUBLE, gone: true, copies: [], secondPlace: "E:\\Copies\\Household" },
    });
    await user.click(screen.getByRole("button", { name: "Bring it back from its second place" }));

    expect(
      await screen.findByRole("dialog", { name: "Bring back a book from a copy" }),
    ).toBeVisible();
    expect(backups.asked).toEqual([
      ["findBackups", "E:\\Copies\\Household", "Choose the folder that holds the copies"],
    ]);
  });

  it("is put away, and then nothing more is said of it", async () => {
    const { user } = await openWelcome({ trouble: TROUBLE });
    await user.click(screen.getByRole("button", { name: "Put it away" }));

    expect(
      await screen.findByRole("heading", { name: "Open a book or start a new one" }),
    ).toBeVisible();
    expect(screen.queryByText("“Household” did not open")).not.toBeInTheDocument();
  });
});

describe("bringing back a book from a copy", () => {
  async function look(options: BackupOptions = {}) {
    const opened = await openWelcome(options);
    await opened.user.click(screen.getByRole("button", { name: "Bring back a book from a copy" }));
    return opened;
  }
  const drawer = async () =>
    within(await screen.findByRole("dialog", { name: "Bring back a book from a copy" }));

  it("makes a book from the copy chosen, opens it, and names what is missing", async () => {
    const { user, backups } = await look({
      missing: [
        { title: "", fileName: "lease.pdf" },
        { title: "Boiler manual", fileName: "boiler.pdf" },
      ],
    });
    const choice = await drawer();
    expect(choice.getByText("Found in E:\\Copies")).toBeVisible();
    const copies = within(choice.getByRole("group", { name: "Household, with 2 documents" }));
    expect(copies.getByRole("radio", { name: /^Dec 24, 2026/ })).toBeChecked();
    await user.click(copies.getByRole("radio", { name: /^Dec 20, 2026/ }));
    // It goes where a new book would, and stays there if no other place is chosen.
    const where = within(choice.getByRole("group", { name: "Where to keep it" }));
    expect(await where.findByText("C:\\Users\\Sam\\Grev")).toBeVisible();
    await user.click(where.getByRole("button", { name: "Choose another place" }));
    expect(await where.findByText("D:\\Accounts")).toBeVisible();
    await user.click(choice.getByRole("button", { name: "Bring it back" }));

    const told = await screen.findByRole("dialog", { name: "“Household” is back" });
    expect(backups.asked).toEqual([
      ["findBackups", null, "Choose the folder that holds the copies"],
      ["bringBackBook", { folder: "E:\\Copies\\Household", name: "by-hand" }, "D:\\Accounts"],
    ]);
    expect(
      within(told).getByText(/^The book is as it was on Dec 20, 2026.*, with 2 transactions\.$/),
    ).toBeVisible();
    expect(within(told).getByText("D:\\Accounts\\Household")).toBeVisible();
    expect(within(told).getByText("2 documents came with it.")).toBeVisible();
    const missing = within(
      within(told).getByRole("region", { name: "2 documents’ files are missing" }),
    );
    expect(missing.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "lease.pdf",
      "Boiler manualboiler.pdf",
    ]);
    expect(missing.getByText(/their files were not with the copies/)).toBeVisible();

    // It has no second place yet.
    await user.click(within(told).getByRole("link", { name: "Choose a second place for them" }));
    expect(await screen.findByRole("heading", { name: "Settings", level: 1 })).toBeVisible();
  });

  it("tells copies of several books apart, and has one choice among them all", async () => {
    const { user } = await look({
      found: {
        folder: "E:\\Copies",
        books: [
          ...FOUND.books,
          {
            folder: "E:\\Copies\\Workshop",
            name: "Workshop",
            documents: 0,
            copies: [bookCopy("latest", "2026-12-23T17:00:00Z")],
          },
        ],
      },
    });
    const choice = await drawer();
    const workshop = within(choice.getByRole("group", { name: "Workshop" }));
    await user.click(workshop.getByRole("radio"));

    // Both books have a copy of the same name.
    expect(workshop.getByRole("radio")).toBeChecked();
    expect(choice.getByRole("radio", { name: /^Dec 24, 2026/ })).not.toBeChecked();
  });

  it("says how far it has got, and cannot be left half done", async () => {
    let finish = () => {};
    const { user, backups } = await look({
      holds: {
        bringBackBook: new Promise((resolve) => {
          finish = resolve;
        }),
      },
    });
    const choice = await drawer();
    await choice.findByText("C:\\Users\\Sam\\Grev");
    await user.click(choice.getByRole("button", { name: "Bring it back" }));
    expect(
      await choice.findByRole("progressbar", { name: "Bringing back the book" }),
    ).toBeVisible();

    act(() => backups.announceBrought({ done: 1, all: 2 }));
    expect(
      choice.getByRole("progressbar", { name: "Bringing back its documents" }),
    ).toHaveAttribute("value", "1");
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Bring back a book from a copy" })).toBeVisible();
    await act(async () => finish());
    expect(await screen.findByRole("dialog", { name: "“Household” is back" })).toBeVisible();
  });

  it("changes nothing until it is asked to", async () => {
    const { user, backups } = await look();
    const choice = await drawer();
    await user.click(choice.getByRole("button", { name: "Cancel" }));
    expect(backups.asked).toHaveLength(1);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Open a book" })).toBeVisible();
  });

  it("says when a folder has no copies in it, and looks in another", async () => {
    const { user, backups } = await look({ found: { folder: "E:\\Photos", books: [] } });
    const choice = await drawer();
    expect(choice.getByText("There are no copies of a book in E:\\Photos")).toBeVisible();
    expect(choice.queryByRole("button", { name: "Bring it back" })).not.toBeInTheDocument();
    expect(choice.queryByText("Where to keep it")).not.toBeInTheDocument();

    await user.click(choice.getByRole("button", { name: "Look in another folder" }));
    await waitFor(() => expect(backups.asked).toHaveLength(2));
  });

  it("stays on the first screen if no folder is chosen to look in", async () => {
    const { backups } = await look({ found: null });

    await waitFor(() => expect(backups.asked).toHaveLength(1));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("says why it could not be done", async () => {
    const { user, backups } = await look();
    const choice = await drawer();
    backups.refusals.bringBackBook = {
      code: "backup.unreadable",
      message: "unreadable",
      details: { file: "E:\\Copies\\Household\\backups\\x.db", reason: "damaged" },
    };
    await choice.findByText("C:\\Users\\Sam\\Grev");
    await user.click(choice.getByRole("button", { name: "Bring it back" }));

    expect(await choice.findByRole("alert")).toHaveTextContent(
      "That copy cannot be read, so it was not used. Choose another one.",
    );
  });
});
