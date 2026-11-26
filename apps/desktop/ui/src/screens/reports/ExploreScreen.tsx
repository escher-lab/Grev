// The Explorer: the book's entries grouped by what the reader chooses, one or two things down
// and one across, and added up. Every figure opens the transactions behind it in the register,
// as a statement's do. What it shows is kept in its address, and can be saved by name.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import {
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
  useEffect,
  useId,
  useState,
} from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { drawn } from "../../components/charts/axis";
import { ChartFrame } from "../../components/charts/ChartFrame";
import { type LineSeries, LinesChart } from "../../components/charts/LinesChart";
import { MOST_RANKED, RankedBars, type RankedItem } from "../../components/charts/RankedBars";
import { ExportMenu } from "../../components/ExportMenu";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import type {
  AccountsView,
  DatePreset,
  ExploreKey,
  ExploreLine,
  ExploreMeasure,
  ExploreView,
} from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { canonical, convertedOf, formatDate, today, toMinor } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import type { RegisterSearch } from "../register/data";
import { useDebounced } from "../register/data";
import { rangeLabel, shifted } from "./data";
import {
  counts,
  DEFAULT_COLUMNS,
  DEFAULT_ROWS,
  DIMENSIONS,
  dimensionWords,
  type ExploreSearch,
  exploreQueryOf,
  figureTarget,
  kept,
  keyWords,
  MEASURES,
  spendingAccount,
} from "./explore";
import { fileName, printedExploration } from "./print";
import { DateField } from "./ReportScreen";
import { isMissing, SavedActions, useSavedReport } from "./SavedActions";

const route = getRouteApi("/reports/explore");

const PRESETS: readonly DatePreset[] = [
  "this_month",
  "last_month",
  "this_quarter",
  "last_quarter",
  "this_year",
  "last_year",
  "year_to_date",
  "last_12_months",
];

/** The most lines a chart draws; the table has the rest. */
const MOST_SERIES = 8;

export function ExploreScreen() {
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const typed = search.q ?? "";
  // The engine is asked once typing pauses, not at every letter.
  const filter = useDebounced(typed.trim(), 300);
  // Spending is explored first, which needs the chart of accounts to find.
  const ready = search.accounts !== undefined || accounts.data !== undefined;
  const query = exploreQueryOf(
    { ...search, ...(filter ? { q: filter } : { q: undefined }) },
    day,
    spendingAccount(accounts.data),
  );
  const shown = useQuery({
    queryKey: keys.explore(JSON.stringify(query)),
    queryFn: () => engine.explore(query),
    enabled: ready,
    // Changing what is shown keeps the last answer on screen until the next arrives.
    placeholderData: (previous) => previous,
  });
  const savedReport = useSavedReport(search.saved);
  const saved = savedReport.isError && isMissing(savedReport.error) ? undefined : savedReport.data;
  const view = shown.data;
  const [message, setMessage] = useState("");

  // What happened is said once, and shown for a little while.
  useEffect(() => {
    if (message === "") {
      return;
    }
    const timer = setTimeout(() => setMessage(""), 10_000);
    return () => clearTimeout(timer);
  }, [message]);

  /** Changes what the address says, keeping the rest. */
  function change(patch: Partial<ExploreSearch>, replace = false) {
    void navigate({
      replace,
      search: (previous) => {
        const next: Record<string, unknown> = { ...previous, ...patch };
        for (const [key, value] of Object.entries(next)) {
          if (value === undefined || value === "") {
            delete next[key];
          }
        }
        return next as ExploreSearch;
      },
    });
  }

  const title = saved?.name ?? t("explore.title");
  const dates = view ? rangeLabel(t, view.from, view.to, locale) : " ";
  return (
    <main className="main">
      <div className="page report-page explore-page">
        <ProblemBanner />
        <p className="report-back">
          <Link to="/reports">
            <Icon name="chevronLeft" size={18} />
            {t("report.back")}
          </Link>
        </p>
        <div className="page-head">
          <div>
            <h1>{title}</h1>
            <p>{saved ? t("explore.savedLine", { dates }) : dates}</p>
          </div>
          {view && (
            <div className="page-actions">
              <SavedActions
                definition={{ kind: "exploration", ...kept(query) }}
                saved={saved}
                onDone={setMessage}
                onSaved={(id) => change({ saved: id })}
              />
              <ExportMenu
                prepare={async () => ({
                  report: printedExploration(t, view, locale, day, title),
                  name: fileName(title, view.from, view.to),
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
            {t("explore.loading")}
          </p>
        ) : (
          <>
            <Controls
              t={t}
              locale={locale}
              view={view}
              search={search}
              typed={typed}
              accounts={accounts.data}
              chartable={chartOf(view) !== null}
              onChange={change}
            />
            <div className="tiles tiles-fit report-tiles">
              <div className="tile">
                <span className="label">{t(`explore.measure.${view.measure}` as never)}</span>
                <span className="value">
                  <Shown view={view} figure={view.totals.at(-1) ?? null} withSymbol />
                </span>
                <span className="sub">{t("explore.tile.note", { dates })}</span>
              </div>
            </div>
            {view.lines.length === 0 ? (
              <p className="muted">{t("explore.empty")}</p>
            ) : search.view === "chart" && chartOf(view) !== null ? (
              <ExploreChart t={t} view={view} locale={locale} />
            ) : (
              <PivotTable t={t} view={view} locale={locale} title={title} />
            )}
            <Notes t={t} view={view} />
          </>
        )}
      </div>
    </main>
  );
}

/** A figure: money as the reader's locale writes it, or a count. */
function Shown(props: { view: ExploreView; figure: string | null; withSymbol?: boolean }) {
  if (props.figure === null) {
    return null;
  }
  if (counts(props.view)) {
    return <>{new Intl.NumberFormat(readerLocale()).format(Number(props.figure))}</>;
  }
  return (
    <Figure
      amount={props.figure}
      commodity={props.view.currency}
      withSymbol={props.withSymbol ?? false}
    />
  );
}

/** A figure in words, for a link that opens it. */
function figureWords(view: ExploreView, figure: string, locale: string): string {
  return counts(view)
    ? new Intl.NumberFormat(locale).format(Number(figure))
    : formatAmount(figure, view.currency, { locale }).text;
}

/** The one strip of controls: what is explored, over which dates, grouped how. */
function Controls(props: {
  t: Translate;
  locale: string;
  view: ExploreView;
  search: ExploreSearch;
  typed: string;
  accounts: AccountsView | undefined;
  chartable: boolean;
  onChange: (patch: Partial<ExploreSearch>, replace?: boolean) => void;
}) {
  const { t, view, search, locale } = props;
  const ids = {
    accounts: useId(),
    dates: useId(),
    rows: useId(),
    inner: useId(),
    columns: useId(),
    measure: useId(),
    currency: useId(),
    filter: useId(),
  };
  const custom = search.from !== undefined || search.to !== undefined;
  const preset = custom ? "custom" : (search.preset ?? "this_year");
  const rows = view.rows;
  const outer = rows[0] ?? DEFAULT_ROWS;
  const inner = rows[1];
  const columns = view.columns ?? "none";
  const explored =
    view.accounts.length === 0
      ? "all"
      : view.accounts.length === 1
        ? (view.accounts[0]?.id ?? "all")
        : "several";

  function step(direction: -1 | 1) {
    const next = shifted(view.from, view.to, direction);
    props.onChange({ preset: undefined, from: next.from, to: next.to });
  }

  /** Rows, rows within them and columns never repeat what another groups by. */
  function regroup(next: { outer: string; inner: string | undefined; columns: string }) {
    const innerKept =
      next.inner !== undefined && next.inner !== next.outer ? next.inner : undefined;
    const columnsKept =
      next.columns !== next.outer && next.columns !== innerKept ? next.columns : "none";
    props.onChange({
      rows: innerKept ? `${next.outer},${innerKept}` : next.outer,
      columns: columnsKept === DEFAULT_COLUMNS ? undefined : columnsKept,
    });
  }

  return (
    <div className="control-strip report-strip explore-strip">
      <label className="report-control" htmlFor={ids.accounts}>
        <span className="label">{t("explore.accounts")}</span>
        <select
          id={ids.accounts}
          value={explored}
          onChange={(event) => props.onChange({ accounts: event.target.value })}
        >
          <option value="all">{t("explore.accounts.all")}</option>
          {explored === "several" && (
            <option value="several" disabled>
              {view.accounts.map((account) => account.path).join(", ")}
            </option>
          )}
          {props.accounts?.accounts.map((account) => (
            <option key={account.id} value={account.id}>
              {`${"  ".repeat(account.depth)}${account.name}`}
            </option>
          ))}
        </select>
      </label>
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
          <span className="label">{t("report.dates")}</span>
          <select
            id={ids.dates}
            value={preset}
            onChange={(event) => {
              const value = event.target.value;
              if (value === "custom") {
                props.onChange({ preset: undefined, from: view.from, to: view.to });
              } else {
                props.onChange({ preset: value as DatePreset, from: undefined, to: undefined });
              }
            }}
          >
            {PRESETS.map((value) => (
              <option key={value} value={value}>
                {t(`report.preset.${value}` as never)}
              </option>
            ))}
            <option value="custom">{t("report.preset.custom")}</option>
          </select>
        </label>
        {custom && (
          <>
            <DateField
              label={t("report.from")}
              value={view.from}
              locale={locale}
              onCommit={(from) => props.onChange({ preset: undefined, from, to: view.to })}
            />
            <DateField
              label={t("report.to")}
              value={view.to}
              locale={locale}
              onCommit={(to) => props.onChange({ preset: undefined, from: view.from, to })}
            />
          </>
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
      <label className="report-control" htmlFor={ids.rows}>
        <span className="label">{t("explore.rows")}</span>
        <select
          id={ids.rows}
          value={outer}
          onChange={(event) => regroup({ outer: event.target.value, inner, columns })}
        >
          {DIMENSIONS.map((dimension) => (
            <option key={dimension} value={dimension}>
              {dimensionWords(t, dimension)}
            </option>
          ))}
        </select>
      </label>
      <label className="report-control" htmlFor={ids.inner}>
        <span className="label">{t("explore.rows.inner")}</span>
        <select
          id={ids.inner}
          value={inner ?? "none"}
          onChange={(event) =>
            regroup({
              outer,
              inner: event.target.value === "none" ? undefined : event.target.value,
              columns,
            })
          }
        >
          <option value="none">{t("explore.nothing")}</option>
          {DIMENSIONS.filter((dimension) => dimension !== outer).map((dimension) => (
            <option key={dimension} value={dimension}>
              {dimensionWords(t, dimension)}
            </option>
          ))}
        </select>
      </label>
      <label className="report-control" htmlFor={ids.columns}>
        <span className="label">{t("explore.columns")}</span>
        <select
          id={ids.columns}
          value={columns}
          onChange={(event) => regroup({ outer, inner, columns: event.target.value })}
        >
          <option value="none">{t("explore.columns.none")}</option>
          {DIMENSIONS.filter((dimension) => !rows.includes(dimension)).map((dimension) => (
            <option key={dimension} value={dimension}>
              {dimensionWords(t, dimension)}
            </option>
          ))}
        </select>
      </label>
      <label className="report-control" htmlFor={ids.measure}>
        <span className="label">{t("explore.measure")}</span>
        <select
          id={ids.measure}
          value={view.measure}
          onChange={(event) => {
            const measure = event.target.value as ExploreMeasure;
            props.onChange({ measure: measure === "total" ? undefined : measure });
          }}
        >
          {MEASURES.map((measure) => (
            <option key={measure} value={measure}>
              {t(`explore.measure.${measure}` as never)}
            </option>
          ))}
        </select>
      </label>
      {view.currencies.length > 1 && (
        <label className="report-control" htmlFor={ids.currency}>
          <span className="label">{t("explore.currency")}</span>
          <select
            id={ids.currency}
            value={view.own ? `own:${view.currency.code}` : view.currency.code}
            onChange={(event) => {
              const value = event.target.value;
              const own = value.startsWith("own:");
              props.onChange({
                currency: own ? value.slice(4) : value,
                own: own ? 1 : undefined,
              });
            }}
          >
            {/* Every entry converted into a currency, or only those in one, as they are. */}
            {view.currencies
              .filter((currency) => currency.kind === "currency")
              .map((currency) => (
                <option key={currency.id} value={currency.code}>
                  {t("explore.currency.in", { code: currency.code })}
                </option>
              ))}
            {view.currencies.map((currency) => (
              <option key={`own-${currency.id}`} value={`own:${currency.code}`}>
                {t("explore.currency.own", { code: currency.code })}
              </option>
            ))}
          </select>
        </label>
      )}
      <input
        id={ids.filter}
        type="search"
        className="register-search report-filter"
        aria-label={t("report.filter.label")}
        placeholder={t("explore.filter.placeholder")}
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
            aria-pressed={props.search.view !== "chart"}
            onClick={() => props.onChange({ view: undefined })}
          >
            {t("chart.table")}
          </button>
          <button
            type="button"
            aria-pressed={props.search.view === "chart"}
            onClick={() => props.onChange({ view: "chart" })}
          >
            {t("chart.chart")}
          </button>
        </fieldset>
      )}
    </div>
  );
}

/** A row of the table: a group heading, or a line of figures. */
type Drawn = { kind: "group"; key: ExploreKey; at: number } | { kind: "line"; line: number };

/** The rows to draw: with two groupings, each outer group heads the lines inside it. */
function drawnRows(view: ExploreView): Drawn[] {
  const rows: Drawn[] = [];
  let previous: string | null = null;
  view.lines.forEach((line, index) => {
    const outer = line.keys[0];
    if (line.keys.length === 2 && outer && outer.value.type !== "rest") {
      const name = JSON.stringify(outer.value);
      if (name !== previous) {
        rows.push({ kind: "group", key: outer, at: index });
        previous = name;
      }
    } else {
      previous = null;
    }
    rows.push({ kind: "line", line: index });
  });
  return rows;
}

function PivotTable(props: { t: Translate; view: ExploreView; locale: string; title: string }) {
  const { t, view, locale } = props;
  const keysId = useId();
  const [active, setActive] = useState<{ row: number; column: number } | null>(null);
  const rows = drawnRows(view);
  const grouped = view.rows.length === 2;
  const width = view.heads.length > 0 ? view.heads.length + 1 : 1;
  // The total row is the last place the keyboard can reach.
  const totalRow = view.lines.length;

  const keysAt = (row: number, column: number): ExploreKey[] | null => {
    const head = view.heads[column];
    if (row === totalRow) {
      return head ? [head] : [];
    }
    const line = view.lines[row];
    if (!line) {
      return null;
    }
    return head ? [...line.keys, head] : [...line.keys];
  };
  const figureAt = (row: number, column: number): string | null =>
    row === totalRow ? (view.totals[column] ?? null) : (view.lines[row]?.figures[column] ?? null);
  const targetAt = (row: number, column: number) => {
    const keys = keysAt(row, column);
    return keys !== null && figureAt(row, column) !== null ? figureTarget(view, keys) : null;
  };
  const linked = (row: number, column: number) => targetAt(row, column) !== null;
  const order = [...view.lines.map((_, index) => index), totalRow];
  const first = order
    .flatMap((row) => Array.from({ length: width }, (_, column) => ({ row, column })))
    .find((cell) => linked(cell.row, cell.column));
  const current = active && linked(active.row, active.column) ? active : (first ?? null);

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
    const position = order.indexOf(row);
    const columnsOf = Array.from({ length: width }, (_, index) => index);
    let next: { row: number; column: number } | undefined;
    switch (event.key) {
      case "ArrowRight":
        next = columnsOf
          .filter((index) => index > column)
          .map((index) => ({ row, column: index }))
          .find((cell) => linked(cell.row, cell.column));
        break;
      case "ArrowLeft":
        next = columnsOf
          .filter((index) => index < column)
          .reverse()
          .map((index) => ({ row, column: index }))
          .find((cell) => linked(cell.row, cell.column));
        break;
      case "ArrowDown":
        next = order
          .slice(position + 1)
          .map((index) => ({ row: index, column }))
          .find((cell) => linked(cell.row, cell.column));
        break;
      case "ArrowUp":
        next = order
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
      const cell = next;
      setActive(cell);
      requestAnimationFrame(() => {
        document
          .querySelector<HTMLElement>(
            `[data-figure-row="${cell.row}"][data-figure-column="${cell.column}"]`,
          )
          ?.focus();
      });
    }
  }

  const cell = (row: number, column: number, name: string): ReactNode => {
    const figure = figureAt(row, column);
    if (figure === null) {
      return <td key={column} className="num report-cell" />;
    }
    const target = targetAt(row, column);
    const head = view.heads[column];
    const label = t("explore.open", {
      figure: figureWords(view, figure, locale),
      row: name,
      column: head ? keyWords(t, view, head, locale) : t("report.column.total"),
    });
    return (
      <td key={column} className="num report-cell">
        {target ? (
          <Link
            className="report-figure"
            aria-label={label}
            data-figure-row={row}
            data-figure-column={column}
            tabIndex={current?.row === row && current.column === column ? 0 : -1}
            onFocus={() => setActive({ row, column })}
            to="/account/$accountId"
            params={{ accountId: target.account }}
            search={target.search satisfies RegisterSearch}
          >
            <Shown view={view} figure={figure} />
          </Link>
        ) : (
          <Shown view={view} figure={figure} />
        )}
      </td>
    );
  };

  const lineName = (line: ExploreLine): string =>
    line.keys
      .slice(grouped && line.keys[0]?.value.type !== "rest" ? 1 : 0)
      .map((key) => keyWords(t, view, key, locale))
      .join(" · ");

  return (
    <div className="table-scroll report-scroll">
      <table
        className="table report-table explore-table"
        aria-label={t("explore.caption", {
          title: props.title,
          dates: rangeLabel(t, view.from, view.to, locale),
        })}
        aria-describedby={keysId}
        onKeyDown={onKeyDown}
      >
        <thead>
          <tr>
            <th scope="col" className="report-head report-account-head">
              {view.rows.map((row) => dimensionWords(t, row)).join(" · ")}
            </th>
            {view.heads.map((head, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: the columns never move.
              <th key={index} scope="col" className="num report-head">
                {keyWords(t, view, head, locale)}
              </th>
            ))}
            <th scope="col" className="num report-head">
              {view.heads.length > 0
                ? t("report.column.total")
                : t(`explore.measure.${view.measure}` as never)}
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => {
            if (row.kind === "group") {
              return (
                <tr key={`group-${row.at}`} className="report-section">
                  <th scope="rowgroup" colSpan={width + 1} className="report-section-name">
                    {keyWords(t, view, row.key, locale)}
                  </th>
                </tr>
              );
            }
            const line = view.lines[row.line];
            if (!line) {
              return null;
            }
            const name = lineName(line);
            const rest = line.keys[0]?.value.type === "rest";
            const depth = grouped && !rest ? 1 : 0;
            return (
              <tr key={row.line} className="report-row">
                <th
                  scope="row"
                  className="report-name"
                  style={{ "--depth": depth } as CSSProperties}
                >
                  {depth > 0 && <span className="report-fold-space" aria-hidden="true" />}
                  <span className={rest ? "muted" : undefined}>{name}</span>
                </th>
                {line.figures.map((_, column) => cell(row.line, column, name))}
              </tr>
            );
          })}
          <tr className="report-row total">
            <th scope="row" className="report-name">
              {t("report.column.total")}
            </th>
            {view.totals.map((_, column) => cell(totalRow, column, t("report.column.total")))}
          </tr>
        </tbody>
      </table>
      <p id={keysId} className="sr-only">
        {t("report.keys")}
      </p>
    </div>
  );
}

/** Which chart, if any, says something about these figures. */
function chartOf(view: ExploreView): "ranked" | "lines" | null {
  if (view.rows.length !== 1 || view.lines.length === 0) {
    return null;
  }
  if (view.heads.length === 0) {
    return "ranked";
  }
  const columns = view.columns ?? "";
  return ["year", "quarter", "month"].includes(columns) && view.heads.length >= 2 ? "lines" : null;
}

function ExploreChart(props: { t: Translate; view: ExploreView; locale: string }) {
  const { t, view, locale } = props;
  const kind = chartOf(view);
  const lines = view.lines.filter((line) => line.keys[0]?.value.type !== "rest");
  const size = (line: ExploreLine) => Math.abs(drawn(line.figures.at(-1) ?? "0"));
  const nameOf = (line: ExploreLine) =>
    line.keys.map((key) => keyWords(t, view, key, locale)).join(" · ");
  const words = (figure: string | null) =>
    figure === null ? "" : figureWords(view, figure, locale);
  const title = t(`explore.measure.${view.measure}` as never);

  if (kind === "ranked") {
    const ranked = [...view.lines]
      .filter((line) => line.figures[0] !== null)
      .sort((a, b) => size(b) - size(a));
    const items: (RankedItem & { line: ExploreLine })[] = ranked
      .slice(0, MOST_RANKED)
      .map((line, index) => ({
        key: `${index}-${nameOf(line)}`,
        name: nameOf(line),
        value: String(size(line)),
        shown: words(line.figures[0] ?? null),
        line,
      }));
    const left = ranked.slice(MOST_RANKED);
    // Money adds up across rows, as each entry is in one row; counts and averages do not.
    const adds = view.measure !== "transactions" && view.measure !== "average";
    const scale = view.currency.scale;
    const restSum = canonical(
      left.reduce((all, line) => all + (toMinor(line.figures[0] ?? "0", scale) ?? 0n), 0n),
      scale,
    );
    const rest: RankedItem | undefined =
      left.length > 0
        ? {
            key: "rest",
            name: t("explore.chart.rest", { count: left.length }),
            value: String(left.reduce((all, line) => all + size(line), 0)),
            shown: adds ? words(restSum) : "",
          }
        : undefined;
    return (
      <ChartFrame title={title} note={rangeLabel(t, view.from, view.to, locale)}>
        <RankedBars
          label={title}
          items={items}
          {...(rest ? { rest } : {})}
          renderLink={(item, inside) => {
            const line = items.find((candidate) => candidate.key === item.key)?.line;
            const target = line ? figureTarget(view, line.keys) : null;
            return target ? (
              <Link
                className="ranked-row"
                to="/account/$accountId"
                params={{ accountId: target.account }}
                search={target.search}
              >
                {inside}
              </Link>
            ) : (
              <span className="ranked-row">{inside}</span>
            );
          }}
        />
      </ChartFrame>
    );
  }

  // Lines over the periods that have begun, a period yet to come having nothing in it yet: the
  // largest lines, each in its colour in the table's order.
  const columns = view.heads
    .map((head, column) => ({ head, column }))
    .filter(({ head }) => head.value.type !== "period" || head.value.from <= view.today);
  const chosen = new Set([...lines].sort((a, b) => size(b) - size(a)).slice(0, MOST_SERIES));
  const drawnLines = lines.filter((line) => chosen.has(line));
  const series: LineSeries[] = drawnLines.map((line, index) => ({
    name: nameOf(line),
    color: `var(--chart-${index + 1})`,
    figures: columns.map(({ column }) => {
      const figure = line.figures[column] ?? null;
      return { value: figure ?? "0", shown: words(figure ?? "0") };
    }),
  }));
  const steps = columns.map(({ head, column }) => ({
    key: String(column),
    label: keyWords(t, view, head, locale),
    words: keyWords(t, view, head, locale),
  }));
  const note =
    lines.length > drawnLines.length
      ? t("explore.chart.largest", { shown: drawnLines.length, count: lines.length })
      : rangeLabel(t, view.from, view.to, locale);
  return (
    <ChartFrame
      title={title}
      note={note}
      legend={series.map((entry) => ({ name: entry.name, color: entry.color, mark: "line" }))}
    >
      <LinesChart
        steps={steps}
        series={series}
        locale={locale}
        describe={(step, index) =>
          t("explore.chart.step", {
            period: step.words,
            figures: series
              .map((entry) => `${entry.name} ${entry.figures[index]?.shown ?? ""}`)
              .join(", "),
          })
        }
        renderHit={(step, index, attributes) => {
          const head = columns[index]?.head;
          const target = head ? figureTarget(view, [head]) : null;
          return target ? (
            <Link
              key={step.key}
              {...attributes}
              to="/account/$accountId"
              params={{ accountId: target.account }}
              search={target.search}
            />
          ) : (
            <span key={step.key} {...attributes} role="img" />
          );
        }}
      />
    </ChartFrame>
  );
}

/** What the reader should know about the figures. */
function Notes(props: { t: Translate; view: ExploreView }) {
  const { t, view } = props;
  const notes: ReactNode[] = [];
  if (view.notes.converted.length > 0) {
    notes.push(
      <li key="converted">
        <Icon name="question" size={18} />
        {t("explore.note.converted", {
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
          ? t("explore.note.leftOut", {
              count: leftOut.entries,
              code: leftOut.commodity.code,
              currency: view.currency.code,
            })
          : t("explore.note.noRate", {
              count: leftOut.entries,
              code: leftOut.commodity.code,
              date: formatDate(leftOut.on, readerLocale()),
            })}
      </li>,
    );
  }
  if (view.notes.closingLeftOut > 0) {
    notes.push(
      <li key="closing">
        <Icon name="question" size={18} />
        {t("explore.note.closing")}
      </li>,
    );
  }
  if (view.notes.rowsTogether > 0) {
    notes.push(
      <li key="rows">
        <Icon name="question" size={18} />
        {t("explore.note.rowsTogether", { count: view.notes.rowsTogether })}
      </li>,
    );
  }
  if (view.notes.columnsTogether > 0) {
    notes.push(
      <li key="columns">
        <Icon name="question" size={18} />
        {t("explore.note.columnsTogether", { count: view.notes.columnsTogether })}
      </li>,
    );
  }
  return notes.length > 0 ? <ul className="report-notes">{notes}</ul> : null;
}
