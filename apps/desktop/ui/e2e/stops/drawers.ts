// Every drawer, question and menu over a page of an open book. `complete.spec.ts` holds them against
// the app's source.

import { papers } from "../support/books";
import type { At, Stop } from "./stop";

type Go = (at: At) => Promise<void>;

const page =
  (path: string): Go =>
  ({ open }) =>
    open(path);
const account =
  (path: string, more = ""): Go =>
  ({ open, made }) =>
    open(`/account/${made[path]}${more}`);
const invoice =
  (name: string): Go =>
  ({ open, made }) =>
    open(`/business/invoice/${made[name]}`);

/** Goes to a page and presses these, one after the other. */
const press =
  (go: Go, ...names: (string | RegExp)[]): Go =>
  async (at) => {
    await go(at);
    for (const name of names) {
      await at.press(name);
    }
  };

/** Then chooses this entry of the menu that has opened. */
const choose =
  (go: Go, name: string | RegExp): Go =>
  async (at) => {
    await go(at);
    await at.choose(name);
  };

/** Then gives the drawer a file, as if it had been chosen in a window. */
const give =
  (go: Go, file: string): Go =>
  async (at) => {
    await go(at);
    await at.page.locator("input[type=file]").last().setInputFiles(file);
    await at.screen.settled();
  };

/** Then ticks the first row of the table. */
const tick =
  (go: Go, table = "tbody"): Go =>
  async (at) => {
    await go(at);
    await at.page.locator(table).getByRole("checkbox").first().check();
    await at.screen.settled();
  };

/**
 * Then chooses the first or the last row of the table, and presses a key. A register opens at its last
 * rows, and as it scrolls from there to the first it draws others in their place.
 */
const key =
  (go: Go, name: string, which: "first" | "last" = "first"): Go =>
  async (at) => {
    await go(at);
    await at.page
      .locator("tbody tr[data-row-index]")
      [which]()
      .click({ position: { x: 90, y: 12 } });
    await at.screen.settled();
    await at.page.keyboard.press(name);
    await at.screen.settled();
  };

const CHECKING = "Assets:Current:Checking";
const BUSINESS_CHECKING = "Assets:Current:Business checking";
const SAVINGS = "Assets:Current:Savings";
const SHARES = "Assets:Investments:Brokerage:AMIN";

const REGISTER = "/account/$accountId";
const RECONCILE = "/account/$accountId/reconcile";
const INVOICE = "/business/invoice/$id";
const PRICE_HISTORY = "/investments/prices/$commodity";

/** Only what has been reconciled, of an account that has some of it. */
const reconciled: Go = async (at) => {
  await account(SAVINGS)(at);
  await at.page.getByRole("searchbox").first().fill("state:reconciled");
  // The engine is asked a moment after the typing ends.
  await at.page.getByText(/^Showing \d+ of \d+$/).waitFor();
  await at.screen.settled();
};

const prices: Go = async ({ open, page, screen }) => {
  await open("/investments/prices");
  await page.getByRole("link", { name: "Prices of AMIN" }).click();
  await page.getByRole("heading", { level: 2, name: "Prices of AMIN" }).waitFor();
  await screen.settled();
};

const unusedJob: Go = async ({ open, page, screen }) => {
  await open("/business/jobs");
  await page
    .getByRole("row", { name: /Spring catalogue/ })
    .getByRole("link")
    .first()
    .click();
  await page.getByRole("heading", { level: 1, name: /Spring catalogue/ }).waitFor();
  await screen.settled();
};

/** A contact that nothing names, on their own page. */
const unusedContact: Go = async ({ open, page, screen }) => {
  await open("/business/contacts");
  await page.getByRole("link", { name: "Fernhill Ceramics" }).first().click();
  await page.getByRole("heading", { level: 1, name: "Fernhill Ceramics" }).waitFor();
  await screen.settled();
};

/** A security that nothing holds, on its own page. */
const unusedSecurity: Go = async ({ open, served }) => {
  const { securities } = await served.ask({ type: "securities" });
  const unused = securities.find((security) => security.commodity.code === "TRLW");
  await open(`/investments/security/${unused?.commodity.id}`);
};

const savedReport: Go = async ({ open, page, made, screen }) => {
  await open(`/reports/saved/${made.savedReport}`);
  await page.getByRole("heading", { level: 1, name: "The last twelve months" }).waitFor();
  await screen.settled();
};
const savedMenu = press(savedReport, /saved report/i);

/** What is still to be typed of a trade, which the drawer has the engine say. */
const NEEDS = ["trade.needs"];
/** The engine changes nothing that is reconciled until it is told to, which is what is then asked. */
const RECONCILED = ["transaction.reconciled"];

/** A sale of some shares, with its figures typed. */
const sale: Go = async (at) => {
  await press(account(SHARES), "Enter a trade")(at);
  const drawer = at.page.getByRole("dialog");
  await drawer.getByLabel("What happened").selectOption("sell");
  await drawer.getByLabel("Shares", { exact: true }).fill("5");
  await drawer.getByLabel(/^Price/).fill("22.10");
  // What it would enter is worked out a moment after the typing ends.
  await drawer.getByText("The oldest shares are sold first.").waitFor();
  await at.screen.settled();
};

export const drawers: Stop[] = [
  // The bar.
  {
    name: "The menu More",
    page: "/",
    shows: ["app/MoreMenu"],
    go: press(page("/"), "More"),
  },
  {
    name: "The menu of sections",
    page: "/",
    shows: ["app/Sections"],
    below: 848,
    go: press(page("/"), /^Sections/),
  },
  {
    name: "Before undoing what has gone out",
    page: "/",
    shows: ["app/UndoRedo: undo.ask.title"],
    changes: true,
    go: async (at) => {
      await at.served.send({ type: "markSent", id: at.made.issued ?? "", note: "" });
      await press(page("/"), "Undo")(at);
    },
  },
  {
    name: "About Grev",
    page: "/",
    shows: ["welcome/AboutDrawer"],
    go: choose(press(page("/"), "More"), "About Grev"),
  },
  {
    name: "About Grev, a part of what others made open",
    page: "/",
    shows: ["welcome/AboutDrawer"],
    go: async (at) => {
      await choose(press(page("/"), "More"), "About Grev")(at);
      await at.page.getByRole("dialog").locator("summary").first().click();
      await at.screen.settled();
    },
  },

  // Accounts.
  {
    name: "Adding an account",
    page: "/accounts",
    shows: ["accounts/AccountDrawer"],
    go: press(page("/accounts"), "Add account"),
  },
  {
    name: "Changing an account",
    page: "/accounts",
    shows: ["accounts/AccountDrawer"],
    go: press(page("/accounts"), /^Edit .*Checking$/),
  },
  {
    name: "Before deleting an account",
    page: "/accounts",
    shows: ["accounts/AccountForm: accountDrawer.confirm.title"],
    go: press(page("/accounts"), /^Edit .*Museums$/, "Delete account"),
  },

  // A register.
  {
    name: "The menu Export",
    page: REGISTER,
    shows: ["components/ExportMenu"],
    go: press(account(CHECKING), "Export"),
  },
  {
    name: "A transaction and its history",
    page: REGISTER,
    shows: ["register/TransactionDrawer"],
    go: key(account(CHECKING), "h", "last"),
  },
  {
    // What it says may be changed at any time. How much it was is asked about first.
    name: "Changing a reconciled transaction",
    page: REGISTER,
    shows: ["register/Editor: confirm.reconciled.title"],
    mayRefuse: RECONCILED,
    go: async (at) => {
      await key(reconciled, "Enter", "last")(at);
      await at.page.getByRole("textbox", { name: "In", exact: true }).first().fill("8123.45");
      await at.press("Save");
    },
  },
  {
    name: "Deleting a reconciled transaction",
    page: REGISTER,
    shows: ["register/RegisterTable: confirm.reconciled.title"],
    mayRefuse: RECONCILED,
    go: key(reconciled, "Delete", "last"),
  },
  {
    name: "Entering a trade",
    page: REGISTER,
    shows: ["investments/TradeDrawer"],
    mayRefuse: NEEDS,
    go: press(account(SHARES), "Enter a trade"),
  },
  {
    name: "Entering a sale",
    page: REGISTER,
    shows: ["investments/TradeDrawer"],
    mayRefuse: NEEDS,
    go: sale,
  },
  {
    name: "Entering a spin-off",
    page: REGISTER,
    shows: ["investments/TradeDrawer"],
    mayRefuse: NEEDS,
    go: async (at) => {
      await press(account(SHARES), "Enter a trade")(at);
      await at.page.getByRole("dialog").getByLabel("What happened").selectOption("spin_off");
      await at.screen.settled();
    },
  },

  // Reconciling.
  {
    name: "Adding an adjustment",
    page: RECONCILE,
    shows: ["reconcile/AdjustmentDialog"],
    go: async (at) => {
      await account(BUSINESS_CHECKING, "/reconcile")(at);
      await at.page.getByLabel("Closing balance").fill("1234.56");
      await at.press("Add an adjustment");
    },
  },
  {
    name: "Before leaving what is ticked",
    page: RECONCILE,
    after: REGISTER,
    shows: ["reconcile/ReconcileForm: reconcile.leave.title"],
    go: async (at) => {
      await account(BUSINESS_CHECKING, "/reconcile")(at);
      // The row is what is pressed; its box only shows that it is ticked.
      await at.page.locator("tr.reconcile-row").first().click();
      await at.page.getByRole("link", { name: "Back to the register" }).click();
      await at.screen.settled();
    },
  },
  {
    name: "Before reopening a reconciliation",
    page: RECONCILE,
    shows: ["reconcile/PastReconciliations: reconcile.reopen.title"],
    go: press(account(SAVINGS, "/reconcile"), /^Reopen/),
  },

  // The inbox.
  {
    name: "Importing a statement, no file chosen",
    page: "/inbox",
    shows: ["inbox/ImportDrawer"],
    go: press(page("/inbox"), "Import a statement"),
  },
  {
    name: "Importing a statement from a bank's own file",
    page: "/inbox",
    shows: ["inbox/ImportDrawer"],
    go: give(press(page("/inbox"), "Import a statement"), papers.otherStatement),
  },
  {
    name: "Importing a statement from a CSV file",
    page: "/inbox",
    shows: ["inbox/ImportDrawer"],
    go: give(press(page("/inbox"), "Import a statement"), papers.statement),
  },
  {
    name: "A line of the inbox",
    page: "/inbox",
    shows: ["inbox/LineDrawer"],
    go: key(page("/inbox"), "i"),
  },
  {
    name: "A new rule",
    page: "/inbox/rules",
    shows: ["inbox/RuleDrawer"],
    go: press(page("/inbox/rules"), "New rule"),
  },
  {
    name: "Changing a rule",
    page: "/inbox/rules",
    shows: ["inbox/RuleDrawer"],
    go: press(page("/inbox/rules"), "Change “Coffee”"),
  },
  {
    name: "Before deleting a rule",
    page: "/inbox/rules",
    shows: ["inbox/RuleForm: rule.confirm.title"],
    go: press(page("/inbox/rules"), "Change “Coffee”", "Delete rule"),
  },
  {
    name: "Renaming a saved layout",
    page: "/inbox/statements",
    go: press(page("/inbox/statements"), /^Rename/),
  },
  {
    name: "Before deleting a saved layout",
    page: "/inbox/statements",
    shows: ["inbox/Layouts: statements.layouts.confirm.title"],
    go: press(page("/inbox/statements"), /^Delete/),
  },

  // Schedules and budgets.
  {
    name: "A new schedule",
    page: "/schedules",
    shows: ["schedules/ScheduleDrawer"],
    go: press(page("/schedules"), "New schedule"),
  },
  {
    name: "Changing a schedule",
    page: "/schedules",
    shows: ["schedules/ScheduleDrawer"],
    go: press(page("/schedules"), "Change “Home insurance”"),
  },
  {
    name: "Before deleting a schedule",
    page: "/schedules",
    shows: ["schedules/ScheduleForm: schedule.confirm.title"],
    go: press(page("/schedules"), "Change “Home insurance”", "Delete schedule"),
  },
  {
    name: "A new budget",
    page: "/budgets",
    shows: ["budgets/BudgetDrawer"],
    go: press(page("/budgets"), "New budget"),
  },
  {
    name: "Before deleting a budget",
    page: "/budgets",
    shows: ["budgets/BudgetForm: budget.confirm.title"],
    go: press(page("/budgets"), "Change budget", "Delete budget"),
  },
  {
    name: "Planning an account",
    page: "/budgets",
    shows: ["budgets/PlanDrawer"],
    go: press(page("/budgets"), "Plan an account"),
  },
  {
    name: "Changing an account's plan",
    page: "/budgets",
    shows: ["budgets/PlanDrawer"],
    go: press(
      ({ open, made }) => open(`/budgets?budget=${made.budget}`),
      /^Change the plan for .*Groceries$/,
    ),
  },

  // Documents.
  {
    name: "A document",
    page: "/documents/all",
    shows: ["documents/DocumentDrawer"],
    go: press(page("/documents/all"), /^Open/),
  },
  {
    name: "Before deleting a document",
    page: "/documents/all",
    shows: ["documents/DocumentForm: document.confirmDelete.title"],
    go: press(page("/documents/all"), /^Open/, "Delete"),
  },
  {
    name: "Before deleting the documents chosen",
    page: "/documents/all",
    shows: ["documents/DocumentsScreen: documents.confirmDelete.title"],
    go: press(tick(page("/documents/all")), /^Delete \d+$/),
  },
  {
    name: "Before removing files for good",
    page: "/documents/keeping",
    shows: ["documents/LooseFiles: keeping.confirmRemove.title"],
    go: press(tick(page("/documents/keeping")), /^Remove \d+ files? for good$/),
  },

  // Investments.
  {
    name: "Investment settings",
    page: "/investments",
    shows: ["investments/SettingsDrawer"],
    go: press(page("/investments"), "Investment settings"),
  },
  {
    name: "Adding a security",
    page: "/investments/securities",
    shows: ["investments/SecurityDrawer"],
    go: press(page("/investments/securities"), "Add a security"),
  },
  {
    name: "Changing a security",
    page: "/investments/securities",
    shows: ["investments/SecurityDrawer"],
    go: press(page("/investments/securities"), "Change AMIN"),
  },
  {
    name: "Before deleting a security",
    page: "/investments/securities",
    shows: ["investments/SecurityForm: security.confirm.title"],
    go: press(page("/investments/securities"), "Change TRLW", "Delete"),
  },
  {
    name: "Before deleting a security from its own page",
    page: "/investments/security/$security",
    after: "/investments/securities",
    shows: ["investments/SecurityForm: security.confirm.title"],
    go: press(unusedSecurity, "Change details", "Delete"),
  },
  {
    name: "Prices from the internet",
    page: "/investments/prices",
    shows: ["investments/FetchDrawer"],
    go: press(page("/investments/prices"), "Prices from the internet"),
  },
  {
    name: "Before forgetting the key to a price service",
    page: "/investments/prices",
    shows: ["investments/FetchForm: fetch.key.confirm.title"],
    changes: true,
    go: async (at) => {
      await press(page("/investments/prices"), "Prices from the internet")(at);
      // It is ticked once the engine has said so, and not at once.
      await at.page.getByRole("dialog").getByRole("checkbox").first().click();
      await at.screen.settled();
      await at.page.getByRole("textbox", { name: "EODHD key" }).fill("made-up-key");
      await at.press("Save the key");
      await at.press("Forget");
    },
  },
  {
    name: "Importing prices, no file chosen",
    page: "/investments/prices",
    shows: ["investments/ImportPricesDrawer"],
    go: press(page("/investments/prices"), "Import prices"),
  },
  {
    name: "Importing prices from a file",
    page: "/investments/prices",
    shows: ["investments/ImportPricesDrawer"],
    go: give(press(page("/investments/prices"), "Import prices"), papers.prices),
  },
  {
    name: "Adding a price",
    page: PRICE_HISTORY,
    shows: ["investments/PriceDrawer"],
    go: press(prices, "Add a price"),
  },
  {
    name: "Changing a price",
    page: PRICE_HISTORY,
    shows: ["investments/PriceDrawer"],
    go: press(prices, /^Change the price of/),
  },
  {
    name: "Before deleting a price",
    page: PRICE_HISTORY,
    shows: ["investments/PriceHistoryScreen: priceHistory.confirm.title"],
    go: press(prices, /^Delete the price of/),
  },

  // The business.
  {
    name: "A new invoice",
    page: "/business",
    shows: ["business/NewInvoiceDrawer"],
    go: press(page("/business"), "New invoice"),
  },
  {
    name: "Recording a payment",
    page: INVOICE,
    shows: ["business/PaymentDrawer"],
    go: press(invoice("issued"), "Record a payment"),
  },
  {
    name: "Changing a payment",
    page: "/business/payments",
    shows: ["business/PaymentDrawer"],
    go: press(page("/business/payments"), /^Change the payment with/),
  },
  {
    name: "The business's details",
    page: "/business/settings",
    shows: ["business/BusinessDrawer"],
    go: press(page("/business/settings"), "Change the details"),
  },
  {
    name: "Adding a contact",
    page: "/business/contacts",
    shows: ["business/ContactDrawer"],
    go: press(page("/business/contacts"), "Add a contact"),
  },
  {
    name: "Before deleting a contact",
    page: "/business/contacts",
    shows: ["business/ContactForm: contact.confirm.title"],
    go: press(page("/business/contacts"), "Change Fernhill Ceramics", /^Delete/),
  },
  {
    name: "Before deleting a contact from their own page",
    page: "/business/contact/$id",
    after: "/business/contacts",
    shows: ["business/ContactForm: contact.confirm.title"],
    go: press(unusedContact, "Change details", /^Delete/),
  },
  {
    name: "Applying a credit",
    page: "/business/contact/$id",
    shows: ["business/ApplyCreditDrawer"],
    go: press(({ open, made }) => open(`/business/contact/${made.customer}`), "Apply credit"),
  },
  {
    name: "Costs to charge on",
    page: INVOICE,
    shows: ["business/CostsDrawer"],
    go: press(invoice("draft"), /to charge on/),
  },
  {
    name: "The menu Save as of an invoice",
    page: INVOICE,
    shows: ["business/InvoiceFileMenu"],
    go: press(invoice("issued"), "Save as"),
  },
  {
    name: "Issuing an invoice",
    page: INVOICE,
    shows: ["business/IssueDrawer"],
    go: press(invoice("draft"), "Issue"),
  },
  {
    name: "Before deleting a draft",
    page: INVOICE,
    after: "/business",
    shows: ["business/DraftDocument: invoice.delete.title"],
    go: press(invoice("draft"), /^Delete/),
  },
  {
    name: "Before deleting a repeating invoice",
    page: INVOICE,
    after: "/schedules",
    shows: ["business/DraftDocument: template.delete.title"],
    go: press(invoice("template"), "Delete the repeating invoice"),
  },
  {
    name: "Before marking an invoice as sent",
    page: INVOICE,
    shows: ["business/IssuedDocument: invoice.markSent.title"],
    go: press(invoice("issued"), "Mark as sent"),
  },
  {
    name: "Before cancelling an invoice",
    page: INVOICE,
    shows: ["business/IssuedDocument: invoice.cancel.title"],
    go: press(invoice("issued"), "Cancel the invoice"),
  },
  {
    name: "Before taking a payment apart from an invoice",
    page: INVOICE,
    shows: ["business/IssuedDocument: invoice.takeApart.title"],
    go: press(invoice("paid"), /^Take .* apart/),
  },
  {
    name: "Before taking a bill back to a draft",
    page: INVOICE,
    shows: ["business/IssuedDocument: invoice.reopen.title"],
    go: press(invoice("bill"), "Back to a draft"),
  },
  {
    name: "Repeating an invoice",
    page: INVOICE,
    shows: ["business/RepeatDrawer"],
    go: press(invoice("issued"), "Repeat"),
  },
  {
    name: "Changing how an invoice repeats",
    page: INVOICE,
    shows: ["business/RepeatDrawer"],
    go: press(invoice("template"), "Change how it repeats"),
  },
  {
    name: "A new job",
    page: "/business/jobs",
    shows: ["business/JobDrawer"],
    go: press(page("/business/jobs"), "New job"),
  },
  {
    name: "Before deleting a job",
    page: "/business/job/$id",
    after: "/business/jobs",
    shows: ["business/JobForm: job.delete.title"],
    go: press(unusedJob, "Change", "Delete the job"),
  },
  {
    name: "Sending reminders",
    page: "/reports/business/$report",
    shows: ["business/RemindersDrawer"],
    go: press(page("/reports/business/receivables-ageing"), "Send reminders"),
  },
  {
    name: "Importing tax rates, no file chosen",
    page: "/business/tax",
    shows: ["business/ImportRatesDrawer"],
    go: press(page("/business/tax"), "Import tax rates"),
  },
  {
    name: "Importing tax rates from a file",
    page: "/business/tax",
    shows: ["business/ImportRatesDrawer"],
    go: give(press(page("/business/tax"), "Import tax rates"), papers.taxRates),
  },
  {
    name: "Adding a tax pack",
    page: "/business/tax",
    shows: ["business/TaxPackDrawer"],
    go: press(page("/business/tax"), "Add a tax pack"),
  },
  {
    name: "Adding a tax code",
    page: "/business/tax",
    shows: ["business/TaxCodeDrawer"],
    go: press(page("/business/tax"), "Add a code"),
  },
  {
    name: "Before deleting a tax code",
    page: "/business/tax",
    shows: ["business/CodeForm: taxCode.confirm.title"],
    go: press(page("/business/tax"), "Change the code FAIR", /^Delete/),
  },
  {
    name: "Adding a tax rate",
    page: "/business/tax",
    shows: ["business/TaxRateDrawer"],
    go: press(page("/business/tax"), "Add a rate"),
  },
  {
    name: "Before deleting a tax rate",
    page: "/business/tax",
    shows: ["business/RateForm: taxRate.confirm.title"],
    go: press(page("/business/tax"), "Change the rate CITY", /^Delete/),
  },
  {
    name: "Adding terms of payment",
    page: "/business/settings",
    shows: ["business/TermsDrawer"],
    go: press(page("/business/settings"), "Add terms"),
  },
  {
    name: "Before deleting terms of payment",
    page: "/business/settings",
    shows: ["business/TermsForm: terms.confirm.title"],
    go: press(page("/business/settings"), "Change Half a year", /^Delete/),
  },
  {
    name: "Adding a series of numbers",
    page: "/business/settings",
    shows: ["business/SeriesDrawer"],
    go: press(page("/business/settings"), "Add a series"),
  },

  // Reports.
  {
    name: "When the financial year starts",
    page: "/reports",
    shows: ["reports/YearStartDrawer"],
    go: press(page("/reports"), /^Change/),
  },
  {
    name: "Saving a report",
    page: "/reports/$report",
    shows: ["reports/NameDrawer"],
    go: press(page("/reports/income-statement"), "Save"),
  },
  {
    name: "The menu of a saved report",
    page: "/reports/$report",
    shows: ["reports/SavedActions"],
    go: savedMenu,
  },
  {
    name: "Renaming a saved report",
    page: "/reports/$report",
    shows: ["reports/NameDrawer"],
    go: choose(savedMenu, "Rename"),
  },
  {
    name: "Before deleting a saved report",
    page: "/reports/$report",
    shows: ["reports/SavedActions: saved.confirm.title"],
    go: choose(savedMenu, "Delete"),
  },
  {
    name: "Which accounts count as cash",
    page: "/reports/$report",
    shows: ["reports/CashDrawer"],
    go: press(page("/reports/cash-flow"), "Choose the cash accounts"),
  },
  {
    name: "Which accounts hold sales tax",
    page: "/reports/$report",
    shows: ["reports/TaxAccountsDrawer"],
    go: press(page("/reports/sales-tax"), "Choose the accounts"),
  },
  {
    name: "The lines of a tax return",
    page: "/reports/$report",
    shows: ["reports/TaxLinesDrawer"],
    go: press(page("/reports/tax-lines"), /lines$/),
  },
];
