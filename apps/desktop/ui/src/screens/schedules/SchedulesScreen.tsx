// Transactions that repeat: what is due now, to enter or skip, then every schedule with how
// it repeats and when it next falls. A schedule is made or changed in a drawer; "Repeat
// this" on a transaction opens one made from it.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { Command, DueDate, Outcome, ScheduleView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { evaluateFigure, formatDate, today } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import { CountTile, useAnnouncement } from "../inbox/InboxFrame";
import {
  describeRepeat,
  draftFromSchedule,
  draftFromTransaction,
  emptyDraft,
  invoiceWords,
  type ScheduleDraft,
} from "./draft";
import { ScheduleDrawer } from "./ScheduleDrawer";

const route = getRouteApi("/schedules");

export function SchedulesScreen() {
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  const schedules = useQuery({
    queryKey: keys.schedules(day),
    queryFn: () => engine.schedules({ today: day }),
  });
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const book = useQuery({ queryKey: keys.bookInfo, queryFn: () => engine.book() });
  const [announcement, announce] = useAnnouncement();
  const [editing, setEditing] = useState<ScheduleDraft | null>(null);
  // Amounts typed for due dates, by schedule and date.
  const [amounts, setAmounts] = useState<Record<string, string>>({});

  // "Repeat this" on a transaction: a new schedule made from it, opened once.
  const from = search.from;
  const source = useQuery({
    queryKey: keys.transaction(from ?? ""),
    queryFn: () => engine.transaction(from ?? ""),
    enabled: Boolean(from),
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, when the transaction arrives.
  useEffect(() => {
    if (from && source.data) {
      setEditing(draftFromTransaction(source.data, locale));
      void navigate({ search: {}, replace: true });
    }
  }, [from, source.data]);

  async function run(command: Command, words: (outcome: Outcome) => string) {
    try {
      const outcome = await engine.dispatch(command);
      await queryClient.invalidateQueries({ queryKey: keys.book });
      announce(words(outcome));
      return true;
    } catch (error) {
      problems.report(error);
      return false;
    }
  }

  const counted = (outcome: Outcome) => ("count" in outcome.result ? outcome.result.count : 0);
  /** The dates entered, then any invoices they issued or left as drafts. */
  const enteredWords = (outcome: Outcome) => {
    const result = outcome.result;
    return [
      t("schedules.entered", { count: counted(outcome) }),
      ...(result.type === "scheduledEntered" ? invoiceWords(t, result) : []),
    ].join(". ");
  };
  const view = schedules.data;
  const byId = new Map((view?.schedules ?? []).map((schedule) => [schedule.id, schedule]));
  const keyOf = (due: DueDate) => `${due.scheduleId}|${due.date}`;

  /** The amounts to enter a due date with, where some were typed; else the schedule's own. */
  function amountsFor(due: DueDate): string[] | undefined {
    const schedule = byId.get(due.scheduleId);
    const typed = amounts[keyOf(due)];
    if (!schedule || typed === undefined || !isSimple(schedule)) {
      return undefined;
    }
    const figure = evaluateFigure(typed, schedule.currency.scale, locale);
    if (figure === null || figure.startsWith("-")) {
      return undefined;
    }
    return schedule.splits.map((split) => (split.amount.startsWith("-") ? `-${figure}` : figure));
  }

  function enter(due: readonly DueDate[]) {
    void run(
      {
        type: "enterScheduled",
        items: due.map((item) => {
          const given = amountsFor(item);
          return {
            schedule: item.scheduleId,
            date: item.date,
            ...(given ? { amounts: given } : {}),
          };
        }),
      },
      enteredWords,
    ).then((done) => {
      if (done) {
        setAmounts({});
      }
    });
  }

  function skip(due: DueDate) {
    void run(
      { type: "skipScheduled", items: [{ schedule: due.scheduleId, date: due.date }] },
      (outcome) => t("schedules.skipped", { count: counted(outcome) }),
    );
  }

  const newSchedule = () => setEditing(emptyDraft(day, book.data?.baseCurrency.code ?? "USD"));

  return (
    <main className="main">
      <div className="page schedules-page">
        <ProblemBanner />
        <div className="page-head">
          <div>
            <h1>{t("schedules.title")}</h1>
            <p>{t("schedules.subtitle")}</p>
          </div>
          {view && view.schedules.length > 0 && (
            <div className="page-actions">
              <button type="button" className="btn" onClick={newSchedule}>
                <Icon name="plus" />
                {t("schedules.new")}
              </button>
            </div>
          )}
        </div>
        <p className="register-note schedules-note" role="status">
          {announcement}
        </p>

        {schedules.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, schedules.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : view.schedules.length === 0 ? (
          <div className="card pattern-blocks">
            <div className="empty">
              <h2>{t("schedules.empty.title")}</h2>
              <p>{t("schedules.empty.body")}</p>
              <button type="button" className="btn btn-primary" onClick={newSchedule}>
                <Icon name="plus" />
                {t("schedules.new")}
              </button>
            </div>
          </div>
        ) : (
          <>
            <div className="tiles tiles-fit">
              <CountTile
                label={t("schedules.tile.due")}
                count={view.due.length}
                note={t("schedules.tile.due.sub")}
              />
              <CountTile
                label={t("schedules.tile.soon")}
                count={view.upcoming}
                note={t("schedules.tile.soon.sub")}
              />
              <CountTile
                label={t("schedules.tile.going")}
                count={view.active}
                note={t("schedules.tile.going.sub")}
              />
            </div>

            <section className="schedules-section" aria-labelledby="schedules-due">
              <div className="schedules-section-head">
                <h2 id="schedules-due">{t("schedules.due.title")}</h2>
                {view.due.length > 0 && (
                  <button type="button" className="btn btn-primary" onClick={() => enter(view.due)}>
                    <Icon name="check" />
                    {t("schedules.enterAll", { count: view.due.length })}
                  </button>
                )}
              </div>
              {view.due.length === 0 ? (
                <p className="muted">{t("schedules.due.empty")}</p>
              ) : (
                <TableScroll>
                  <table className="table">
                    <caption className="sr-only">{t("schedules.due.caption")}</caption>
                    <thead>
                      <tr>
                        <th scope="col">{t("schedules.column.date")}</th>
                        <th scope="col">{t("schedules.column.description")}</th>
                        <th scope="col">{t("schedules.column.accounts")}</th>
                        <th scope="col" className="num">
                          {t("schedules.column.amount")}
                        </th>
                        <th scope="col">
                          <span className="sr-only">{t("schedules.column.actions")}</span>
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {view.due.map((due) => {
                        const schedule = byId.get(due.scheduleId);
                        if (!schedule) {
                          return null;
                        }
                        const date = formatDate(due.date, locale);
                        return (
                          <tr key={keyOf(due)} className="table-row-h">
                            <td>{date}</td>
                            <td>
                              <span className="schedule-name">{schedule.description}</span>
                              {due.automatic && (
                                <span className="muted schedule-name">
                                  {t("schedules.automatic")}
                                </span>
                              )}
                            </td>
                            <td>
                              <WhatItMakes t={t} schedule={schedule} />
                            </td>
                            <td className="num">
                              {isSimple(schedule) ? (
                                <input
                                  type="text"
                                  inputMode="decimal"
                                  className="schedule-amount"
                                  aria-label={t("schedules.amountFor", {
                                    description: schedule.description,
                                    date,
                                  })}
                                  value={
                                    amounts[keyOf(due)] ??
                                    formatAmount(schedule.amount, schedule.currency, { locale })
                                      .magnitude
                                  }
                                  onChange={(event) =>
                                    setAmounts((current) => ({
                                      ...current,
                                      [keyOf(due)]: event.target.value,
                                    }))
                                  }
                                />
                              ) : (
                                <Figure amount={schedule.amount} commodity={schedule.currency} />
                              )}
                            </td>
                            <td>
                              <div className="row-actions">
                                <button
                                  type="button"
                                  className="btn"
                                  aria-label={t("schedules.enterOne", {
                                    description: schedule.description,
                                    date,
                                  })}
                                  onClick={() => enter([due])}
                                >
                                  <Icon name="check" />
                                  {t("schedules.enter")}
                                </button>
                                <button
                                  type="button"
                                  className="btn"
                                  aria-label={t("schedules.skipOne", {
                                    description: schedule.description,
                                    date,
                                  })}
                                  onClick={() => skip(due)}
                                >
                                  <Icon name="skip" />
                                  {t("schedules.skip")}
                                </button>
                              </div>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </TableScroll>
              )}
            </section>

            <section className="schedules-section" aria-labelledby="schedules-all">
              <h2 id="schedules-all">{t("schedules.all.title")}</h2>
              <TableScroll>
                <table className="table">
                  <caption className="sr-only">{t("schedules.all.caption")}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{t("schedules.column.description")}</th>
                      <th scope="col">{t("schedules.column.accounts")}</th>
                      <th scope="col" className="num">
                        {t("schedules.column.amount")}
                      </th>
                      <th scope="col">{t("schedules.column.repeats")}</th>
                      <th scope="col">{t("schedules.column.next")}</th>
                      <th scope="col">{t("schedules.column.entry")}</th>
                      <th scope="col">{t("schedules.column.state")}</th>
                      <th scope="col">
                        <span className="sr-only">{t("schedules.column.actions")}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {view.schedules.map((schedule) => (
                      <tr key={schedule.id} className="table-row-h">
                        <td>{schedule.description}</td>
                        <td>
                          <WhatItMakes t={t} schedule={schedule} />
                        </td>
                        <td className="num">
                          <Figure amount={schedule.amount} commodity={schedule.currency} />
                        </td>
                        <td className="col-words">{describeRepeat(t, schedule.repeat, locale)}</td>
                        <td>
                          {schedule.next ? (
                            formatDate(schedule.next, locale)
                          ) : (
                            <span className="muted">{t("schedules.state.ended")}</span>
                          )}
                        </td>
                        <td>
                          {t(
                            schedule.entry === "automatic"
                              ? "schedules.entry.automatic"
                              : "schedules.entry.ask",
                          )}
                        </td>
                        <td>
                          <State t={t} schedule={schedule} />
                        </td>
                        <td>
                          <div className="row-actions">
                            {schedule.invoice ? (
                              // An invoice schedule is changed on its template's own page.
                              <Link
                                to="/business/invoice/$id"
                                params={{ id: schedule.invoice.template }}
                                className="btn btn-icon"
                                aria-label={t("schedules.openTemplate", {
                                  description: schedule.description,
                                })}
                                title={t("schedules.openTemplate", {
                                  description: schedule.description,
                                })}
                              >
                                <Icon name="edit" />
                              </Link>
                            ) : (
                              <button
                                type="button"
                                className="btn btn-icon"
                                aria-label={t("schedules.edit", {
                                  description: schedule.description,
                                })}
                                title={t("schedules.edit", { description: schedule.description })}
                                onClick={() => setEditing(draftFromSchedule(schedule, locale))}
                              >
                                <Icon name="edit" />
                              </button>
                            )}
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </TableScroll>
            </section>
          </>
        )}
      </div>

      <ScheduleDrawer
        draft={editing}
        accounts={accounts.data?.accounts ?? []}
        commodities={commoditiesOf(accounts.data?.accounts ?? [])}
        onClose={() => setEditing(null)}
        onSaved={announce}
      />
    </main>
  );
}

function State({ t, schedule }: { t: Translate; schedule: ScheduleView }) {
  if (schedule.next === null) {
    return (
      <span className="status">
        <Icon name="checkCircle" size={18} />
        {t("schedules.state.ended")}
      </span>
    );
  }
  return schedule.enabled ? (
    <span className="status status-positive">
      <Icon name="repeat" size={18} />
      {t("schedules.state.on")}
    </span>
  ) : (
    <span className="status">
      <Icon name="pause" size={18} />
      {t("schedules.state.off")}
    </span>
  );
}

/** Where a schedule's money comes from and goes; or for one that makes invoices, whom they
 * are to, whether each is issued or left as a draft, and the account the first will make. */
function WhatItMakes({ t, schedule }: { t: Translate; schedule: ScheduleView }) {
  if (schedule.invoice) {
    return (
      <>
        <Link to="/business/invoice/$id" params={{ id: schedule.invoice.template }}>
          {t("schedules.invoice", { name: schedule.invoice.contactName })}
        </Link>
        <span className="muted schedule-name">
          {t(schedule.invoice.issues ? "schedules.invoice.issues" : "schedules.invoice.drafts")}
        </span>
        {/* One left as a draft says so when it is issued. */}
        {schedule.invoice.issues && schedule.invoice.makes && (
          <span className="muted schedule-name">
            {t("schedules.invoice.makes", { account: schedule.invoice.makes.path })}
          </span>
        )}
      </>
    );
  }
  return <>{accountsOf(t, schedule)}</>;
}

/** Whether a schedule moves one amount from one account to another. */
function isSimple(schedule: ScheduleView): boolean {
  return (
    schedule.splits.length === 2 &&
    schedule.splits.filter((split) => split.amount.startsWith("-")).length === 1
  );
}

/** Where a schedule's money comes from and goes, in a few words. */
function accountsOf(t: Translate, schedule: ScheduleView): string {
  const from = schedule.splits.filter((split) => split.amount.startsWith("-"));
  const to = schedule.splits.filter((split) => !split.amount.startsWith("-"));
  const names = (splits: ScheduleView["splits"]) =>
    splits.map((split) => split.account.path).join(", ");
  return t("schedules.fromTo", { from: names(from), to: names(to) });
}

/** The commodities the accounts hold, once each. */
function commoditiesOf(accounts: readonly { commodity: ScheduleView["currency"] }[]) {
  const seen = new Map<string, ScheduleView["currency"]>();
  for (const account of accounts) {
    seen.set(account.commodity.code, account.commodity);
  }
  return [...seen.values()];
}
