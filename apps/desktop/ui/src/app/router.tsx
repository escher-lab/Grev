// The screens of an open book and their addresses.
//
// What a screen is showing (a filter, a search) is kept in its address, so a view can be
// reloaded, returned to with Back, and later saved by name. The address lives after the
// `#`, which works the same in the desktop app and in a browser.

import {
  createHashHistory,
  createRootRoute,
  createRoute,
  createRouter,
} from "@tanstack/react-router";
import { AccountsScreen } from "../screens/accounts/AccountsScreen";
import { readAccountsSearch } from "../screens/accounts/tree";
import { BudgetsScreen } from "../screens/budgets/BudgetsScreen";
import { ContactScreen } from "../screens/business/ContactScreen";
import { ContactsScreen, readContactsSearch } from "../screens/business/ContactsScreen";
import { InvoiceScreen } from "../screens/business/InvoiceScreen";
import {
  PurchasesScreen,
  readInvoicesSearch,
  SalesScreen,
} from "../screens/business/InvoicesScreen";
import { JobScreen } from "../screens/business/JobScreen";
import { JobsScreen, readJobsSearch } from "../screens/business/JobsScreen";
import { PaymentsScreen, readPaymentsSearch } from "../screens/business/PaymentsScreen";
import { SettingsScreen } from "../screens/business/SettingsScreen";
import { readTaxSearch, TaxScreen } from "../screens/business/TaxScreen";
import {
  AllDocuments,
  DocumentsToReview,
  KeepingDocuments,
} from "../screens/documents/DocumentsScreen";
import { readDocumentsSearch } from "../screens/documents/data";
import { HistoryScreen } from "../screens/history/HistoryScreen";
import { readInboxSearch } from "../screens/inbox/data";
import { InboxScreen } from "../screens/inbox/InboxScreen";
import { RulesScreen } from "../screens/inbox/RulesScreen";
import { StatementsScreen } from "../screens/inbox/StatementsScreen";
import { HoldingsScreen, readHoldingsSearch } from "../screens/investments/HoldingsScreen";
import { PriceHistoryScreen } from "../screens/investments/PriceHistoryScreen";
import { PricesScreen } from "../screens/investments/PricesScreen";
import { SecuritiesScreen } from "../screens/investments/SecuritiesScreen";
import { SecurityScreen } from "../screens/investments/SecurityScreen";
import { OverviewScreen } from "../screens/overview/OverviewScreen";
import { ReconcileScreen } from "../screens/reconcile/ReconcileScreen";
import { readRegisterSearch } from "../screens/register/data";
import { RegisterScreen } from "../screens/register/RegisterScreen";
import { BusinessReportScreen } from "../screens/reports/BusinessReportScreen";
import { readBusinessSearch } from "../screens/reports/business";
import { readReportSearch } from "../screens/reports/data";
import { ExploreScreen } from "../screens/reports/ExploreScreen";
import { readExploreSearch } from "../screens/reports/explore";
import { InvestmentReportScreen } from "../screens/reports/InvestmentReportScreen";
import { readInvestmentSearch } from "../screens/reports/investment";
import { ReconciliationScreen } from "../screens/reports/ReconciliationScreen";
import { ReportScreen } from "../screens/reports/ReportScreen";
import { ReportsScreen } from "../screens/reports/ReportsScreen";
import { readReconciliationSearch } from "../screens/reports/reconciliation";
import { SavedReportScreen } from "../screens/reports/SavedReportScreen";
import { SchedulesScreen } from "../screens/schedules/SchedulesScreen";
import { AppSettingsScreen } from "../screens/settings/AppSettingsScreen";
import { Shell } from "./Shell";

const rootRoute = createRootRoute({ component: Shell });

/** The book at a glance, where a book opens. */
const overviewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  component: OverviewScreen,
});

const accountsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/accounts",
  validateSearch: readAccountsSearch,
  component: AccountsScreen,
});

/** One account's register. The account is named by its id. */
const registerRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/account/$accountId",
  validateSearch: readRegisterSearch,
  component: RegisterScreen,
});

/** Reconciling one account, against an imported statement if the address names one. */
const reconcileRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/account/$accountId/reconcile",
  validateSearch: (search: Record<string, unknown>): { statement?: string } =>
    typeof search.statement === "string" && search.statement !== ""
      ? { statement: search.statement }
      : {},
  component: ReconcileScreen,
});

/** Lines from the bank waiting to be entered: one account or all, which lines, a filter. */
const inboxRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/inbox",
  validateSearch: readInboxSearch,
  component: InboxScreen,
});

const statementsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/inbox/statements",
  component: StatementsScreen,
});

const rulesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/inbox/rules",
  component: RulesScreen,
});

/** Transactions that repeat. The address can name a transaction to make one from. */
const schedulesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/schedules",
  validateSearch: (search: Record<string, unknown>): { from?: string } =>
    typeof search.from === "string" && search.from !== "" ? { from: search.from } : {},
  component: SchedulesScreen,
});

/** Budgets. The address names the budget, the period and whether its year is shown. */
const budgetsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/budgets",
  validateSearch: (
    search: Record<string, unknown>,
  ): { budget?: string; period?: number; span?: "year" } => {
    const period = Number(search.period);
    return {
      ...(typeof search.budget === "string" && search.budget !== ""
        ? { budget: search.budget }
        : {}),
      ...(search.period !== undefined && Number.isInteger(period) && period >= 0 ? { period } : {}),
      ...(search.span === "year" ? { span: "year" as const } : {}),
    };
  },
  component: BudgetsScreen,
});

/** Documents waiting to be reviewed. The address can hold a filter, a kind and an open one. */
const documentsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/documents",
  validateSearch: readDocumentsSearch,
  component: DocumentsToReview,
});

/** Every document. */
const allDocumentsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/documents/all",
  validateSearch: readDocumentsSearch,
  component: AllDocuments,
});

/** How long documents are kept, what may go, and the room they take. */
const keepingDocumentsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/documents/keeping",
  validateSearch: readDocumentsSearch,
  component: KeepingDocuments,
});

/** Every holding on a day, what it cost and is worth, and what the year made. */
const investmentsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/investments",
  validateSearch: readHoldingsSearch,
  component: HoldingsScreen,
});

/** The securities the book knows, and where each is held. */
const securitiesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/investments/securities",
  component: SecuritiesScreen,
});

/** One security's page, by its id. */
const securityRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/investments/security/$security",
  component: SecurityScreen,
});

/** Every security and currency with its latest price. */
const pricesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/investments/prices",
  component: PricesScreen,
});

/** One security's or currency's prices, by its id, in one currency where asked. */
const priceHistoryRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/investments/prices/$commodity",
  validateSearch: (search: Record<string, unknown>): { currency?: string } =>
    typeof search.currency === "string" && search.currency !== ""
      ? { currency: search.currency }
      : {},
  component: PriceHistoryScreen,
});

const reportsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/reports",
  component: ReportsScreen,
});

/** One report, with its dates, columns, filter and the rest in the address. */
const reportRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/reports/$report",
  validateSearch: readReportSearch,
  component: ReportScreen,
});

/** The Explorer: entries grouped and added up, with what it groups by in the address. */
const exploreRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/reports/explore",
  validateSearch: readExploreSearch,
  component: ExploreScreen,
});

/** One reconciliation of an account set out: which account and which reconciliation. */
const reconciliationRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/reports/reconciliation",
  validateSearch: readReconciliationSearch,
  component: ReconciliationScreen,
});

/** An investment report, with its dates, holdings and choices in the address. */
const investmentReportRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/reports/investments/$report",
  validateSearch: readInvestmentSearch,
  component: InvestmentReportScreen,
});

/** A business report, with its dates, contact and choices in the address. */
const businessReportRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/reports/business/$report",
  validateSearch: readBusinessSearch,
  component: BusinessReportScreen,
});

/** A report saved by name, opened on the screen it was saved from. */
const savedReportRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/reports/saved/$id",
  component: SavedReportScreen,
});

/** What the business has issued: invoices and credit notes, with what is owed. */
const businessRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business",
  validateSearch: readInvoicesSearch,
  component: SalesScreen,
});
/** What the business has entered: bills, supplier credits and expense vouchers. */
const businessPurchasesRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/purchases",
  validateSearch: readInvoicesSearch,
  component: PurchasesScreen,
});
/** Payments received and made, each with what it settled. */
const businessPaymentsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/payments",
  validateSearch: readPaymentsSearch,
  component: PaymentsScreen,
});
/** The business's contacts: customers, suppliers and employees, found by their words. */
const businessContactsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/contacts",
  validateSearch: readContactsSearch,
  component: ContactsScreen,
});
/** One contact: what is open with them, their documents and their payments. */
const businessContactRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/contact/$id",
  component: ContactScreen,
});
/** Jobs: the work done for each customer, with what it earned less what it cost. */
const businessJobsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/jobs",
  validateSearch: readJobsSearch,
  component: JobsScreen,
});
/** One job: its documents, its costs waiting to be charged on, and its figures. */
const businessJobRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/job/$id",
  component: JobScreen,
});
/** One business document: a draft written line by line, or one issued, as it stands. */
const businessInvoiceRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/invoice/$id",
  component: InvoiceScreen,
});
/** Tax codes and the rates they add up, as they stand on a day. */
const businessTaxRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/tax",
  validateSearch: readTaxSearch,
  component: TaxScreen,
});
/** The business's details, terms of payment and numbering. */
const businessSettingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/business/settings",
  component: SettingsScreen,
});

const historyRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/history",
  component: HistoryScreen,
});

/** The app's own settings, the book's copies, and a check of it. */
const settingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/settings",
  component: AppSettingsScreen,
});

const routeTree = rootRoute.addChildren([
  overviewRoute,
  accountsRoute,
  registerRoute,
  reconcileRoute,
  inboxRoute,
  statementsRoute,
  rulesRoute,
  schedulesRoute,
  budgetsRoute,
  investmentsRoute,
  securitiesRoute,
  securityRoute,
  pricesRoute,
  priceHistoryRoute,
  businessRoute,
  businessPurchasesRoute,
  businessPaymentsRoute,
  businessContactsRoute,
  businessContactRoute,
  businessJobsRoute,
  businessJobRoute,
  businessInvoiceRoute,
  businessTaxRoute,
  businessSettingsRoute,
  documentsRoute,
  allDocumentsRoute,
  keepingDocumentsRoute,
  reportsRoute,
  exploreRoute,
  reconciliationRoute,
  investmentReportRoute,
  businessReportRoute,
  savedReportRoute,
  reportRoute,
  historyRoute,
  settingsRoute,
]);

export function createAppRouter() {
  return createRouter({ routeTree, history: createHashHistory() });
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof createAppRouter>;
  }
}
