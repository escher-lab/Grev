// The inbox's waiting lines: how many wait and how sure the inbox is of them, then every
// line with its proposal. The account, the choice of lines and the filter live in the
// address, so a view survives a reload and can be returned to.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { useEffect, useMemo, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { AccountView, Command, InboxRow, InboxShow, Outcome } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { describeError, type MessageId, useT } from "../../i18n";
import { PaymentDrawer, type PaymentStart } from "../business/PaymentDrawer";
import { useDebounced } from "../register/data";
import { conditionFor, SHOWS, useInboxSummary } from "./data";
import { ImportDrawer } from "./ImportDrawer";
import { CountTile, InboxHead, useAnnouncement } from "./InboxFrame";
import { InboxTable } from "./InboxTable";
import { LineDrawer } from "./LineDrawer";
import { type RuleDraft, RuleDrawer } from "./RuleDrawer";

const route = getRouteApi("/inbox");

const SHOW_NAMES: Record<InboxShow, MessageId> = {
  all: "inbox.show.all",
  ready: "inbox.show.ready",
  check: "inbox.show.check",
  choose: "inbox.show.choose",
  duplicates: "inbox.show.duplicates",
  dismissed: "inbox.show.dismissed",
};

export function InboxScreen() {
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const account = search.account ?? "";
  const show: InboxShow = search.show ?? "all";
  const typed = search.q ?? "";
  const filter = useDebounced(typed.trim(), 250);

  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const summary = useInboxSummary(account, show, filter);
  const [selected, setSelected] = useState<ReadonlySet<string>>(() => new Set());
  const [announcement, setAnnouncement] = useAnnouncement();
  const [shown, setShown] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [rule, setRule] = useState<RuleDraft | null>(null);
  const [paying, setPaying] = useState<PaymentStart | null>(null);

  // A new choice of lines starts with nothing selected.
  // biome-ignore lint/correctness/useExhaustiveDependencies: again when the view changes.
  useEffect(() => setSelected(new Set()), [account, show, filter]);

  function setSearch(
    change: Partial<{ account: string; show: InboxShow; q: string }>,
    replace = false,
  ) {
    void navigate({
      replace,
      search: (previous) => {
        const next: Record<string, unknown> = { ...previous, ...change };
        for (const key of ["account", "q"] as const) {
          if (next[key] === "") {
            delete next[key];
          }
        }
        if (next.show === "all") {
          delete next.show;
        }
        return next;
      },
    });
  }

  async function run(command: Command, words: (outcome: Outcome) => string) {
    try {
      const outcome = await engine.dispatch(command);
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setAnnouncement(words(outcome));
      return true;
    } catch (error) {
      problems.report(error);
      return false;
    }
  }

  const counted = (outcome: Outcome) => ("count" in outcome.result ? outcome.result.count : 0);
  const actions = {
    onEnter: (lines: string[]) =>
      void run({ type: "enterLines", lines, ready: false }, (outcome) =>
        t("inbox.entered", { count: counted(outcome) }),
      ).then((done) => done && clearSelection(lines)),
    onDismiss: (lines: string[]) =>
      void run({ type: "dismissLines", lines }, (outcome) =>
        t("inbox.dismissedCount", { count: counted(outcome) }),
      ).then((done) => done && clearSelection(lines)),
    onRestore: (lines: string[]) =>
      void run({ type: "restoreLines", lines }, (outcome) =>
        t("inbox.restoredCount", { count: counted(outcome) }),
      ).then((done) => done && clearSelection(lines)),
    onChoose: (row: InboxRow, chosen: AccountView) =>
      void run({ type: "chooseForLine", line: row.lineId, account: chosen.id }, () =>
        t("inbox.chosen", { account: chosen.path, payee: row.payee || row.memo }),
      ),
    onMakeRule: (row: InboxRow) =>
      setRule({
        condition: conditionFor(row.payee || row.memo),
        fromAccount: row.account.id,
        account: row.proposal.type === "account" ? row.proposal.account.id : "",
      }),
    onShow: (row: InboxRow) => setShown(row.lineId),
    onToggleSelect: (row: InboxRow) =>
      setSelected((current) => {
        const next = new Set(current);
        if (!next.delete(row.lineId)) {
          next.add(row.lineId);
        }
        return next;
      }),
  };

  function clearSelection(lines: string[]) {
    setSelected((current) => {
      const next = new Set(current);
      for (const line of lines) {
        next.delete(line);
      }
      return next;
    });
  }

  const selectedLines = () => [...selected];

  const data = summary.data;
  const view = data?.view;
  // Every account with lines waiting, and the one chosen even once nothing waits in it.
  const choices = useMemo(() => {
    const listed: { id: string; path: string; waiting: number }[] = (view?.accounts ?? []).map(
      (entry) => ({ id: entry.account.id, path: entry.account.path, waiting: entry.waiting }),
    );
    if (account && !listed.some((entry) => entry.id === account)) {
      const chosen = accounts.data?.accounts.find((candidate) => candidate.id === account);
      listed.push({ id: account, path: chosen?.path ?? account, waiting: 0 });
    }
    return listed;
  }, [view, account, accounts.data]);
  const allWaiting = choices.reduce((sum, entry) => sum + entry.waiting, 0);

  return (
    <>
      <aside className="sidebar inbox-sidebar">
        <div className="sidebar-head">
          <h2>{t("inbox.title")}</h2>
          <p>{t("nav.inbox.waiting", { count: allWaiting })}</p>
        </div>
        <h3>{t("inbox.sidebar.heading")}</h3>
        <nav aria-label={t("inbox.sidebar.label")}>
          <AccountChoice
            label={t("inbox.sidebar.all")}
            count={allWaiting}
            chosen={account === ""}
            onChoose={() => setSearch({ account: "" })}
          />
          {choices.map((entry) => (
            <AccountChoice
              key={entry.id}
              label={entry.path}
              count={entry.waiting}
              chosen={account === entry.id}
              onChoose={() => setSearch({ account: entry.id })}
            />
          ))}
        </nav>
      </aside>

      <main className="main">
        <div className="page register-page inbox-page">
          <ProblemBanner />
          <InboxHead onImport={() => setImporting(true)} />

          {view?.reconcile.map((offer) => (
            <div key={offer.id} className="banner banner-positive inbox-offer">
              <Icon name="checkCircle" />
              <span>
                {t("inbox.reconcileOffer", {
                  file: offer.fileName,
                  account: offer.account.path,
                  amount: formatAmount(offer.closing, offer.account.commodity, {
                    locale: readerLocale(),
                    withSymbol: true,
                  }).text,
                })}
              </span>
              <Link
                to="/account/$accountId/reconcile"
                params={{ accountId: offer.account.id }}
                search={{ statement: offer.id }}
                className="btn"
              >
                {t("inbox.reconcileOffer.action")}
              </Link>
            </div>
          ))}

          {summary.isError ? (
            <div className="banner banner-negative" role="alert">
              <Icon name="error" />
              <span>{describeError(t, summary.error)}</span>
            </div>
          ) : !view ? (
            <p className="sr-only" role="status">
              {t("app.loading")}
            </p>
          ) : (
            <>
              <div className="tiles tiles-fit">
                <CountTile
                  label={t("inbox.tile.waiting")}
                  count={view.totalCount}
                  note={t("inbox.tile.waiting.sub")}
                />
                <CountTile
                  label={t("inbox.tile.ready")}
                  count={view.ready}
                  note={t("inbox.tile.ready.sub")}
                />
                <CountTile
                  label={t("inbox.tile.check")}
                  count={view.check}
                  note={t("inbox.tile.check.sub")}
                />
                <CountTile
                  label={t("inbox.tile.choose")}
                  count={view.choose}
                  note={t("inbox.tile.choose.sub")}
                />
              </div>

              <div className="control-strip">
                {/* In a window too narrow for the sidebar, the same choice of account. */}
                <select
                  className="inbox-account-choice"
                  aria-label={t("inbox.sidebar.label")}
                  value={account}
                  onChange={(event) => setSearch({ account: event.target.value })}
                >
                  <option value="">
                    {t("inbox.choice", { account: t("inbox.sidebar.all"), count: allWaiting })}
                  </option>
                  {choices.map((entry) => (
                    <option key={entry.id} value={entry.id}>
                      {t("inbox.choice", { account: entry.path, count: entry.waiting })}
                    </option>
                  ))}
                </select>
                <input
                  type="search"
                  className="register-search"
                  aria-label={t("inbox.search.label")}
                  placeholder={t("inbox.search.placeholder")}
                  value={typed}
                  onChange={(event) => setSearch({ q: event.target.value }, true)}
                />
                <fieldset className="segmented inbox-show">
                  <legend className="sr-only">{t("inbox.show.label")}</legend>
                  {SHOWS.map((choice) => (
                    <button
                      key={choice}
                      type="button"
                      aria-pressed={show === choice}
                      onClick={() => setSearch({ show: choice })}
                    >
                      {t(SHOW_NAMES[choice])}
                    </button>
                  ))}
                </fieldset>
                {(data.filter || show !== "all") && (
                  <span className="label">
                    {t("inbox.showing", {
                      shown: view.matchCount,
                      total: show === "dismissed" ? view.dismissed : view.totalCount,
                    })}
                  </span>
                )}
                {view.ignored.length > 0 && (
                  <span className="status status-warning">
                    <Icon name="warning" size={18} />
                    {t("inbox.ignored", { terms: view.ignored.join(", ") })}
                  </span>
                )}
                <span className="grow" />
                <span className="register-note" role="status">
                  {announcement}
                </span>
                {selected.size > 0 &&
                  (show === "dismissed" ? (
                    <button
                      type="button"
                      className="btn"
                      onClick={() => actions.onRestore(selectedLines())}
                    >
                      <Icon name="restore" />
                      {t("inbox.restoreSelected", { count: selected.size })}
                    </button>
                  ) : (
                    <>
                      <button
                        type="button"
                        className="btn"
                        onClick={() => actions.onDismiss(selectedLines())}
                      >
                        {t("inbox.dismissSelected", { count: selected.size })}
                      </button>
                      <button
                        type="button"
                        className="btn"
                        onClick={() => actions.onEnter(selectedLines())}
                      >
                        {t("inbox.enterSelected", { count: selected.size })}
                      </button>
                    </>
                  ))}
                {/* The one primary action, while anything is ready to enter; an empty inbox
                    offers the import instead. */}
                {view.ready > 0 && show !== "dismissed" && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    onClick={() =>
                      void run(
                        {
                          type: "enterLines",
                          lines: [],
                          ready: true,
                          ...(account ? { account } : {}),
                        },
                        (outcome) => t("inbox.entered", { count: counted(outcome) }),
                      )
                    }
                  >
                    <Icon name="check" />
                    {t("inbox.enterReady", { count: view.ready })}
                  </button>
                )}
              </div>

              {view.matchCount === 0 ? (
                <Empty
                  waiting={view.totalCount}
                  show={show}
                  filtered={Boolean(data.filter)}
                  onImport={() => setImporting(true)}
                  onShowAll={() => setSearch({ show: "all", q: "" })}
                />
              ) : (
                <InboxTable
                  account={account}
                  show={show}
                  filter={data.filter}
                  count={view.matchCount}
                  accounts={accounts.data?.accounts ?? []}
                  selected={selected}
                  {...actions}
                />
              )}
            </>
          )}
        </div>
      </main>

      <LineDrawer
        id={shown}
        onClose={() => setShown(null)}
        onMakeRule={(draft) => {
          setShown(null);
          setRule(draft);
        }}
        onAnnounce={setAnnouncement}
        onRecordPayment={(start) => {
          setShown(null);
          setPaying(start);
        }}
      />
      <PaymentDrawer
        start={paying}
        onClose={() => {
          setPaying(null);
          backToTheList();
        }}
        onDone={setAnnouncement}
      />
      <ImportDrawer
        isOpen={importing}
        account={account}
        onClose={() => setImporting(false)}
        onImported={(text) => {
          setImporting(false);
          setAnnouncement(text);
        }}
      />
      <RuleDrawer draft={rule} onClose={() => setRule(null)} onSaved={setAnnouncement} />
    </>
  );
}

function AccountChoice(props: {
  label: string;
  count: number;
  chosen: boolean;
  onChoose: () => void;
}) {
  const t = useT();
  return (
    <button
      type="button"
      className="nav-item"
      aria-current={props.chosen ? "true" : undefined}
      onClick={props.onChoose}
    >
      <span className="account-link-name">{props.label}</span>
      <span className="num">
        <span aria-hidden="true">{props.count}</span>
        <span className="sr-only">{t("nav.inbox.waiting", { count: props.count })}</span>
      </span>
    </button>
  );
}

function Empty(props: {
  waiting: number;
  show: InboxShow;
  filtered: boolean;
  onImport: () => void;
  onShowAll: () => void;
}) {
  const t = useT();
  if (props.show === "dismissed" && !props.filtered) {
    return (
      <div className="card">
        <div className="empty">
          <p>{t("inbox.dismissed.empty")}</p>
        </div>
      </div>
    );
  }
  if (props.waiting === 0 && props.show === "all" && !props.filtered) {
    return (
      <div className="card pattern-blocks">
        <div className="empty">
          <h3>{t("inbox.empty.title")}</h3>
          <p>{t("inbox.empty.body")}</p>
          <button type="button" className="btn btn-primary" onClick={props.onImport}>
            <Icon name="upload" />
            {t("inbox.import")}
          </button>
        </div>
      </div>
    );
  }
  return (
    <div className="card">
      <div className="empty">
        <h3>{t("inbox.noMatch.title")}</h3>
        <p>{t("inbox.noMatch.body")}</p>
        <button type="button" className="btn" onClick={props.onShowAll}>
          {t("inbox.show.all")}
        </button>
      </div>
    </div>
  );
}

/**
 * Where focus goes once a payment drawer opened from a line closes. It came from the line in
 * full, which is gone by then, so focus would be left nowhere: it goes back to the list's
 * current row instead, which the list moves on once the line is entered, or to the page's
 * heading when no line is left. It waits for the next frame, so that a place the drawer could
 * give back itself is kept.
 */
function backToTheList() {
  const go = () => {
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (!lost) {
      return;
    }
    const row = document.querySelector<HTMLElement>('.inbox-page [role="grid"] tr[tabindex="0"]');
    if (row) {
      row.focus();
      return;
    }
    const heading = document.querySelector<HTMLElement>(".inbox-page h1");
    if (heading) {
      heading.tabIndex = -1;
      heading.focus();
    }
  };
  requestAnimationFrame(() => setTimeout(go, 0));
}
