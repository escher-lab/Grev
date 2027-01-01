// Reconciling an account against a bank statement. The statement's date and closing
// balance sit in the control strip; the figures say how far what is ticked is from the
// statement; the transactions not yet reconciled are ticked off below. Finish when nothing
// differs, keep the ticks for later, or post what differs as an adjustment.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link, useBlocker } from "@tanstack/react-router";
import { type ReactNode, useCallback, useId, useMemo, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { PageProblem } from "../../components/PageProblem";
import { Tile } from "../../components/Tile";
import type {
  AccountKind,
  Command,
  Outcome,
  ReconcileAdjustment,
  ReconcileEntry,
  ReconcileView,
  ReconciliationView,
} from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import {
  canonical,
  evaluateFigure,
  formatDate,
  numberMarks,
  today,
  toMinor,
} from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";
import { useAnnouncement } from "../inbox/InboxFrame";
import { AdjustmentDialog } from "./AdjustmentDialog";
import { PastReconciliations } from "./PastReconciliations";
import { ReconcileTable } from "./ReconcileTable";

const route = getRouteApi("/account/$accountId/reconcile");

export function ReconcileScreen() {
  const { accountId } = route.useParams();
  const search = route.useSearch();
  const engine = useEngine();
  const t = useT();
  const statement = search.statement ?? "";
  const reconcile = useQuery({
    queryKey: keys.reconcile(accountId, statement),
    queryFn: () => engine.reconcile({ account: accountId, ...(statement ? { statement } : {}) }),
  });
  // Kept here, so that what was done is still said once the form starts afresh.
  const [announcement, announce] = useAnnouncement(accountId);
  const view = reconcile.data;

  return (
    <main className="main">
      <div className="page register-page reconcile-page">
        <ProblemBanner />
        {reconcile.isError ? (
          <PageProblem title={t("register.reconcile")}>
            {describeError(t, reconcile.error)}
          </PageProblem>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <ReconcileForm
            key={formKey(view)}
            view={view}
            announcement={announcement}
            onAnnounce={announce}
          />
        )}
      </div>
    </main>
  );
}

/** A fresh form for each statement, and after each reconciliation finished or reopened. */
function formKey(view: ReconcileView): string {
  return [view.account.id, view.statement?.id ?? "", view.reconciliations[0]?.id ?? ""].join("|");
}

function ReconcileForm(props: {
  view: ReconcileView;
  announcement: ReactNode;
  onAnnounce: (text: string) => void;
}) {
  const { view } = props;
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  const dateId = useId();
  const closingId = useId();
  const account = view.account;
  const commodity = account.commodity;
  const scale = commodity.scale;
  const sign = naturalSign(account.kind);
  const offered = view.statement;
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });

  const [date, setDate] = useState(() => offered?.date ?? today());
  const [closingText, setClosingText] = useState(() =>
    offered ? editable(offered.closing, locale) : "",
  );
  // To begin with, what the bank has already shown: the cleared transactions up to the
  // statement's date.
  const initial = useMemo(
    () => clearedUpTo(view.entries, offered?.date ?? today()),
    [view.entries, offered],
  );
  const [ticked, setTicked] = useState<ReadonlySet<string>>(initial);
  const [adjusting, setAdjusting] = useState(false);
  const [busy, setBusy] = useState(false);

  const upTo = useMemo(() => view.entries.filter((entry) => entry.date <= date), [view, date]);
  const after = useMemo(() => view.entries.filter((entry) => entry.date > date), [view, date]);

  const closing = closingText.trim() === "" ? null : evaluateFigure(closingText, scale, locale);
  const closingInvalid = closingText.trim() !== "" && closing === null;
  const closingMinor = closing === null ? null : toMinor(closing, scale);
  const openingMinor = toMinor(view.opening, scale) ?? 0n;
  let tickedMinor = 0n;
  let tickedCount = 0;
  for (const entry of view.entries) {
    if (ticked.has(entry.splitId)) {
      tickedMinor += (toMinor(entry.amount, scale) ?? 0n) * sign;
      tickedCount += 1;
    }
  }
  const difference = closingMinor === null ? null : closingMinor - openingMinor - tickedMinor;
  const balanced = difference === 0n;
  const beforeLatest = view.latestDate !== null && date !== "" && date < view.latestDate;
  const dateValid = /^\d{4}-\d{2}-\d{2}$/.test(date) && !beforeLatest;
  const dirty = !sameSet(ticked, initial);

  // Leaving with ticks not yet saved asks first.
  const blocker = useBlocker({
    shouldBlockFn: () => dirty && !busy,
    enableBeforeUnload: () => dirty,
    withResolver: true,
  });

  const toggle = useCallback((entry: ReconcileEntry) => {
    setTicked((current) => {
      const next = new Set(current);
      if (!next.delete(entry.splitId)) {
        next.add(entry.splitId);
      }
      return next;
    });
  }, []);

  async function run(command: Command, words: (outcome: Outcome) => string) {
    setBusy(true);
    try {
      const outcome = await engine.dispatch(command);
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onAnnounce(words(outcome));
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  function finish(adjustment?: ReconcileAdjustment) {
    if (closing === null) {
      return;
    }
    const shown = formatAmount(closing, commodity, { locale, withSymbol: true }).text;
    void run(
      {
        type: "finishReconciliation",
        account: account.id,
        statementDate: date,
        closing,
        splits: [...ticked],
        ...(offered ? { statement: offered.id } : {}),
        ...(adjustment ? { adjustment } : {}),
      },
      () => t("reconcile.finished", { account: account.name, amount: shown }),
    );
  }

  function save() {
    // What is ticked is cleared; of the rest, those up to the date are not. Those after it,
    // left alone here, keep what they were.
    const uncleared = upTo
      .filter((entry) => !ticked.has(entry.splitId))
      .map((entry) => entry.splitId);
    void run(
      { type: "saveReconciliation", account: account.id, cleared: [...ticked], uncleared },
      (outcome) =>
        t("reconcile.savedTicks", {
          count: "count" in outcome.result ? outcome.result.count : 0,
        }),
    );
  }

  function reopen(reconciliation: ReconciliationView) {
    void run({ type: "reopenReconciliation", id: reconciliation.id }, () =>
      t("reconcile.reopened", { date: formatDate(reconciliation.statementDate, locale) }),
    );
  }

  const others = offeredAccounts(accounts.data?.accounts ?? [], {
    commodity: commodity.id,
  }).filter((candidate) => candidate.id !== account.id);
  const differenceText =
    difference === null ? "" : formatAmount(canonical(difference, scale), commodity, { locale });

  return (
    <>
      <div className="page-head">
        <div>
          <h1>{t("reconcile.title", { account: account.name })}</h1>
          <p>{t("register.subtitle", { path: account.path, commodity: commodity.code })}</p>
        </div>
        <div className="page-actions">
          <Link to="/account/$accountId" params={{ accountId: account.id }} className="btn">
            {t("reconcile.backToRegister")}
          </Link>
        </div>
      </div>

      <div className="tiles tiles-fit">
        <Tile
          label={t("reconcile.tile.opening")}
          amount={view.opening}
          commodity={commodity}
          note={t("reconcile.tile.opening.sub")}
        />
        <Tile
          label={t("reconcile.tile.ticked")}
          amount={canonical(tickedMinor, scale)}
          commodity={commodity}
          note={t("reconcile.tile.ticked.sub", { count: tickedCount })}
        />
        <div className="tile">
          <span className="label">{t("reconcile.tile.statement")}</span>
          <span className="value">
            {closing === null ? (
              <span className="muted">{t("reconcile.tile.statement.none")}</span>
            ) : (
              <Figure amount={closing} commodity={commodity} withSymbol />
            )}
          </span>
          {dateValid && (
            <span className="sub">
              {t("reconcile.tile.statement.sub", { date: formatDate(date, locale) })}
            </span>
          )}
        </div>
        <div className="tile">
          <span className="label">{t("reconcile.tile.difference")}</span>
          <span className="value">
            {difference === null ? (
              <span className="muted">{t("reconcile.tile.statement.none")}</span>
            ) : (
              <Figure amount={canonical(difference, scale)} commodity={commodity} withSymbol />
            )}
          </span>
          {difference !== null &&
            (balanced ? (
              <span className="status status-positive">
                <Icon name="checkCircle" size={18} />
                {t("reconcile.balanced")}
              </span>
            ) : (
              <span className="status status-warning">
                <Icon name="warning" size={18} />
                {t("reconcile.outBy", { amount: differenceText ? differenceText.magnitude : "" })}
              </span>
            ))}
        </div>
      </div>

      <div className="control-strip reconcile-strip">
        <label className="strip-field" htmlFor={dateId}>
          <span className="label">{t("reconcile.date")}</span>
          <input
            id={dateId}
            type="date"
            value={date}
            aria-invalid={!dateValid || undefined}
            onChange={(event) => setDate(event.target.value)}
          />
        </label>
        <label className="strip-field" htmlFor={closingId}>
          <span className="label">{t("reconcile.closing")}</span>
          <input
            id={closingId}
            type="text"
            inputMode="decimal"
            className="reconcile-closing"
            value={closingText}
            aria-invalid={closingInvalid || undefined}
            onChange={(event) => setClosingText(event.target.value)}
          />
        </label>
        {offered && (
          <span className="status">
            <Icon name="file" size={18} />
            {t("reconcile.fromStatement", { file: offered.fileName })}
          </span>
        )}
        <span className="grow" />
        <div className="strip-actions">
          <button
            type="button"
            className="btn"
            onClick={() =>
              setTicked((current) => new Set([...current, ...upTo.map((entry) => entry.splitId)]))
            }
          >
            {t("reconcile.tickAll")}
          </button>
          <button type="button" className="btn" onClick={() => setTicked(new Set())}>
            {t("reconcile.untickAll")}
          </button>
          <button type="button" className="btn" disabled={busy || !dirty} onClick={save}>
            {t("reconcile.save")}
          </button>
          {difference !== null && !balanced && (
            <button
              type="button"
              className="btn"
              disabled={busy || !dateValid}
              onClick={() => setAdjusting(true)}
            >
              {t("reconcile.adjust")}
            </button>
          )}
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy || !balanced || !dateValid}
            onClick={() => finish()}
          >
            <Icon name="check" />
            {t("reconcile.finish")}
          </button>
        </div>
      </div>
      <p className="register-note reconcile-problem" role="status">
        {props.announcement}
      </p>
      {beforeLatest && view.latestDate && (
        <p className="field-error reconcile-problem" role="alert">
          {t("error.reconcile.before_latest", { latest: formatDate(view.latestDate, locale) })}
        </p>
      )}
      {closingInvalid && (
        <p className="field-error reconcile-problem" role="alert">
          {t("reconcile.closing.invalid")}
        </p>
      )}
      {!offered && closingText.trim() === "" && (
        <p className="muted reconcile-problem">{t("reconcile.typeIt")}</p>
      )}

      {view.entries.length === 0 ? (
        <div className="card">
          <div className="empty">
            <h2>{t("reconcile.empty.title")}</h2>
            <p>{t("reconcile.empty.body")}</p>
          </div>
        </div>
      ) : (
        <ReconcileTable
          upTo={upTo}
          after={after}
          ticked={ticked}
          kind={account.kind}
          commodity={commodity}
          onToggle={toggle}
        />
      )}

      <PastReconciliations
        reconciliations={view.reconciliations}
        commodity={commodity}
        onReopen={reopen}
      />

      <AdjustmentDialog
        isOpen={adjusting}
        amount={differenceText ? differenceText.text : ""}
        date={formatDate(date, locale)}
        accounts={others}
        onConfirm={(adjustment) => {
          setAdjusting(false);
          finish(adjustment);
        }}
        onCancel={() => setAdjusting(false)}
      />
      <ConfirmDialog
        isOpen={blocker.status === "blocked"}
        title={t("reconcile.leave.title")}
        body={t("reconcile.leave.body")}
        confirmLabel={t("reconcile.leave.confirm")}
        cancelLabel={t("reconcile.leave.stay")}
        onConfirm={() => blocker.proceed?.()}
        onCancel={() => blocker.reset?.()}
      />
    </>
  );
}

/** The sign that turns the ledger's debits-positive figures into the way a person reads
 * the account: money held and spent positive, money owed and earned positive too. */
function naturalSign(kind: AccountKind): bigint {
  return kind === "asset" || kind === "expense" ? 1n : -1n;
}

/** Canonical decimal text as the reader types figures, so it can be edited as it is. */
function editable(amount: string, locale: string): string {
  return amount.replace(".", numberMarks(locale).decimal);
}

function clearedUpTo(entries: readonly ReconcileEntry[], date: string): ReadonlySet<string> {
  return new Set(
    entries.filter((entry) => entry.cleared && entry.date <= date).map((entry) => entry.splitId),
  );
}

function sameSet(a: ReadonlySet<string>, b: ReadonlySet<string>): boolean {
  if (a.size !== b.size) {
    return false;
  }
  for (const item of a) {
    if (!b.has(item)) {
      return false;
    }
  }
  return true;
}
