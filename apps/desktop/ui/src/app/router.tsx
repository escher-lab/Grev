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
import { readRegisterSearch } from "../screens/register/data";
import { RegisterScreen } from "../screens/register/RegisterScreen";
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

const historyRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/history",
  component: HistoryScreen,
});

const routeTree = rootRoute.addChildren([accountsRoute, registerRoute, historyRoute]);

export function createAppRouter() {
  return createRouter({ routeTree, history: createHashHistory() });
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof createAppRouter>;
  }
}
