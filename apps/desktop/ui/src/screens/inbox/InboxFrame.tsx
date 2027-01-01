// What every part of the inbox shares: its heading, the action that brings a statement in,
// and the tabs between the waiting lines, the statements and the rules.

import { useQueryClient } from "@tanstack/react-query";
import { Link, useRouterState } from "@tanstack/react-router";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { keys, useEngine } from "../../app/context";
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

const NOTHING_SAID = { text: "", page: "", old: false };

/**
 * A sentence for the status line after something is done. Its words go after a while, so an old
 * one is not taken for news, but keep their room, so that nothing beneath them moves just as
 * someone is about to press it. It goes at once, room and all, when any action is undone or
 * redone, since it may no longer be so, and when the page moves on to something else.
 *
 * A page that shows one thing of many, such as one document, says which with `page`. What it
 * says is about that one, unless it is said of another, about to be opened in its place.
 */
export function useAnnouncement(page = ""): [ReactNode, (text: string, of?: string) => void] {
  const engine = useEngine();
  const [said, setSaid] = useState(NOTHING_SAID);
  useEffect(() => {
    if (said.text === "" || said.old) {
      return;
    }
    const timer = setTimeout(() => setSaid({ ...said, old: true }), 10_000);
    return () => clearTimeout(timer);
  }, [said]);
  useEffect(
    () =>
      engine.onChanged((change) => {
        if (change.changeSet.kind !== "do") {
          setSaid(NOTHING_SAID);
        }
      }),
    [engine],
  );
  // Coming back to what it was about does not say it again.
  useEffect(() => {
    setSaid((current) => (current.page === page ? current : NOTHING_SAID));
  }, [page]);
  const announce = useCallback(
    (text: string, of = page) => setSaid({ text, page: of, old: false }),
    [page],
  );
  // What the page before left for this one to say.
  const queryClient = useQueryClient();
  useEffect(() => {
    const left = queryClient.getQueryData<string>(keys.saidOnward);
    if (left !== undefined) {
      queryClient.removeQueries({ queryKey: keys.saidOnward });
      announce(left);
    }
  }, [queryClient, announce]);
  const words = said.old ? <span className="note-gone">{said.text}</span> : said.text;
  return [said.page === page ? words : "", announce];
}

/**
 * Leaves a sentence for the page that opens next, which says it as its own. What is deleted from a
 * page of its own takes that page with it, so that nothing could be read there.
 */
export function useSayOnward(): (text: string) => void {
  const queryClient = useQueryClient();
  return useCallback(
    (text: string) => {
      queryClient.setQueryData(keys.saidOnward, text);
    },
    [queryClient],
  );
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
