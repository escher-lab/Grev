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
import { HistoryScreen } from "../screens/history/HistoryScreen";
import { readInboxSearch } from "../screens/inbox/data";
import { InboxScreen } from "../screens/inbox/InboxScreen";
import { RulesScreen } from "../screens/inbox/RulesScreen";
import { StatementsScreen } from "../screens/inbox/StatementsScreen";
import { ReconcileScreen } from "../screens/reconcile/ReconcileScreen";
import { readRegisterSearch } from "../screens/register/data";
import { RegisterScreen } from "../screens/register/RegisterScreen";
import { SchedulesScreen } from "../screens/schedules/SchedulesScreen";
import { Shell } from "./Shell";

const rootRoute = createRootRoute({ component: Shell });

const accountsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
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

const historyRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/history",
  component: HistoryScreen,
});

const routeTree = rootRoute.addChildren([
  accountsRoute,
  registerRoute,
  reconcileRoute,
  inboxRoute,
  statementsRoute,
  rulesRoute,
  schedulesRoute,
  historyRoute,
]);

export function createAppRouter() {
  return createRouter({ routeTree, history: createHashHistory() });
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof createAppRouter>;
  }
}
