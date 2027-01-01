// Budgets: what is planned for each account, set against what actually happened, one period
// at a time or a year at a time. A budget is made or changed in one drawer, and what it
// plans for an account in another.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { type CSSProperties, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import { Tile } from "../../components/Tile";
import { untilTheEnd } from "../../components/untilTheEnd";
import type { BudgetRowView, BudgetView, CommodityView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { canonical, today, toMinor } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { type BudgetDraft, BudgetDrawer, budgetDraftOf, newBudgetDraft } from "./BudgetDrawer";
import { PlanDrawer, type PlanTarget } from "./PlanDrawer";
import { leftToSpend, type Standing, shareOf, spanLabel, standingOf } from "./periods";

const route = getRouteApi("/budgets");

export function BudgetsScreen() {
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  const budgets = useQuery({ queryKey: keys.budgets, queryFn: () => engine.budgets() });
  const list = budgets.data?.budgets ?? [];
  const chosen = list.find((budget) => budget.id === search.budget) ?? list[0];
  const span = search.span ?? "period";
  // A budget cannot be asked for once it is deleted, and the list still has it for a moment.
  const [going, setGoing] = useState<string | null>(null);
  const shown = useQuery({
    queryKey: keys.budget(chosen?.id ?? "", search.period ?? -1, span, day),
    queryFn: () =>
      engine.budget({
        id: chosen?.id ?? "",
        ...(search.period !== undefined ? { period: search.period } : {}),
        span,
        today: day,
      }),
    enabled: chosen !== undefined && chosen.id !== going,
    // Moving between periods keeps the last one on screen until the next arrives.
    placeholderData: (previous) => (previous?.budget.id === chosen?.id ? previous : undefined),
  });
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const [announcement, announce] = useAnnouncement();
  const [editing, setEditing] = useState<BudgetDraft | null>(null);
  const [planning, setPlanning] = useState<PlanTarget | null>(null);

  /** Shows a period of the chosen budget, alone or with the rest of its year. */
  const go = (period: number | undefined, nextSpan: "period" | "year" = span) =>
    void navigate({
      search: {
        ...(chosen ? { budget: chosen.id } : {}),
        ...(period !== undefined ? { period } : {}),
        ...(nextSpan === "year" ? { span: "year" as const } : {}),
      },
    });

  const view = shown.data;
  const newBudget = () => setEditing(newBudgetDraft(day));

  return (
    <main className="main">
      <div className="page budgets-page">
        <ProblemBanner />
        <div className="page-head">
          <div>
            <h1>{t("budgets.title")}</h1>
            <p>{t("budgets.subtitle")}</p>
          </div>
          {chosen && (
            <div className="page-actions">
              <button type="button" className="btn" onClick={newBudget}>
                <Icon name="plus" />
                {t("budgets.new")}
              </button>
            </div>
          )}
        </div>
        <p className="register-note schedules-note" role="status">
          {announcement}
        </p>

        {budgets.isError || shown.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, budgets.error ?? shown.error)}</span>
          </div>
        ) : !budgets.data ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : !chosen ? (
          <div className="card pattern-blocks">
            <div className="empty">
              <h2>{t("budgets.empty.title")}</h2>
              <p>{t("budgets.empty.body")}</p>
              <button type="button" className="btn btn-primary" onClick={newBudget}>
                <Icon name="plus" />
                {t("budgets.new")}
              </button>
            </div>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <Shown
            t={t}
            locale={locale}
            view={view}
            budgets={list}
            onChoose={(id) => void navigate({ search: { budget: id } })}
            onGo={go}
            onChange={() => setEditing(budgetDraftOf(view.budget))}
            onPlan={(row) =>
              setPlanning({
                budget: view.budget,
                account: row?.account ?? null,
                amounts: row?.amounts ?? [],
              })
            }
          />
        )}
      </div>

      <BudgetDrawer
        draft={editing}
        onClose={() => setEditing(null)}
        onDone={(text, id) => {
          announce(text);
          void navigate({ search: id ? { budget: id } : {} });
        }}
        onDeleting={setGoing}
      />
      <PlanDrawer
        target={planning}
        accounts={(accounts.data?.accounts ?? []).filter(
          (account) => !view?.rows.some((row) => row.planned && row.account.id === account.id),
        )}
        onClose={() => setPlanning(null)}
        onDone={announce}
      />
    </main>
  );
}

/** A budget as shown: the control strip, the headline figures, and every account. */
function Shown(props: {
  t: Translate;
  locale: string;
  view: BudgetView;
  budgets: readonly { id: string; name: string }[];
  onChoose: (id: string) => void;
  onGo: (period: number | undefined, span?: "period" | "year") => void;
  onChange: () => void;
  onPlan: (row: BudgetRowView | null) => void;
}) {
  const { t, locale, view } = props;
  const unit = view.budget.period;
  const label = spanLabel(t, view.from, view.to, locale);
  const base = view.baseCurrency;
  const ended = view.to < view.today;
  const left = leftToSpend(view.spending.budget, view.spending.actual, base.scale);
  const over = left.startsWith("-");
  const money = (amount: string) => formatAmount(amount, base, { locale, withSymbol: true }).text;
  // Back to the period today falls in, where the one shown is another.
  const away = view.current !== null && (view.current < view.first || view.current > view.last);

  return (
    <>
      <div className="control-strip budgets-strip">
        {props.budgets.length > 1 ? (
          <label className="budgets-choice">
            <span className="label">{t("budgets.choose")}</span>
            <select value={view.budget.id} onChange={(event) => props.onChoose(event.target.value)}>
              {props.budgets.map((budget) => (
                <option key={budget.id} value={budget.id}>
                  {budget.name}
                </option>
              ))}
            </select>
          </label>
        ) : (
          <span className="budgets-name">{view.budget.name}</span>
        )}
        <div className="budgets-period">
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("budgets.previous", { unit: view.span === "year" ? "year" : unit })}
            title={t("budgets.previous", { unit: view.span === "year" ? "year" : unit })}
            {...untilTheEnd(view.first === 0, () => props.onGo(view.first - 1))}
          >
            <Icon name="chevronLeft" />
          </button>
          <span className="budgets-period-label">{label}</span>
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("budgets.next", { unit: view.span === "year" ? "year" : unit })}
            title={t("budgets.next", { unit: view.span === "year" ? "year" : unit })}
            {...untilTheEnd(view.last >= view.budget.periods - 1, () => props.onGo(view.last + 1))}
          >
            <Icon name="chevron" />
          </button>
        </div>
        {away && view.current !== null && (
          <button type="button" className="btn" onClick={() => props.onGo(undefined)}>
            {t("budgets.thisPeriod", { unit: view.span === "year" ? "year" : unit })}
          </button>
        )}
        {unit !== "year" && (
          <fieldset className="segmented">
            <legend className="sr-only">{t("budgets.view")}</legend>
            <button
              type="button"
              aria-pressed={view.span === "period"}
              // From a year, to the period today falls in where it is in that year.
              onClick={() =>
                props.onGo(
                  view.current !== null && view.current >= view.first && view.current <= view.last
                    ? view.current
                    : view.first,
                  "period",
                )
              }
            >
              {t("budgets.view.period", { unit })}
            </button>
            <button
              type="button"
              aria-pressed={view.span === "year"}
              onClick={() => props.onGo(view.first, "year")}
            >
              {t("budgets.view.year")}
            </button>
          </fieldset>
        )}
        <span className="grow" />
        <div className="strip-actions">
          <button type="button" className="btn" onClick={props.onChange}>
            <Icon name="edit" />
            {t("budgets.change")}
          </button>
          <button type="button" className="btn btn-primary" onClick={() => props.onPlan(null)}>
            <Icon name="plus" />
            {t("budgets.plan")}
          </button>
        </div>
      </div>

      <div className="tiles tiles-fit budgets-tiles">
        <Tile
          label={t("budgets.tile.income")}
          amount={view.income.actual}
          commodity={base}
          note={t("budgets.tile.of", { amount: money(view.income.budget) })}
        />
        <Tile
          label={t("budgets.tile.spending")}
          amount={view.spending.actual}
          commodity={base}
          note={t("budgets.tile.of", { amount: money(view.spending.budget) })}
        />
        <Tile
          label={t("budgets.tile.left")}
          amount={left}
          commodity={base}
          note={t(over ? "budgets.tile.left.over" : "budgets.tile.left.under")}
        />
      </div>
      {view.leftOut > 0 && <p className="muted">{t("budgets.leftOut", { count: view.leftOut })}</p>}

      <section className="schedules-section" aria-labelledby="budgets-accounts">
        <h2 id="budgets-accounts">{t("budgets.accounts")}</h2>
        {view.rows.length === 0 ? (
          <p className="muted">{t("budgets.rows.empty", { span: label })}</p>
        ) : (
          <TableScroll>
            <table className="table budgets-table">
              <caption className="sr-only">{t("budgets.caption", { span: label })}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("budgets.column.account")}</th>
                  <th scope="col" className="num">
                    {t("budgets.column.budget")}
                  </th>
                  <th scope="col" className="num">
                    {t("budgets.column.actual")}
                  </th>
                  <th scope="col" className="num">
                    {t("budgets.column.left")}
                  </th>
                  <th scope="col">{t("budgets.column.progress")}</th>
                  <th scope="col">
                    <span className="sr-only">{t("budgets.column.actions")}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {view.rows.map((row) => (
                  <Row
                    key={row.account.id}
                    t={t}
                    row={row}
                    ended={ended}
                    onPlan={() => props.onPlan(row)}
                  />
                ))}
              </tbody>
            </table>
          </TableScroll>
        )}
      </section>
    </>
  );
}

function Row(props: { t: Translate; row: BudgetRowView; ended: boolean; onPlan: () => void }) {
  const { t, row } = props;
  const commodity = row.account.commodity;
  const standing = standingOf(row, props.ended, commodity.scale);
  const name = row.account.path.split(":").pop() ?? row.account.path;
  const planned = (toMinor(row.budget ?? "0", commodity.scale) ?? 0n) > 0n;
  // What is left of income is what has still to come: once more has come in than planned,
  // nothing is left, which is good news, not a figure in red.
  const left =
    row.flow === "income" && row.left?.startsWith("-") ? canonical(0n, commodity.scale) : row.left;
  const action = t(row.planned ? "budgets.changeFor" : "budgets.planFor", {
    account: row.account.path,
  });
  return (
    <tr className="table-row-h" data-depth={row.depth} data-group={row.hasChildren || undefined}>
      <th scope="row" className="budget-account" style={{ "--depth": row.depth } as CSSProperties}>
        {name}
      </th>
      <td className="num">
        <Amount t={t} amount={row.budget} commodity={commodity} />
      </td>
      <td className="num">
        <Amount t={t} amount={row.actual} commodity={commodity} />
      </td>
      <td className="num">
        <Amount t={t} amount={left} commodity={commodity} />
      </td>
      <td>
        <div className="budget-progress">
          {planned && (
            <div className="meter budget-meter" aria-hidden="true">
              <i
                className={standing.kind === "over" ? "budget-meter-over" : undefined}
                style={{ inlineSize: `${Math.round(shareOf(row, commodity.scale) * 100)}%` }}
              />
            </div>
          )}
          <StandingText t={t} standing={standing} commodity={commodity} />
        </div>
      </td>
      <td>
        <div className="row-actions">
          <button
            type="button"
            className="btn btn-icon"
            aria-label={action}
            title={action}
            onClick={props.onPlan}
          >
            <Icon name={row.planned ? "edit" : "plus"} />
          </button>
        </div>
      </td>
    </tr>
  );
}

/** A figure, or a dash where accounts below hold other commodities. */
function Amount(props: { t: Translate; amount: string | null; commodity: CommodityView }) {
  if (props.amount === null) {
    return (
      <>
        <span aria-hidden="true">—</span>
        <span className="sr-only">{props.t("budgets.mixed")}</span>
      </>
    );
  }
  return <Figure amount={props.amount} commodity={props.commodity} />;
}

/** How an account stands, always as an icon and words. */
function StandingText(props: { t: Translate; standing: Standing; commodity: CommodityView }) {
  const { t, standing } = props;
  const money = (amount: string) =>
    formatAmount(amount, props.commodity, { locale: readerLocale() }).magnitude;
  switch (standing.kind) {
    case "none":
      return null;
    case "onTrack":
      return (
        <span className="status status-positive">
          <Icon name="check" size={18} />
          {t("budgets.status.onTrack")}
        </span>
      );
    case "over":
      return (
        <span className="status status-negative">
          <Icon name="warning" size={18} />
          {t("budgets.status.over", { amount: money(standing.by) })}
        </span>
      );
    case "reached":
      return (
        <span className="status status-positive">
          <Icon name="checkCircle" size={18} />
          {t("budgets.status.reached")}
        </span>
      );
    case "toCome":
      return (
        <span className="status">
          <Icon name="history" size={18} />
          {t("budgets.status.toCome", { amount: money(standing.amount) })}
        </span>
      );
    case "short":
      return (
        <span className="status status-warning">
          <Icon name="warning" size={18} />
          {t("budgets.status.short", { amount: money(standing.by) })}
        </span>
      );
    case "unplanned":
      return (
        <span className="status">
          <Icon name="question" size={18} />
          {t("budgets.status.unplanned")}
        </span>
      );
  }
}
