// What a page shows only at times: while no book is open, when one does not open, while something
// long is under way, once it is done, and in books that are kept another way.

import { papers } from "../support/books";
import type { At, Stop } from "./stop";

type Go = (at: At) => Promise<void>;

/** Opens the app where it has no book open. */
const noBook: Go = async ({ served, open }) => {
  await served.tell("close", {});
  await open("/");
};

const settings: Go = ({ open }) => open("/settings");

/** Lets Grev look for new versions, so that it offers the one that there is. */
const offered: Go = async (at) => {
  await at.served.tell("updates/allow", { allowed: true });
  await at.open("/");
};

const goneBack: Go = async (at) => {
  await at.served.send({
    type: "createAccount",
    name: "Boat",
    parent: "Assets",
    placeholder: false,
  });
  await settings(at);
  await at.press("Go back to an earlier copy");
  await at.page.getByRole("dialog").getByRole("radio").first().check();
};

const invoice =
  (name: string, ...names: (string | RegExp)[]): Go =>
  async (at) => {
    await at.open(`/business/invoice/${at.made[name]}`);
    for (const one of names) {
      await at.press(one);
    }
  };

const INVOICE = "/business/invoice/$id";
const PLACE = {
  folder: "C:\\Users\\Sam\\Dropbox\\Accounts of the household\\Household 2026",
  kind: "synced",
  service: "Dropbox",
};

export const states: Stop[] = [
  // While no book is open.
  { name: "No book open", changes: true, go: noBook },
  {
    name: "Starting a new book",
    shows: ["welcome/NewBookDrawer"],
    changes: true,
    go: async (at) => {
      await noBook(at);
      await at.press("Start a new book");
      await at.page.getByRole("dialog").locator("summary").first().click();
      await at.screen.settled();
    },
  },
  {
    name: "Making a book from a GnuCash file",
    shows: ["welcome/ImportDrawer"],
    changes: true,
    start: { pick: [papers.gnucash] },
    go: async (at) => {
      await noBook(at);
      await at.press("Import from GnuCash");
    },
  },
  {
    name: "What came across from a GnuCash file",
    page: "/",
    shows: ["welcome/ImportReportDrawer"],
    changes: true,
    start: { pick: [papers.gnucash] },
    go: async (at) => {
      await noBook(at);
      await at.press("Import from GnuCash");
      await at.press("Import it");
    },
  },
  {
    name: "Bringing a book back from a copy",
    shows: ["backups/BringBackDrawer"],
    changes: true,
    start: { pick: [papers.secondPlace] },
    go: async (at) => {
      await noBook(at);
      await at.press("Bring back a book from a copy");
    },
  },
  {
    name: "No copies of a book found",
    shows: ["backups/BringBackDrawer"],
    changes: true,
    start: { pick: [papers.receipts] },
    go: async (at) => {
      await noBook(at);
      await at.press("Bring back a book from a copy");
    },
  },
  {
    name: "A book being brought back",
    shows: ["backups/BringBackDrawer"],
    changes: true,
    start: { pick: [papers.secondPlace] },
    go: async (at) => {
      await at.screen.hold("backups/bring-back", "bringing");
      await noBook(at);
      await at.press("Bring back a book from a copy");
      await at.page.getByRole("dialog").getByRole("radio").first().check();
      await at.press("Bring it back");
    },
  },
  {
    name: "A book brought back",
    page: "/",
    shows: ["backups/ReturnedDrawer"],
    changes: true,
    start: { pick: [papers.secondPlace] },
    go: async (at) => {
      await noBook(at);
      await at.press("Bring back a book from a copy");
      await at.page.getByRole("dialog").getByRole("radio").first().check();
      await at.press("Bring it back");
    },
  },
  {
    name: "A book that does not open",
    book: "Damaged",
    changes: true,
    go: ({ open }) => open("/"),
  },
  {
    name: "Going back to a copy of a book that does not open",
    shows: ["backups/GoBackDrawer"],
    book: "Damaged",
    changes: true,
    go: async (at) => {
      await at.open("/");
      await at.press("Go back to a copy");
    },
  },

  // The settings, and what they do.
  {
    name: "A copy just made, and a second place for it",
    page: "/settings",
    changes: true,
    start: { pick: [papers.anotherPlace] },
    go: async (at) => {
      await at.served.tell("backups/place", {});
      await settings(at);
      await at.press("Make a copy now");
    },
  },
  {
    name: "Going back to an earlier copy",
    page: "/settings",
    shows: ["backups/GoBackDrawer"],
    changes: true,
    go: goneBack,
  },
  {
    name: "A book gone back to an earlier copy",
    page: "/settings",
    shows: ["backups/ReturnedDrawer"],
    changes: true,
    go: async (at) => {
      await goneBack(at);
      await at.press(/^Go back to/);
    },
  },
  {
    name: "Moving a book",
    page: "/settings",
    shows: ["places/MoveDrawer"],
    go: async (at) => {
      await settings(at);
      await at.press(/^Move/);
    },
  },
  {
    name: "A book being moved",
    page: "/settings",
    shows: ["places/MoveDrawer"],
    changes: true,
    go: async (at) => {
      await at.screen.hold("move", "moving");
      await settings(at);
      await at.press(/^Move/);
      await at.press("Move it");
    },
  },
  {
    name: "A book that has moved",
    page: "/settings",
    shows: ["places/MoveDrawer"],
    changes: true,
    go: async (at) => {
      await settings(at);
      await at.press(/^Move/);
      await at.press("Move it");
      await at.page.getByRole("heading", { name: "The book has moved" }).waitFor();
      await at.screen.settled();
    },
  },
  {
    name: "A book in a folder that is kept in the cloud",
    page: "/",
    go: async (at) => {
      await at.screen.answer("whereabouts", { place: PLACE, stays: false });
      await at.open("/");
    },
  },
  {
    name: "A book being checked",
    page: "/settings",
    go: async (at) => {
      await at.screen.hold("check", "check");
      await settings(at);
      await at.press("Check this book");
    },
  },
  {
    name: "A book found healthy",
    page: "/settings",
    go: async (at) => {
      await settings(at);
      await at.press("Check this book");
    },
  },
  {
    name: "Everything being taken out",
    page: "/settings",
    start: { pick: [papers.takenOut] },
    go: async (at) => {
      await at.screen.hold("export", "export");
      await settings(at);
      await at.press("Choose a folder and start");
    },
  },
  {
    // Of a smaller book, as every document and report of it is written.
    name: "Everything taken out",
    page: "/settings",
    book: "Atelier",
    changes: true,
    start: { pick: [papers.takenOut] },
    go: async (at) => {
      await settings(at);
      await at.press("Choose a folder and start");
    },
  },

  // New versions of Grev.
  {
    name: "Whether Grev may look for new versions",
    page: "/",
    start: { update: papers.offer },
    go: ({ open }) => open("/"),
  },
  {
    name: "A new version is out",
    page: "/",
    changes: true,
    start: { update: papers.offer },
    go: offered,
  },
  {
    name: "A new version, as offered",
    page: "/",
    shows: ["updates/UpdateDrawer"],
    changes: true,
    start: { update: papers.offer },
    go: async (at) => {
      await offered(at);
      await at.press("See what changed");
    },
  },
  {
    name: "A new version being fetched",
    page: "/",
    shows: ["updates/UpdateDrawer"],
    changes: true,
    start: { update: papers.offer },
    go: async (at) => {
      await at.screen.hold("updates/install", "update", { done: 26_214, all: 65_536 });
      await offered(at);
      await at.press("See what changed");
      await at.press("Install");
    },
  },
  {
    name: "A new version that is not what it should be",
    page: "/",
    shows: ["updates/UpdateDrawer"],
    changes: true,
    start: { update: papers.offerRefused },
    mayRefuse: ["update."],
    go: async (at) => {
      await offered(at);
      await at.press("See what changed");
      await at.press("Install");
    },
  },
  {
    name: "New versions, in the settings",
    page: "/settings",
    changes: true,
    start: { update: papers.offer },
    go: async (at) => {
      await offered(at);
      await settings(at);
    },
  },

  // Documents, where nothing can be read.
  {
    name: "Documents to review, reading off",
    page: "/documents",
    changes: true,
    start: { readingOff: true },
    go: async (at) => {
      await at.addDocument(papers.unread);
      await at.open("/documents");
    },
  },
  {
    name: "All documents, reading off",
    page: "/documents/all",
    changes: true,
    start: { readingOff: true },
    go: async (at) => {
      await at.addDocument(papers.unread);
      await at.open("/documents/all");
    },
  },
  {
    name: "A document, reading off",
    page: "/documents/all",
    shows: ["documents/DocumentDrawer"],
    changes: true,
    start: { readingOff: true },
    go: async (at) => {
      await at.addDocument(papers.unread);
      await at.open("/documents/all");
      await at.press(/^Open/);
    },
  },

  // Invoices in a currency that is not the book's, and tax that cannot be told of in an e-invoice.
  {
    name: "An issued invoice in another currency",
    page: INVOICE,
    book: "Atelier",
    go: invoice("dollars"),
  },
  {
    name: "Issuing an invoice in another currency",
    page: INVOICE,
    book: "Atelier",
    shows: ["business/IssueDrawer"],
    go: invoice("dollarDraft", "Issue"),
  },
  {
    name: "Issuing an invoice in another currency, no rate known",
    page: INVOICE,
    book: "Atelier",
    shows: ["business/IssueDrawer"],
    go: invoice("noRateDraft", "Issue"),
  },
  {
    name: "A draft with a cost charged on, its currency changed",
    page: INVOICE,
    book: "Atelier",
    go: async (at) => {
      await invoice("costDraft")(at);
      await at.page.getByLabel("Currency", { exact: true }).first().selectOption("USD");
      await at.screen.settled();
    },
  },
  {
    name: "Issuing an invoice whose tax is kept in dollars",
    page: INVOICE,
    book: "Overseas",
    shows: ["business/IssueDrawer"],
    go: invoice("keptInDollars", "Issue"),
  },
  {
    name: "Issuing an invoice of a business that names no country",
    page: INVOICE,
    book: "Unnamed",
    shows: ["business/IssueDrawer"],
    go: invoice("noCountry", "Issue"),
  },
  {
    name: "An invoice taxed only in part",
    page: INVOICE,
    book: "Atelier",
    go: invoice("partTaxed"),
  },
  {
    name: "The journal of invoices, some under no tax code",
    page: "/reports/business/$report",
    book: "Atelier",
    go: ({ open }) => open("/reports/business/invoice-journal?preset=last_12_months"),
  },
  {
    name: "Tax by code, in German VAT",
    page: "/reports/business/$report",
    book: "Atelier",
    go: ({ open }) => open("/reports/business/tax-by-code?preset=last_12_months"),
  },
];
