// The head every Business page shares: its title, its actions and its tabs.

import { useQuery } from "@tanstack/react-query";
import { Link, useRouterState } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { keys, useEngine } from "../../app/context";
import { useT } from "../../i18n";

export function BusinessHead(props: { actions?: ReactNode }) {
  const t = useT();
  const path = useRouterState({ select: (state) => state.location.pathname });
  return (
    <>
      <div className="page-head">
        <div>
          <h1>{t("business.title")}</h1>
          <p>{t("business.subtitle")}</p>
        </div>
        {props.actions && <div className="page-actions">{props.actions}</div>}
      </div>
      <nav className="tabs-line inbox-tabs" aria-label={t("business.tabs")}>
        <Link
          to="/business"
          activeOptions={{ exact: true, includeSearch: false }}
          aria-current={path === "/business" ? "page" : undefined}
        >
          {t("business.tab.sales")}
        </Link>
        <Link
          to="/business/purchases"
          activeOptions={{ includeSearch: false }}
          aria-current={path === "/business/purchases" ? "page" : undefined}
        >
          {t("business.tab.purchases")}
        </Link>
        <Link
          to="/business/payments"
          activeOptions={{ includeSearch: false }}
          aria-current={path === "/business/payments" ? "page" : undefined}
        >
          {t("business.tab.payments")}
        </Link>
        <Link
          to="/business/contacts"
          activeOptions={{ includeSearch: false }}
          aria-current={
            path === "/business/contacts" || path.startsWith("/business/contact/")
              ? "page"
              : undefined
          }
        >
          {t("business.tab.contacts")}
        </Link>
        <Link
          to="/business/jobs"
          activeOptions={{ includeSearch: false }}
          aria-current={
            path === "/business/jobs" || path.startsWith("/business/job/") ? "page" : undefined
          }
        >
          {t("business.tab.jobs")}
        </Link>
        <Link
          to="/business/tax"
          activeOptions={{ includeSearch: false }}
          aria-current={path === "/business/tax" ? "page" : undefined}
        >
          {t("business.tab.tax")}
        </Link>
        <Link
          to="/business/settings"
          activeOptions={{ includeSearch: false }}
          aria-current={path === "/business/settings" ? "page" : undefined}
        >
          {t("business.tab.settings")}
        </Link>
      </nav>
    </>
  );
}

/** The business's details, and whether it is set up yet. */
export function useBusiness() {
  const engine = useEngine();
  return useQuery({ queryKey: keys.business, queryFn: () => engine.business() });
}
