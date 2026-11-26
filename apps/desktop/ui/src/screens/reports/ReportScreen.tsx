// One report: its dates and how they are divided, its headline figures, then the account tree
// with a figure for each column. Every figure opens the transactions behind it, in the
// register, with the report's dates and filter in the register's own address.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import {
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
  useEffect,
  useId,
  useMemo,
  useState,
} from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { ExportMenu } from "../../components/ExportMenu";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { Tile } from "../../components/Tile";
import type { CommodityView, DatePreset, ReportRow, ReportView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { convertedOf, formatDate, parseDate, today } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import { useDebounced } from "../register/data";
import { CashDrawer } from "./CashDrawer";
import {
  addMonths,
  columnHead,
  datesOf,
  type FigureTarget,
  queryOf,
  type ReportSearch,
  rangeLabel,
  rowName,
  shifted,
  targetOf,
} from "./data";
import { kept } from "./explore";
import { fileName, printedStatement } from "./print";
import { reportTitle } from "./ReportsScreen";
import { isMissing, SavedActions, useSavedReport } from "./SavedActions";
import { chartOf, StatementChart } from "./StatementChart";
import { TaxAccountsDrawer, TaxLinesDrawer } from "./TaxDrawers";

const route = getRouteApi("/reports/$report");

/** The dates a report can be asked for by name, as each kind of report offers them. */
const FLOW_PRESETS: readonly DatePreset[] = [
  "this_month",
  "last_month",
  "this_quarter",
  "last_quarter",
  "this_year",
  "last_year",
  "year_to_date",
  "last_12_months",
];
const BALANCE_PRESETS: readonly DatePreset[] = ["today", "last_month", "last_quarter", "last_year"];
const BALANCE_RANGE_PRESETS: readonly DatePreset[] = ["this_year", "last_year", "last_12_months"];

export function ReportScreen() {
  const { report } = route.useParams();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  const typed = search.q ?? "";
  // The engine is asked once typing pauses, not at every letter.
  const filter = useDebounced(typed.trim(), 300);
  const query = queryOf(report, { ...search, ...(filter ? { q: filter } : { q: undefined }) }, day);
  const shown = useQuery({
    queryKey: keys.report(JSON.stringify(query)),
    queryFn: () => engine.report(query),
    // Changing the dates keeps the last answer on screen until the next arrives.
    placeholderData: (previous) => (previous?.report === report ? previous : undefined),
  });
  const view = shown.data;
  const savedReport = useSavedReport(search.saved);
  const saved = savedReport.isError && isMissing(savedReport.error) ? undefined : savedReport.data;
  const [message, setMessage] = useState("");
  const [choosingTax, setChoosingTax] = useState(false);
  const [editingLines, setEditingLines] = useState(false);

  // What happened is said once, and shown for a little while.
  useEffect(() => {
    if (message === "") {
      return;
    }
    const timer = setTimeout(() => setMessage(""), 10_000);
    return () => clearTimeout(timer);
  }, [message]);

  /** Changes what the address says, keeping the rest. */
  function change(patch: Partial<ReportSearch>, replace = false) {
    void navigate({
      replace,
      search: (previous) => {
        const next: Record<string, unknown> = { ...previous, ...patch };
        for (const [key, value] of Object.entries(next)) {
          if (value === undefined || value === "") {
            delete next[key];
          }
        }
        return next as ReportSearch;
      },
    });
  }

  return (
    <main className="main">
      <div className="page report-page">
        <ProblemBanner />
        <p className="report-back">
          <Link to="/reports">
            <Icon name="chevronLeft" size={18} />
            {t("report.back")}
          </Link>
        </p>
        <div className="page-head">
          <div>
            <h1>{saved?.name ?? reportTitle(t, report)}</h1>
            <p>
              {view
                ? saved
                  ? t("report.savedLine", {
                      report: reportTitle(t, report),
                      dates: datesOf(t, view, locale),
                    })
                  : datesOf(t, view, locale)
                : " "}
            </p>
          </div>
          {view && !(view.layout === "budget" && view.budget === null) && (
            <div className="page-actions">
              <SavedActions
                definition={{ kind: "statement", ...kept(query) }}
                saved={saved}
                onDone={setMessage}
                onSaved={(id) => change({ saved: id })}
              />
              <ExportMenu
                prepare={async () => ({
                  report: printedStatement(t, view, locale, day, saved?.name),
                  name: fileName(saved?.name ?? reportTitle(t, view.report), view.from, view.to),
                })}
                onSaved={setMessage}
              />
            </div>
          )}
        </div>
        <p className="register-note" role="status">
          {message}
        </p>

        {shown.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, shown.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("report.loading")}
          </p>
        ) : (
          <>
            <Controls
              t={t}
              locale={locale}
              view={view}
              search={search}
              typed={typed}
              chartable={chartOf(view) !== null}
              onChange={change}
            />
            {view.layout === "budget" && view.budget === null ? (
              <div className="card pattern-blocks">
                <div className="empty">
                  <h3>{t("report.budget.none.title")}</h3>
                  <p>{t("report.budget.none.body")}</p>
                </div>
              </div>
            ) : view.layout === "lines" && view.taxLines.length === 0 ? (
              <div className="card pattern-blocks">
                <div className="empty">
                  <h3>{t("report.lines.none.title")}</h3>
                  <p>{t("report.lines.none.body")}</p>
                  <button
                    type="button"
                    className="btn btn-primary"
                    onClick={() => setEditingLines(true)}
                  >
                    <Icon name="plus" />
                    {t("report.lines.start")}
                  </button>
                </div>
              </div>
            ) : (
              <>
                <Tiles t={t} locale={locale} view={view} />
                {search.view === "chart" && chartOf(view) ? (
                  <StatementChart
                    t={t}
                    view={view}
                    locale={locale}
                    kind={chartOf(view) ?? "largest"}
                  />
                ) : (
                  <ReportTable t={t} locale={locale} view={view} />
                )}
                <Notes
                  t={t}
                  view={view}
                  onChooseCash={(ids) =>
                    change({ cash: ids.length > 0 ? ids.join(",") : undefined })
                  }
                  onChooseTax={() => setChoosingTax(true)}
                  onEditLines={() => setEditingLines(true)}
                />
              </>
            )}
          </>
        )}
      </div>
      {view?.taxAccounts && (
        <TaxAccountsDrawer
          open={choosingTax}
          chosen={{
            sales: search.sales?.split(",") ?? [],
            purchases: search.purchases?.split(",") ?? [],
            tax: search.tax?.split(",") ?? [],
          }}
          onClose={() => setChoosingTax(false)}
          onChoose={(choice) =>
            change({
              sales: choice.sales.join(","),
              purchases: choice.purchases.join(","),
              tax: choice.tax.join(","),
            })
          }
        />
      )}
      {view?.layout === "lines" && (
        <TaxLinesDrawer
          open={editingLines}
          lines={search.lines ?? []}
          onClose={() => setEditingLines(false)}
          onChoose={(lines) => change({ lines: lines.length > 0 ? lines : undefined })}
        />
      )}
    </main>
  );
}

/** The one strip of controls: dates, columns, comparison, levels, filter. */
function Controls(props: {
  t: Translate;
  locale: string;
  view: ReportView;
  search: ReportSearch;
  typed: string;
  /** Whether a chart says something about these figures. */
  chartable: boolean;
  onChange: (patch: Partial<ReportSearch>, replace?: boolean) => void;
}) {
  const { t, view, search, locale } = props;
  const ids = {
    dates: useId(),
    depth: useId(),
    compare: useId(),
    budget: useId(),
    currency: useId(),
    filter: useId(),
  };
  const balance = view.measure === "balance";
  const tree = view.layout === "tree";
  const byOne = (search.by ?? "one") === "one";
  const presets = balance ? (byOne ? BALANCE_PRESETS : BALANCE_RANGE_PRESETS) : FLOW_PRESETS;
  const custom = search.from !== undefined || search.to !== undefined;
  const preset = custom ? "custom" : (search.preset ?? (balance && byOne ? "today" : "this_year"));
  const presetWord = (value: DatePreset) =>
    balance && byOne && value !== "today"
      ? t(`report.preset.end_of_${value}` as never)
      : t(`report.preset.${value}` as never);

  function step(direction: -1 | 1) {
    if (view.from === null) {
      props.onChange({ preset: undefined, from: undefined, to: addMonths(view.to, direction) });
      return;
    }
    const next = shifted(view.from, view.to, direction);
    props.onChange({ preset: undefined, from: next.from, to: next.to });
  }

  return (
    <div className="control-strip report-strip">
      {view.layout === "budget" && view.budgets.length > 1 && (
        <label className="report-control" htmlFor={ids.budget}>
          <span className="label">{t("report.budget.choose")}</span>
          <select
            id={ids.budget}
            value={view.budget?.id ?? ""}
            onChange={(event) => props.onChange({ budget: event.target.value })}
          >
            {view.budgets.map((budget) => (
              <option key={budget.id} value={budget.id}>
                {budget.name}
              </option>
            ))}
          </select>
        </label>
      )}
      <div className="report-dates">
        <button
          type="button"
          className="btn btn-icon"
          aria-label={t("report.earlier")}
          title={t("report.earlier")}
          onClick={() => step(-1)}
        >
          <Icon name="chevronLeft" />
        </button>
        <label className="report-control" htmlFor={ids.dates}>
          <span className="label">
            {t(balance && byOne ? "report.dates.on.label" : "report.dates")}
          </span>
          <select
            id={ids.dates}
            value={preset}
            onChange={(event) => {
              const value = event.target.value;
              if (value === "custom") {
                props.onChange({
                  preset: undefined,
                  ...(view.from !== null ? { from: view.from } : {}),
                  to: view.to,
                });
              } else {
                props.onChange({ preset: value as DatePreset, from: undefined, to: undefined });
              }
            }}
          >
            {presets.map((value) => (
              <option key={value} value={value}>
                {presetWord(value)}
              </option>
            ))}
            <option value="custom">
              {t(balance && byOne ? "report.preset.custom.on" : "report.preset.custom")}
            </option>
          </select>
        </label>
        {custom && !(balance && byOne) && view.from !== null && (
          <DateField
            label={t("report.from")}
            value={view.from}
            locale={locale}
            onCommit={(from) => props.onChange({ preset: undefined, from, to: view.to })}
          />
        )}
        {custom && (
          <DateField
            label={t(balance && byOne ? "report.dates.on.label" : "report.to")}
            value={view.to}
            locale={locale}
            onCommit={(to) =>
              props.onChange({
                preset: undefined,
                ...(view.from !== null && !(balance && byOne) ? { from: view.from } : {}),
                to,
              })
            }
          />
        )}
        <button
          type="button"
          className="btn btn-icon"
          aria-label={t("report.later")}
          title={t("report.later")}
          onClick={() => step(1)}
        >
          <Icon name="chevron" />
        </button>
      </div>
      {tree && (
        <fieldset className="segmented">
          <legend className="sr-only">{t("report.by")}</legend>
          {(["one", "month", "quarter", "year"] as const).map((by) => (
            <button
              key={by}
              type="button"
              aria-pressed={(search.by ?? "one") === by}
              onClick={() =>
                props.onChange({
                  by: by === "one" ? undefined : by,
                  // Comparing is for one column; balances by period run over a year.
                  ...(by === "one" ? {} : { compare: undefined }),
                  ...(balance &&
                  by !== "one" &&
                  !custom &&
                  BALANCE_PRESETS.includes(preset as DatePreset)
                    ? { preset: "this_year" as const }
                    : {}),
                })
              }
            >
              {t(`report.by.${by}` as never)}
            </button>
          ))}
        </fieldset>
      )}
      {tree && byOne && (
        <label className="report-control" htmlFor={ids.compare}>
          <span className="label">{t("report.compare")}</span>
          <select
            id={ids.compare}
            value={search.compare ?? "nothing"}
            onChange={(event) =>
              props.onChange({
                compare:
                  event.target.value === "nothing"
                    ? undefined
                    : (event.target.value as "previous" | "year"),
              })
            }
          >
            {(["nothing", "previous", "year"] as const).map((compare) => (
              <option key={compare} value={compare}>
                {t(`report.compare.${compare}` as never)}
              </option>
            ))}
          </select>
        </label>
      )}
      {view.layout !== "debit_credit" && view.layout !== "lines" && (
        <label className="report-control" htmlFor={ids.depth}>
          <span className="label">{t("report.depth")}</span>
          <select
            id={ids.depth}
            value={search.depth ?? 0}
            onChange={(event) => {
              const depth = Number(event.target.value);
              props.onChange({ depth: depth > 0 ? depth : undefined });
            }}
          >
            <option value={0}>{t("report.depth.all")}</option>
            {[1, 2, 3].map((depth) => (
              <option key={depth} value={depth}>
                {t("report.depth.some", { count: depth })}
              </option>
            ))}
          </select>
        </label>
      )}
      {view.layout !== "budget" && view.currencies.length > 1 && (
        <label className="report-control" htmlFor={ids.currency}>
          <span className="label">{t("report.currency")}</span>
          <select
            id={ids.currency}
            value={view.currency.code}
            onChange={(event) => props.onChange({ currency: event.target.value })}
          >
            {view.currencies.map((currency) => (
              <option key={currency.id} value={currency.code}>
                {currency.code}
              </option>
            ))}
          </select>
        </label>
      )}
      {view.layout !== "lines" && (
        <label className="report-zero">
          <input
            type="checkbox"
            checked={search.zero === 1}
            onChange={(event) => props.onChange({ zero: event.target.checked ? 1 : undefined })}
          />
          {t("report.zero")}
        </label>
      )}
      <input
        id={ids.filter}
        type="search"
        className="register-search report-filter"
        aria-label={t("report.filter.label")}
        placeholder={t("report.filter.placeholder")}
        value={props.typed}
        onChange={(event) => props.onChange({ q: event.target.value }, true)}
      />
      {view.notes.ignored.length > 0 && (
        <span className="status status-warning">
          <Icon name="warning" size={18} />
          {t("register.ignored", { terms: view.notes.ignored.join(", ") })}
        </span>
      )}
      {props.chartable && (
        <fieldset className="segmented">
          <legend className="sr-only">{t("report.view")}</legend>
          <button
            type="button"
            aria-pressed={search.view !== "chart"}
            onClick={() => props.onChange({ view: undefined })}
          >
            {t("chart.table")}
          </button>
          <button
            type="button"
            aria-pressed={search.view === "chart"}
            onClick={() => props.onChange({ view: "chart" })}
          >
            {t("chart.chart")}
          </button>
        </fieldset>
      )}
    </div>
  );
}

/** A day, typed the reader's way, handed on once it reads as a date. */
export function DateField(props: {
  label: string;
  value: string;
  locale: string;
  onCommit: (date: string) => void;
}) {
  const id = useId();
  const [text, setText] = useState(formatDate(props.value, props.locale));
  useEffect(() => setText(formatDate(props.value, props.locale)), [props.value, props.locale]);
  const commit = () => {
    const parsed = parseDate(text, props.locale, props.value);
    if (parsed && parsed !== props.value) {
      props.onCommit(parsed);
    } else {
      setText(formatDate(props.value, props.locale));
    }
  };
  return (
    <label className="report-control" htmlFor={id}>
      <span className="label">{props.label}</span>
      <input
        type="text"
        id={id}
        className="report-date"
        value={text}
        onChange={(event) => setText(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            commit();
          }
        }}
      />
    </label>
  );
}

/** The figures the report leads with. */
function Tiles(props: { t: Translate; locale: string; view: ReportView }) {
  const { t, view } = props;
  if (view.tiles.length === 0) {
    return null;
  }
  const note =
    view.layout === "budget" && view.from !== null
      ? t("report.tile.budget", { dates: rangeLabel(t, view.from, view.to, props.locale) })
      : undefined;
  return (
    <div className="tiles tiles-fit report-tiles">
      {view.tiles.map((tile) => (
        <Tile
          key={tile.key}
          label={t(`report.tile.${tile.key}` as never)}
          amount={tile.figure}
          commodity={view.currency}
          {...(note ? { note } : {})}
        />
      ))}
    </div>
  );
}

/** The rows to draw: every row, less those inside a folded account. */
function unfolded(rows: readonly ReportRow[], folded: ReadonlySet<string>): number[] {
  const drawn: number[] = [];
  let hiddenBelow: number | null = null;
  rows.forEach((row, index) => {
    if (hiddenBelow !== null) {
      if (row.kind === "account" && row.depth > hiddenBelow) {
        return;
      }
      hiddenBelow = null;
    }
    drawn.push(index);
    if (row.kind === "account" && row.account && folded.has(row.account.id)) {
      hiddenBelow = row.depth;
    }
  });
  return drawn;
}

function ReportTable(props: { t: Translate; locale: string; view: ReportView }) {
  const { t, view, locale } = props;
  const keysId = useId();
  const [folded, setFolded] = useState<ReadonlySet<string>>(() => new Set());
  const drawn = useMemo(() => unfolded(view.rows, folded), [view.rows, folded]);
  // The figure the keyboard is on: the one Tab reaches, as in a data grid.
  const [active, setActive] = useState<{ row: number; column: number } | null>(null);
  const dates = datesOf(t, view, locale);

  if (view.rows.every((row) => row.kind !== "account") && view.layout !== "debit_credit") {
    // Only sections and totals: nothing happened in these dates.
    if (
      view.rows.every((row) =>
        row.figures.every((figure) => figure === null || /^-?0*\.?0*$/.test(figure)),
      )
    ) {
      return <p className="muted">{t("report.empty")}</p>;
    }
  }

  const linked = (rowIndex: number, column: number) => {
    const row = view.rows[rowIndex];
    const col = view.columns[column];
    return row !== undefined && col !== undefined && row.figures[column] != null
      ? targetOf(view, row, col) !== null
      : false;
  };
  const first = drawn
    .flatMap((rowIndex) => view.columns.map((_, column) => ({ row: rowIndex, column })))
    .find((cell) => linked(cell.row, cell.column));
  const current = active && linked(active.row, active.column) ? active : (first ?? null);

  function focusCell(cell: { row: number; column: number }) {
    setActive(cell);
    requestAnimationFrame(() => {
      document
        .querySelector<HTMLElement>(
          `[data-figure-row="${cell.row}"][data-figure-column="${cell.column}"]`,
        )
        ?.focus();
    });
  }

  function onKeyDown(event: KeyboardEvent<HTMLTableElement>) {
    if (!(event.target instanceof HTMLElement) || current === null) {
      return;
    }
    const at = event.target.closest<HTMLElement>("[data-figure-row]");
    if (!at) {
      return;
    }
    const row = Number(at.dataset.figureRow);
    const column = Number(at.dataset.figureColumn);
    const position = drawn.indexOf(row);
    let next: { row: number; column: number } | undefined;
    switch (event.key) {
      case "ArrowRight":
        next = view.columns
          .map((_, index) => ({ row, column: index }))
          .find((cell) => cell.column > column && linked(cell.row, cell.column));
        break;
      case "ArrowLeft":
        next = view.columns
          .map((_, index) => ({ row, column: index }))
          .reverse()
          .find((cell) => cell.column < column && linked(cell.row, cell.column));
        break;
      case "ArrowDown":
        next = drawn
          .slice(position + 1)
          .map((index) => ({ row: index, column }))
          .find((cell) => linked(cell.row, cell.column));
        break;
      case "ArrowUp":
        next = drawn
          .slice(0, position)
          .reverse()
          .map((index) => ({ row: index, column }))
          .find((cell) => linked(cell.row, cell.column));
        break;
      default:
        return;
    }
    event.preventDefault();
    if (next) {
      focusCell(next);
    }
  }

  const budgetHeads = view.layout === "budget";
  const width = view.columns.length;
  return (
    <div className="table-scroll report-scroll">
      <table
        className="table report-table"
        aria-label={t("report.caption", { report: reportTitle(t, view.report), dates })}
        aria-describedby={keysId}
        onKeyDown={onKeyDown}
      >
        <thead>
          {budgetHeads ? (
            <>
              <tr>
                <th scope="col" rowSpan={2} className="report-head report-account-head">
                  {t("report.column.account")}
                </th>
                {view.columns
                  .filter((column) => column.kind === "planned")
                  .map((column) => (
                    <th
                      key={column.from}
                      scope="colgroup"
                      colSpan={3}
                      className="report-head report-period"
                    >
                      {rangeLabel(t, column.from, column.to, locale)}
                    </th>
                  ))}
              </tr>
              <tr>
                {view.columns.map((column, index) => (
                  // biome-ignore lint/suspicious/noArrayIndexKey: the columns never move.
                  <th key={index} scope="col" className="num report-head">
                    {columnHead(t, view, column, locale)}
                  </th>
                ))}
              </tr>
            </>
          ) : (
            <tr>
              <th scope="col" className="report-head report-account-head">
                {t("report.column.account")}
              </th>
              {view.columns.map((column, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the columns never move.
                <th key={index} scope="col" className="num report-head">
                  {columnHead(t, view, column, locale)}
                </th>
              ))}
            </tr>
          )}
        </thead>
        <tbody>
          {drawn.map((rowIndex) => {
            const row = view.rows[rowIndex];
            if (!row) {
              return null;
            }
            const name = rowName(t, view, row);
            if (row.kind === "section") {
              return (
                <tr key={rowIndex} className="report-section">
                  <th scope="rowgroup" colSpan={width + 1} className="report-section-name">
                    {name}
                  </th>
                </tr>
              );
            }
            if (row.kind === "check") {
              return (
                <tr key={rowIndex} className="report-check">
                  <th scope="row" className="report-check-name">
                    {name}
                  </th>
                  {row.figures.map((figure, column) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the columns never move.
                    <td key={column} className="num report-cell">
                      {figure !== null && (
                        <CheckStatus t={t} view={view} figure={figure} locale={locale} />
                      )}
                    </td>
                  ))}
                </tr>
              );
            }
            // An account converted into the report's currency shows it; one left out for want
            // of a rate shows its own.
            const commodity: CommodityView =
              row.account && !row.converted ? row.account.commodity : view.currency;
            const isFolded = row.account !== null && folded.has(row.account.id);
            return (
              <tr
                key={rowIndex}
                className={[
                  "report-row",
                  row.kind === "total" ? "total" : "",
                  row.kind === "line" ? "report-line" : "",
                  row.hasChildren ? "report-group" : "",
                ]
                  .filter(Boolean)
                  .join(" ")}
              >
                <th
                  scope="row"
                  className="report-name"
                  style={{ "--depth": row.depth } as CSSProperties}
                >
                  {row.hasChildren && row.account ? (
                    <button
                      type="button"
                      className="tree-toggle"
                      aria-expanded={!isFolded}
                      aria-label={t(isFolded ? "report.unfold" : "report.fold", { account: name })}
                      onClick={() =>
                        setFolded((current) => {
                          const next = new Set(current);
                          if (row.account) {
                            if (next.has(row.account.id)) {
                              next.delete(row.account.id);
                            } else {
                              next.add(row.account.id);
                            }
                          }
                          return next;
                        })
                      }
                    >
                      <Icon name="chevron" size={18} />
                    </button>
                  ) : (
                    row.depth > 0 && <span className="report-fold-space" aria-hidden="true" />
                  )}
                  <span>{name}</span>
                  {row.account &&
                    row.account.commodity.id !== view.currency.id &&
                    name !== row.account.commodity.code && (
                      <span className="muted"> · {row.account.commodity.code}</span>
                    )}
                  {row.leftOut > 0 && (
                    <span className="report-left-out">
                      <Icon name="warning" size={16} />
                      {t("report.row.leftOut", { count: row.leftOut })}
                    </span>
                  )}
                </th>
                {row.figures.map((figure, column) => {
                  const col = view.columns[column];
                  if (figure === null || col === undefined) {
                    // biome-ignore lint/suspicious/noArrayIndexKey: the columns never move.
                    return <td key={column} className="num report-cell" />;
                  }
                  const target = targetOf(view, row, col);
                  const words = formatAmount(figure, commodity, { locale }).text;
                  return (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the columns never move.
                    <td key={column} className="num report-cell">
                      {target ? (
                        <FigureLink
                          target={target}
                          label={t(
                            target.kind === "plan" ? "report.open.plan" : "report.open.figure",
                            {
                              figure: words,
                              row: row.account?.path ?? name,
                              dates: columnHead(t, view, col, locale),
                            },
                          )}
                          row={rowIndex}
                          column={column}
                          tabbable={current?.row === rowIndex && current.column === column}
                          onFocus={() => setActive({ row: rowIndex, column })}
                        >
                          <Figure amount={figure} commodity={commodity} />
                        </FigureLink>
                      ) : (
                        <Figure amount={figure} commodity={commodity} />
                      )}
                    </td>
                  );
                })}
              </tr>
            );
          })}
        </tbody>
      </table>
      <p id={keysId} className="sr-only">
        {view.layout === "tree" ? t("report.keys.tree") : t("report.keys")}
      </p>
    </div>
  );
}

/** A figure that opens the transactions behind it. */
function FigureLink(props: {
  target: FigureTarget;
  label: string;
  row: number;
  column: number;
  tabbable: boolean;
  onFocus: () => void;
  children: ReactNode;
}) {
  const common = {
    className: "report-figure",
    "aria-label": props.label,
    "data-figure-row": props.row,
    "data-figure-column": props.column,
    tabIndex: props.tabbable ? 0 : -1,
    onFocus: props.onFocus,
  };
  const { target } = props;
  if (target.kind === "register") {
    return (
      <Link
        {...common}
        to="/account/$accountId"
        params={{ accountId: target.account }}
        search={target.search}
      >
        {props.children}
      </Link>
    );
  }
  if (target.kind === "report") {
    return (
      <Link
        {...common}
        to="/reports/$report"
        params={{ report: target.report }}
        search={target.search}
      >
        {props.children}
      </Link>
    );
  }
  if (target.kind === "investments") {
    return (
      <Link {...common} to="/investments" search={target.search}>
        {props.children}
      </Link>
    );
  }
  return (
    <Link {...common} to="/budgets" search={target.search}>
      {props.children}
    </Link>
  );
}

/** Whether a figure that must be nought is, as an icon and words. */
function CheckStatus(props: { t: Translate; view: ReportView; figure: string; locale: string }) {
  const { t, view } = props;
  if (/^-?0*\.?0*$/.test(props.figure)) {
    return (
      <span className="status status-positive">
        <Icon name="check" size={18} />
        {t("report.check.balanced")}
      </span>
    );
  }
  const amount = formatAmount(props.figure, view.currency, { locale: props.locale }).magnitude;
  if (view.notes.leftOut.length > 0) {
    return (
      <span className="status status-warning">
        <Icon name="warning" size={18} />
        {t("report.check.leftOut", { amount })}
      </span>
    );
  }
  return (
    <span className="status status-negative">
      <Icon name="error" size={18} />
      {t("report.check.out", { amount })}
    </span>
  );
}

/** What the reader should know about the figures. */
function Notes(props: {
  t: Translate;
  view: ReportView;
  onChooseCash: (ids: readonly string[]) => void;
  onChooseTax: () => void;
  onEditLines: () => void;
}) {
  const { t, view } = props;
  const [choosing, setChoosing] = useState(false);
  const notes: ReactNode[] = [];
  const paths = (accounts: readonly { path: string }[]) =>
    accounts.length > 0 ? accounts.map((account) => account.path).join(", ") : t("report.tax.none");
  if (view.taxAccounts) {
    const counted = view.taxAccounts;
    notes.push(
      <li key="tax-accounts">
        <Icon name="question" size={18} />
        <span>
          {t(counted.found ? "report.tax.found" : "report.tax.chosen", {
            tax: paths(counted.tax),
            sales: paths(counted.sales),
            purchases: paths(counted.purchases),
          })}{" "}
          <button type="button" className="btn btn-sm" onClick={props.onChooseTax}>
            {t("report.tax.change")}
          </button>
        </span>
      </li>,
    );
  }
  if (view.layout === "lines" && view.taxLines.length > 0) {
    notes.push(
      <li key="lines">
        <Icon name="question" size={18} />
        <span>
          {t("report.lines.note", { count: view.taxLines.length })}{" "}
          <button type="button" className="btn btn-sm" onClick={props.onEditLines}>
            {t("report.lines.edit")}
          </button>
        </span>
      </li>,
    );
  }
  if (view.notes.converted.length > 0) {
    notes.push(
      <li key="converted">
        <Icon name="question" size={18} />
        {t(view.measure === "balance" ? "report.note.converted.balance" : "report.note.converted", {
          ...convertedOf(view.notes.converted, readerLocale()),
          currency: view.currency.code,
        })}
      </li>,
    );
  }
  for (const leftOut of view.notes.leftOut) {
    notes.push(
      <li key={`left-${leftOut.commodity.code}`}>
        <Icon name="warning" size={18} />
        {leftOut.on === null
          ? t("report.note.leftOut", { count: leftOut.accounts, code: leftOut.commodity.code })
          : t("report.note.noRate", {
              count: leftOut.accounts,
              code: leftOut.commodity.code,
              date: formatDate(leftOut.on, readerLocale()),
            })}
      </li>,
    );
  }
  if (view.notes.closingLeftOut) {
    notes.push(
      <li key="closing">
        <Icon name="question" size={18} />
        {t("report.note.closing")}
      </li>,
    );
  }
  if (view.notes.cashLinesLeftOut) {
    notes.push(
      <li key="cash">
        <Icon name="question" size={18} />
        {t("report.note.cashLines")}
      </li>,
    );
  }
  if (view.cash.length > 0) {
    notes.push(
      <li key="cash-accounts">
        <Icon name="question" size={18} />
        <span>
          {t("report.cash", { accounts: view.cash.map((account) => account.path).join(", ") })}{" "}
          <button type="button" className="btn btn-sm" onClick={() => setChoosing(true)}>
            {t("report.cash.change")}
          </button>
        </span>
      </li>,
    );
  }
  return (
    <>
      {notes.length > 0 && <ul className="report-notes">{notes}</ul>}
      <CashDrawer
        open={choosing}
        chosen={view.cash.map((account) => account.id)}
        onClose={() => setChoosing(false)}
        onChoose={props.onChooseCash}
      />
    </>
  );
}
