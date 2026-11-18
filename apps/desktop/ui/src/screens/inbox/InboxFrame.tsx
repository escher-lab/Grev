// What every part of the inbox shares: its heading, the action that brings a statement in,
// and the tabs between the waiting lines, the statements and the rules.

import { Link, useRouterState } from "@tanstack/react-router";
import { type ReactNode, useEffect, useState } from "react";
import { Icon } from "../../components/Icon";
import { readerLocale } from "../../format/amount";
import { useT } from "../../i18n";
import { useWaitingCount } from "./data";

export function InboxHead(props: { onImport: () => void; actions?: ReactNode }) {
  const t = useT();
  const path = useRouterState({ select: (state) => state.location.pathname });
  const waiting = useWaitingCount();
  const tab = path.endsWith("/statements")
    ? "statements"
    : path.endsWith("/rules")
      ? "rules"
      : "waiting";
  return (
    <>
      <div className="page-head">
        <div>
          <h1>{t("inbox.title")}</h1>
          <p>{t("inbox.subtitle")}</p>
        </div>
        <div className="page-actions">
          {props.actions}
          <button type="button" className="btn" onClick={props.onImport}>
            <Icon name="upload" />
            {t("inbox.import")}
          </button>
        </div>
      </div>
      <nav className="tabs-line inbox-tabs" aria-label={t("inbox.tabs")}>
        <Link
          to="/inbox"
          // Only the waiting lines themselves: the router would also count the inbox's
          // other tabs, whose addresses begin with this one.
          activeOptions={{ exact: true, includeSearch: false }}
          aria-current={tab === "waiting" ? "page" : undefined}
        >
          {t("inbox.tab.waiting")}
          <span className="tab-count">
            <span aria-hidden="true">{waiting}</span>
            <span className="sr-only">{t("nav.inbox.waiting", { count: waiting })}</span>
          </span>
        </Link>
        <Link to="/inbox/statements" aria-current={tab === "statements" ? "page" : undefined}>
          {t("inbox.tab.statements")}
        </Link>
        <Link to="/inbox/rules" aria-current={tab === "rules" ? "page" : undefined}>
          {t("inbox.tab.rules")}
        </Link>
      </nav>
    </>
  );
}

/**
 * A sentence for the status line after something is done, cleared after a while so an old
 * one is not taken for news.
 */
export function useAnnouncement(): [string, (text: string) => void] {
  const [announcement, setAnnouncement] = useState("");
  useEffect(() => {
    if (announcement === "") {
      return;
    }
    const timer = setTimeout(() => setAnnouncement(""), 10_000);
    return () => clearTimeout(timer);
  }, [announcement]);
  return [announcement, setAnnouncement];
}

/** A tile holding a count rather than an amount. */
export function CountTile(props: { label: string; count: number; note: string }) {
  return (
    <div className="tile">
      <span className="label">{props.label}</span>
      <span className="value">{props.count.toLocaleString(readerLocale())}</span>
      <span className="sub">{props.note}</span>
    </div>
  );
}
