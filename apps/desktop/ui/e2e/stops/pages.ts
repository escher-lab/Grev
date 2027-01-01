// Every page of an open book. `complete.spec.ts` holds them against the app's own list.

import { day } from "../support/books";
import { at, type Stop } from "./stop";

const REPORTS = [
  "balance-sheet",
  "income-statement",
  "cash-flow",
  "trial-balance",
  "budget",
  "sales-tax",
  "tax-lines",
];
const INVESTMENT_REPORTS = [
  "portfolio",
  "lots",
  "realized-gains",
  "price-history",
  "cost-basis",
  "performance",
];
const BUSINESS_REPORTS = [
  "receivables-ageing",
  "payables-ageing",
  "contact-statement",
  "sales-by-customer",
  "purchases-by-supplier",
  "sales-tax-by-jurisdiction",
  "tax-by-code",
  "job-profit",
  "invoice-journal",
];

/** These are of one day, of a budget, or of all that there has been. */
const WITHOUT_DATES = [
  "balance-sheet",
  "trial-balance",
  "budget",
  "lots",
  "performance",
  "receivables-ageing",
  "payables-ageing",
  "job-profit",
];
/** The last twelve months, or a year that is over: in January there is little of this one to see. */
const dates = (report: string) =>
  report === "realized-gains"
    ? `?year=${Number(day(0).slice(0, 4)) - 1}`
    : WITHOUT_DATES.includes(report)
      ? ""
      : "?preset=last_12_months";

const CHECKING = "Assets:Current:Checking";
const BUSINESS_CHECKING = "Assets:Current:Business checking";
const SHARES = "Assets:Investments:Brokerage:AMIN";

/**
 * A page of something that an undo or a deletion has taken out of the book. `before` and `after` are what
 * stands around its id in the address.
 */
const gone = (
  name: string,
  page: string,
  code: string,
  before: string,
  after = "",
  book: Stop["book"] = "Studio",
): Stop => ({
  name: `${name} that is gone`,
  page,
  book,
  mayRefuse: [code],
  go: ({ open }) => open(`${before}00000000-0000-7000-8000-000000000000${after}`),
});

/** The pages of the book most checks open. */
export const pages: Stop[] = [
  at("Overview", "/", "/"),
  {
    name: "Overview, its figures as tables",
    page: "/",
    go: async ({ open, page, screen }) => {
      await open("/");
      for (const table of await page.getByRole("button", { name: "Table", exact: true }).all()) {
        await table.click();
      }
      await screen.settled();
    },
  },
  at("Accounts", "/accounts", "/accounts"),
  {
    name: "Accounts, none found",
    page: "/accounts",
    go: async ({ open, page, screen }) => {
      await open("/accounts");
      await page.getByRole("searchbox").fill("nothing of the kind");
      await screen.settled();
    },
  },
  at("Register", "/account/$accountId", (made) => `/account/${made[CHECKING]}`),
  at("Register of shares", "/account/$accountId", (made) => `/account/${made[SHARES]}`),
  at(
    "Register with the accounts below",
    "/account/$accountId",
    (made) => `/account/${made["Assets:Current"]}?sub=1`,
  ),
  {
    name: "Register, a transaction being typed",
    page: "/account/$accountId",
    go: async ({ open, page, press, made, screen }) => {
      await open(`/account/${made[CHECKING]}`);
      await press("New transaction");
      await page.getByRole("combobox", { name: "Description" }).last().pressSequentially("Gre");
      await screen.settled();
    },
  },
  {
    name: "Register, the splits of a transaction",
    page: "/account/$accountId",
    go: async ({ open, page, press, made, screen }) => {
      await open(`/account/${made[CHECKING]}`);
      await press("New transaction");
      await press("Show splits");
      await page.getByRole("combobox", { name: "Account" }).last().pressSequentially("Food");
      await screen.settled();
    },
  },
  at(
    "Reconcile",
    "/account/$accountId/reconcile",
    (made) => `/account/${made[BUSINESS_CHECKING]}/reconcile`,
  ),
  at("Inbox", "/inbox", "/inbox"),
  {
    name: "Inbox, some lines chosen",
    page: "/inbox",
    go: async ({ open, page, screen }) => {
      await open("/inbox");
      await page.locator("tbody").getByRole("checkbox").first().check();
      await screen.settled();
    },
  },
  at("Statements", "/inbox/statements", "/inbox/statements"),
  at("Rules", "/inbox/rules", "/inbox/rules"),
  at("Schedules", "/schedules", "/schedules"),
  at("Budgets, nothing planned", "/budgets", "/budgets"),
  at("Budgets, a month", "/budgets", (made) => `/budgets?budget=${made.budget}`),
  at("Budgets, a year", "/budgets", (made) => `/budgets?budget=${made.budget}&span=year`),
  at("Documents to review", "/documents", "/documents"),
  at("All documents", "/documents/all", "/documents/all"),
  {
    name: "All documents, some chosen",
    page: "/documents/all",
    go: async ({ open, page, screen }) => {
      await open("/documents/all");
      await page.locator("tbody").getByRole("checkbox").first().check();
      await screen.settled();
    },
  },
  at("Keeping documents", "/documents/keeping", "/documents/keeping"),
  at("Holdings", "/investments", "/investments"),
  at("Securities", "/investments/securities", "/investments/securities"),
  {
    name: "One security",
    page: "/investments/security/$security",
    go: async ({ open, page, screen }) => {
      await open("/investments");
      await page.locator("tbody a").first().click();
      await page.getByRole("heading", { level: 1, name: "Amberlow Industries" }).waitFor();
      await screen.settled();
    },
  },
  at("Prices", "/investments/prices", "/investments/prices"),
  {
    name: "Prices of one security",
    page: "/investments/prices/$commodity",
    go: async ({ open, page, screen }) => {
      await open("/investments/prices");
      await page.getByRole("link", { name: "Prices of AMIN" }).click();
      await page.getByRole("heading", { level: 2, name: "Prices of AMIN" }).waitFor();
      await screen.settled();
    },
  },
  at("Reports", "/reports", "/reports"),
  ...REPORTS.map((report) =>
    at(`Report: ${report}`, "/reports/$report", `/reports/${report}${dates(report)}`),
  ),
  ...INVESTMENT_REPORTS.map((report) =>
    at(
      `Report: ${report}`,
      "/reports/investments/$report",
      `/reports/investments/${report}${dates(report)}`,
    ),
  ),
  ...BUSINESS_REPORTS.map((report) =>
    at(
      `Report: ${report}`,
      "/reports/business/$report",
      `/reports/business/${report}${dates(report)}`,
    ),
  ),
  at("Report: reconciliation", "/reports/reconciliation", "/reports/reconciliation"),
  at("Explorer", "/reports/explore", "/reports/explore?preset=last_12_months"),
  {
    name: "Explorer, as a chart",
    page: "/reports/explore",
    go: async ({ open, press }) => {
      await open("/reports/explore?preset=last_12_months");
      await press("Chart");
    },
  },
  {
    // It opens as the report it was saved from, under its own name.
    name: "A saved report",
    page: "/reports/$report",
    go: async ({ open, page, made, screen }) => {
      await open(`/reports/saved/${made.savedReport}`);
      await page.getByRole("heading", { level: 1, name: "The last twelve months" }).waitFor();
      await screen.settled();
    },
  },
  gone("A saved report", "/reports/saved/$id", "report.not_found", "/reports/saved/"),
  at("Sales", "/business", "/business"),
  at("Purchases", "/business/purchases", "/business/purchases"),
  at("Payments", "/business/payments", "/business/payments"),
  at("Contacts", "/business/contacts", "/business/contacts"),
  at("One contact", "/business/contact/$id", (made) => `/business/contact/${made.customer}`),
  at("Jobs", "/business/jobs", "/business/jobs"),
  at("One job", "/business/job/$id", (made) => `/business/job/${made.job}`),
  at("A draft invoice", "/business/invoice/$id", (made) => `/business/invoice/${made.draft}`),
  at("An issued invoice", "/business/invoice/$id", (made) => `/business/invoice/${made.issued}`),
  at("A quote", "/business/invoice/$id", (made) => `/business/invoice/${made.quote}`),
  at("A draft credit note", "/business/invoice/$id", (made) => `/business/invoice/${made.credit}`),
  at("An entered bill", "/business/invoice/$id", (made) => `/business/invoice/${made.bill}`),
  at("A draft bill", "/business/invoice/$id", (made) => `/business/invoice/${made.billDraft}`),
  at("A draft voucher", "/business/invoice/$id", (made) => `/business/invoice/${made.voucher}`),
  at(
    "A repeating invoice",
    "/business/invoice/$id",
    (made) => `/business/invoice/${made.template}`,
  ),
  at("Tax codes", "/business/tax", "/business/tax"),
  at("Business settings", "/business/settings", "/business/settings"),
  at("History", "/history", "/history"),
  at("Settings", "/settings", "/settings"),
  gone("An account", "/account/$accountId", "account.not_found", "/account/"),
  gone(
    "The reconciliation of an account",
    "/account/$accountId/reconcile",
    "account.not_found",
    "/account/",
    "/reconcile",
  ),
  gone(
    "A security",
    "/investments/security/$security",
    "commodity.not_found",
    "/investments/security/",
  ),
  gone(
    "The prices of a security",
    "/investments/prices/$commodity",
    "commodity.not_found",
    "/investments/prices/",
  ),
  gone("A contact", "/business/contact/$id", "contact.not_found", "/business/contact/"),
  gone("A job", "/business/job/$id", "job.not_found", "/business/job/"),
  gone("An invoice", "/business/invoice/$id", "invoice.not_found", "/business/invoice/"),
];

const inNewBook: Stop[] = [
  at("Overview", "/", "/"),
  at("Accounts", "/accounts", "/accounts"),
  {
    name: "Register",
    page: "/account/$accountId",
    go: async ({ open, page, screen }) => {
      await open("/accounts");
      await page.getByRole("link", { name: "Checking", exact: true }).click();
      await page.getByRole("heading", { level: 1, name: "Checking" }).waitFor();
      await screen.settled();
    },
  },
  {
    name: "Reconcile",
    page: "/account/$accountId/reconcile",
    go: async ({ open, page, screen }) => {
      await open("/accounts");
      await page.getByRole("link", { name: "Checking", exact: true }).click();
      await page.getByRole("link", { name: "Reconcile" }).click();
      await page.getByRole("heading", { level: 1, name: "Reconcile Checking" }).waitFor();
      await screen.settled();
    },
  },
  at("Inbox", "/inbox", "/inbox"),
  at("Statements", "/inbox/statements", "/inbox/statements"),
  at("Rules", "/inbox/rules", "/inbox/rules"),
  at("Schedules", "/schedules", "/schedules"),
  at("Budgets", "/budgets", "/budgets"),
  at("Documents to review", "/documents", "/documents"),
  at("All documents", "/documents/all", "/documents/all"),
  at("Keeping documents", "/documents/keeping", "/documents/keeping"),
  at("Holdings", "/investments", "/investments"),
  at("Securities", "/investments/securities", "/investments/securities"),
  at("Prices", "/investments/prices", "/investments/prices"),
  at("Reports", "/reports", "/reports"),
  ...REPORTS.map((report) => at(`Report: ${report}`, "/reports/$report", `/reports/${report}`)),
  ...INVESTMENT_REPORTS.map((report) =>
    at(`Report: ${report}`, "/reports/investments/$report", `/reports/investments/${report}`),
  ),
  ...BUSINESS_REPORTS.map((report) =>
    at(`Report: ${report}`, "/reports/business/$report", `/reports/business/${report}`),
  ),
  at("Report: reconciliation", "/reports/reconciliation", "/reports/reconciliation"),
  at("Explorer", "/reports/explore", "/reports/explore"),
  at("Sales", "/business", "/business"),
  at("Purchases", "/business/purchases", "/business/purchases"),
  at("Payments", "/business/payments", "/business/payments"),
  at("Contacts", "/business/contacts", "/business/contacts"),
  at("Jobs", "/business/jobs", "/business/jobs"),
  at("Tax codes", "/business/tax", "/business/tax"),
  at("Business settings", "/business/settings", "/business/settings"),
  at("History", "/history", "/history"),
  at("Settings", "/settings", "/settings"),
];

/** Each page of a new book, which says that there is nothing yet and what to do about it. */
export const emptyPages: Stop[] = inNewBook.map((stop) => ({
  ...stop,
  name: `In a new book: ${stop.name}`,
  book: "Empty",
}));
