// The investment reports: the portfolio, the lots, the gains of a tax year, a price history, a
// holding's cost basis history and its performance. Each leads with its figures, takes its
// choices from one strip, and keeps them in its address, so it can be saved by name and made
// into a PDF, a workbook or a CSV file as the screen shows it.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { Fragment, type ReactNode, useEffect, useId, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { ChartFrame } from "../../components/charts/ChartFrame";
import { LineChart, type LinePoint } from "../../components/charts/LineChart";
import { ExportMenu } from "../../components/ExportMenu";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import { Tile } from "../../components/Tile";
import type {
  CommodityView,
  CostBasisReport,
  DatePreset,
  GainsPart,
  GainsReport,
  InvestmentReportView,
  LotSale,
  LotsReport,
  PerformanceLine,
  PerformanceReport,
  PortfolioFigures,
  PortfolioReport,
  PriceDay,
  PriceHistoryReport,
  PriceStatus,
} from "../../engine";
import { readerLocale, withUnit } from "../../format/amount";
import { formatDate, today } from "../../format/entry";
import { describeError, type MessageId, type Translate, useT } from "../../i18n";
import { Percent } from "../investments/HoldingsScreen";
import { priceText, sourceWords } from "../investments/InvestmentsHead";
import { tradeWord } from "../investments/TradeDrawer";
import { rangeLabel } from "./data";
import {
  type InvestmentSearch,
  investmentQueryOf,
  investmentTitle,
  isAsOf,
  isInvestmentReport,
  keptInvestment,
} from "./investment";
import { fileName } from "./print";
import { gainsWords, printedInvestment, yearLabel } from "./printInvestment";
import { DateField } from "./ReportScreen";
import { SavedActions, useSavedReport } from "./SavedActions";

const route = getRouteApi("/reports/investments/$report");

const ONE = "var(--chart-one)";

/** The dates the reports of one day can be asked for by name, and those of a span of dates. */
const AS_OF_PRESETS: readonly DatePreset[] = ["today", "last_month", "last_quarter", "last_year"];
const SPAN_PRESETS: readonly DatePreset[] = [
  "this_month",
  "last_month",
  "this_quarter",
  "last_quarter",
  "this_year",
  "last_year",
  "last_12_months",
];

/** A report's dates in words: "On 30 Nov 2026", a span, or a tax year. */
export function investmentDates(t: Translate, view: InvestmentReportView, locale: string): string {
  if (view.report === "realized-gains" && view.year !== null && view.from !== null) {
    const dates = rangeLabel(t, view.from, view.to, locale);
    // A calendar year needs no dates beside its name.
    return dates === String(view.year)
      ? t("investmentReport.gains.yearOnly", { year: view.year })
      : t("investmentReport.gains.year", { year: view.year, dates });
  }
  if (view.from === null) {
    return t("report.dates.on", { date: formatDate(view.to, locale) });
  }
  return rangeLabel(t, view.from, view.to, locale);
}

export function InvestmentReportScreen() {
  const { report: asked } = route.useParams();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  const report = isInvestmentReport(asked) ? asked : "portfolio";
  const query = investmentQueryOf(report, search, day);
  const shown = useQuery({
    queryKey: keys.investmentReport(JSON.stringify(query)),
    queryFn: () => engine.investmentReport(query),
    // Changing a choice keeps the last answer on screen until the next arrives.
    placeholderData: (previous) => (previous?.report === report ? previous : undefined),
  });
  const view = shown.data;
  const { saved, onDeleting } = useSavedReport(search.saved);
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
  function change(patch: Partial<InvestmentSearch>) {
    void navigate({
      search: (previous) => {
        const next: Record<string, unknown> = { ...previous, ...patch };
        for (const [key, value] of Object.entries(next)) {
          if (value === undefined || value === "") {
            delete next[key];
          }
        }
        return next as InvestmentSearch;
      },
    });
  }

  const title = saved?.name ?? investmentTitle(t, report);
  const about = view ? investmentDates(t, view, locale) : " ";
  return (
    <main className="main">
      <div className="page report-page investment-report">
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
            <p>
              {saved && view
                ? t("report.savedLine", { report: investmentTitle(t, report), dates: about })
                : about}
            </p>
          </div>
          {view && view.body.type !== "empty" && (
            <div className="page-actions">
              <SavedActions
                definition={{ kind: "investment", ...keptInvestment(query) }}
                saved={saved}
                onDone={setMessage}
                onSaved={(id) => change({ saved: id })}
                onDeleting={onDeleting}
              />
              <ExportMenu
                prepare={async () => ({
                  report: printedInvestment(t, view, locale, day, saved?.name),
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
            {t("report.loading")}
          </p>
        ) : view.body.type === "empty" ? (
          <div className="card pattern-blocks">
            <div className="empty">
              <h2>{t("investmentReport.empty.title")}</h2>
              <p>{t("investmentReport.empty.body")}</p>
              <Link to="/investments/securities" className="btn btn-primary">
                <Icon name="plus" />
                {t("securities.add")}
              </Link>
            </div>
          </div>
        ) : (
          <>
            <Controls t={t} locale={locale} view={view} search={search} onChange={change} />
            <Body t={t} locale={locale} view={view} />
            <Notes t={t} view={view} />
          </>
        )}
      </div>
    </main>
  );
}

function Body(props: { t: Translate; locale: string; view: InvestmentReportView }) {
  const { view } = props;
  switch (view.body.type) {
    case "portfolio":
      return <PortfolioBody {...props} report={view.body} />;
    case "lots":
      return <LotsBody {...props} report={view.body} />;
    case "realizedGains":
      return <GainsBody {...props} report={view.body} />;
    case "priceHistory":
      return <PriceHistoryBody {...props} report={view.body} />;
    case "costBasis":
      return <CostBasisBody {...props} report={view.body} />;
    case "performance":
      return <PerformanceBody {...props} report={view.body} />;
    default:
      return null;
  }
}

// ---------------------------------------------------------------------------------------
// The one strip of choices
// ---------------------------------------------------------------------------------------

function Controls(props: {
  t: Translate;
  locale: string;
  view: InvestmentReportView;
  search: InvestmentSearch;
  onChange: (patch: Partial<InvestmentSearch>) => void;
}) {
  const { t, view, search, locale } = props;
  const ids = {
    dates: useId(),
    account: useId(),
    security: useId(),
    year: useId(),
    currency: useId(),
  };
  const report = view.report;
  const asOf = isAsOf(report);
  const custom = search.from !== undefined || search.to !== undefined;
  const everything = report === "cost-basis" && !custom && search.preset === undefined;
  const preset = custom
    ? "custom"
    : everything
      ? "all"
      : (search.preset ?? (asOf ? "today" : "this_year"));
  const presets = asOf ? AS_OF_PRESETS : SPAN_PRESETS;
  const presetWord = (value: DatePreset) =>
    asOf && value !== "today"
      ? t(`report.preset.end_of_${value}` as MessageId)
      : t(`report.preset.${value}` as MessageId);
  const priceHistory = report === "price-history";
  const securities = priceHistory
    ? view.securities
    : view.securities.filter((security) => security.kind !== "currency");
  const thisYear = Number(view.today.slice(0, 4));
  const years = Array.from({ length: 10 }, (_, index) => thisYear - index);
  if (view.year !== null && !years.includes(view.year)) {
    years.push(view.year);
  }
  const currencies = view.body.type === "priceHistory" ? view.body.currencies : [];

  return (
    <div className="control-strip report-strip">
      {report === "realized-gains" ? (
        <label className="report-control" htmlFor={ids.year}>
          <span className="label">{t("investmentReport.year")}</span>
          <select
            id={ids.year}
            value={view.year ?? thisYear}
            onChange={(event) => props.onChange({ year: Number(event.target.value) })}
          >
            {years.map((year) => (
              <option key={year} value={year}>
                {year}
              </option>
            ))}
          </select>
        </label>
      ) : (
        <div className="report-dates">
          <label className="report-control" htmlFor={ids.dates}>
            <span className="label">{t(asOf ? "report.dates.on.label" : "report.dates")}</span>
            <select
              id={ids.dates}
              value={preset}
              onChange={(event) => {
                const value = event.target.value;
                if (value === "custom") {
                  props.onChange({
                    preset: undefined,
                    ...(view.from !== null && !asOf ? { from: view.from } : {}),
                    to: view.to,
                  });
                } else if (value === "all") {
                  props.onChange({ preset: undefined, from: undefined, to: undefined });
                } else {
                  props.onChange({ preset: value as DatePreset, from: undefined, to: undefined });
                }
              }}
            >
              {report === "cost-basis" && (
                <option value="all">{t("investmentReport.dates.all")}</option>
              )}
              {presets.map((value) => (
                <option key={value} value={value}>
                  {presetWord(value)}
                </option>
              ))}
              <option value="custom">
                {t(asOf ? "report.preset.custom.on" : "report.preset.custom")}
              </option>
            </select>
          </label>
          {custom && !asOf && view.from !== null && (
            <DateField
              label={t("report.from")}
              value={view.from}
              locale={locale}
              onCommit={(from) => props.onChange({ preset: undefined, from, to: view.to })}
            />
          )}
          {custom && (
            <DateField
              label={t(asOf ? "report.dates.on.label" : "report.to")}
              value={view.to}
              locale={locale}
              onCommit={(to) =>
                props.onChange({
                  preset: undefined,
                  ...(view.from !== null && !asOf ? { from: view.from } : {}),
                  to,
                })
              }
            />
          )}
        </div>
      )}
      {!priceHistory && (
        <label className="report-control" htmlFor={ids.account}>
          <span className="label">{t("investmentReport.account")}</span>
          <select
            id={ids.account}
            value={view.account?.id ?? ""}
            onChange={(event) =>
              props.onChange({
                account: event.target.value || undefined,
                // A performance is of one account or of one security.
                ...(report === "performance" ? { security: undefined } : {}),
              })
            }
          >
            {report !== "cost-basis" && (
              <option value="">{t("investmentReport.account.every")}</option>
            )}
            {view.accounts.map((account) => (
              <option key={account.id} value={account.id}>
                {account.path}
              </option>
            ))}
          </select>
        </label>
      )}
      <label className="report-control" htmlFor={ids.security}>
        <span className="label">
          {t(priceHistory ? "investmentReport.commodity" : "investmentReport.security")}
        </span>
        <select
          id={ids.security}
          value={view.security?.id ?? ""}
          onChange={(event) =>
            props.onChange({
              security: event.target.value || undefined,
              currency: undefined,
              ...(report === "performance" || report === "cost-basis"
                ? { account: undefined }
                : {}),
            })
          }
        >
          {!priceHistory && <option value="">{t("investmentReport.security.every")}</option>}
          {securities.map((security) => (
            <option key={security.id} value={security.id}>
              {security.kind === "currency" ? security.code : `${security.code} · ${security.name}`}
            </option>
          ))}
        </select>
      </label>
      {currencies.length > 1 && (
        <label className="report-control" htmlFor={ids.currency}>
          <span className="label">{t("investmentReport.currency")}</span>
          <select
            id={ids.currency}
            value={view.currency.code}
            onChange={(event) => props.onChange({ currency: event.target.value })}
          >
            {currencies.map((currency) => (
              <option key={currency.id} value={currency.code}>
                {currency.code}
              </option>
            ))}
          </select>
        </label>
      )}
      {(report === "portfolio" || report === "lots") && (
        <label className="check">
          <input
            type="checkbox"
            checked={view.sold}
            onChange={(event) => props.onChange({ sold: event.target.checked ? 1 : undefined })}
          />
          {t(report === "lots" ? "investmentReport.sold.lots" : "investmentReport.sold")}
        </label>
      )}
      {report === "realized-gains" && (
        <label className="check">
          <input
            type="checkbox"
            checked={view.untaxed}
            onChange={(event) => props.onChange({ untaxed: event.target.checked ? 1 : undefined })}
          />
          {t("investmentReport.untaxed")}
        </label>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------------------
// Cells
// ---------------------------------------------------------------------------------------

function Money(props: { amount: string | null | undefined; commodity: CommodityView }) {
  return props.amount === null || props.amount === undefined ? null : (
    <Figure amount={props.amount} commodity={props.commodity} />
  );
}

function PercentCell(props: { figure: string | null | undefined }) {
  return props.figure === null || props.figure === undefined ? null : (
    <Percent figure={props.figure} />
  );
}

function TermWord(props: { t: Translate; term: "short" | "long" | null }) {
  return props.term === null ? null : props.t(`investmentReport.term.${props.term}`);
}

function PriceStatusWord(props: { t: Translate; status: PriceStatus | null }) {
  if (props.status === "missing") {
    return (
      <span className="status status-negative">
        <Icon name="error" size={18} />
        {props.t("holdings.price.missing")}
      </span>
    );
  }
  if (props.status === "old") {
    return (
      <span className="status status-warning">
        <Icon name="warning" size={18} />
        {props.t("holdings.price.old")}
      </span>
    );
  }
  return null;
}

/** A link to the day a transaction happened, in its account's register. */
function DayLink(props: { accountId: string; date: string; locale: string }) {
  return (
    <Link
      to="/account/$accountId"
      params={{ accountId: props.accountId }}
      search={{ q: `from:${props.date} to:${props.date}` }}
    >
      {formatDate(props.date, props.locale)}
    </Link>
  );
}

// ---------------------------------------------------------------------------------------
// The portfolio
// ---------------------------------------------------------------------------------------

function PortfolioBody(props: {
  t: Translate;
  locale: string;
  view: InvestmentReportView;
  report: PortfolioReport;
}) {
  const { t, locale, view, report } = props;
  const currency = view.currency;
  const heads: MessageId[] = [
    "investmentReport.column.shares",
    "investmentReport.column.price",
    "investmentReport.column.value",
    "investmentReport.column.cost",
    "investmentReport.column.unrealized",
    "investmentReport.column.realized",
    "investmentReport.column.income",
    "investmentReport.column.fees",
    "investmentReport.column.moneyIn",
    "investmentReport.column.moneyOut",
    "investmentReport.column.made",
    "investmentReport.column.timeWeighted",
    "investmentReport.column.moneyWeighted",
  ];
  const figures = (shown: PortfolioFigures, commodity: CommodityView) => (
    <>
      {[
        shown.value,
        shown.cost,
        shown.unrealized,
        shown.realized,
        shown.income,
        shown.fees,
        shown.moneyIn,
        shown.moneyOut,
        shown.totalReturn,
      ].map((amount, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the columns are fixed.
        <td key={index} className="num">
          <Money amount={amount} commodity={commodity} />
        </td>
      ))}
      <td className="num">
        <PercentCell figure={shown.timeWeighted} />
      </td>
      <td className="num">
        <PercentCell figure={shown.moneyWeighted} />
      </td>
    </>
  );
  const total = report.total;
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t("investmentReport.tile.value")}
          amount={total.value ?? "0"}
          commodity={currency}
          note={t("report.dates.on", { date: formatDate(view.to, locale) })}
        />
        <Tile
          label={t("investmentReport.tile.made")}
          amount={total.totalReturn ?? "0"}
          commodity={currency}
          note={investmentDates(t, view, locale)}
        />
        <Tile
          label={t("investmentReport.column.realized")}
          amount={total.realized ?? "0"}
          commodity={currency}
        />
        <Tile
          label={t("investmentReport.column.income")}
          amount={total.income ?? "0"}
          commodity={currency}
        />
      </div>
      <TableScroll>
        <table className="table report-table investment-table">
          <caption className="sr-only">{t("investmentReport.portfolio.caption")}</caption>
          <thead>
            <tr>
              <th scope="col" className="report-head report-account-head">
                {t("investmentReport.column.holding")}
              </th>
              {heads.map((head) => (
                <th key={head} scope="col" className="num">
                  {t(head)}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {report.groups.map((group) => {
              const name = group.account?.path ?? t("investmentReport.top");
              return (
                <Fragment key={group.account?.id ?? "top"}>
                  <tr className="report-row section">
                    <th scope="rowgroup" colSpan={heads.length + 1}>
                      {name}
                    </th>
                  </tr>
                  {group.rows.map((row) => {
                    const own = row.currency ?? currency;
                    return (
                      <tr key={row.account.id} className="report-row">
                        <th scope="row" className="report-name report-depth-1">
                          <Link
                            to="/investments/security/$security"
                            params={{ security: row.security.id }}
                          >
                            {row.security.code}
                          </Link>{" "}
                          <span className="muted">{row.security.name}</span>{" "}
                          <PriceStatusWord t={t} status={row.priceStatus} />
                        </th>
                        <td className="num">
                          <Figure amount={row.shares} commodity={row.security} />
                        </td>
                        <td className="num">
                          {row.price &&
                            withUnit(
                              priceText(row.price.price, locale),
                              row.price.currency.id !== currency.id ? row.price.currency.code : "",
                            )}
                        </td>
                        {figures(row.figures, own)}
                      </tr>
                    );
                  })}
                  {group.cash !== null && (
                    <tr className="report-row">
                      <th scope="row" className="report-name report-depth-1">
                        {t("investmentReport.cash")}
                      </th>
                      <td />
                      <td />
                      <td className="num">
                        <Money amount={group.cash} commodity={currency} />
                      </td>
                      <td colSpan={heads.length - 3} />
                    </tr>
                  )}
                  <tr className="report-row total">
                    <th scope="row" className="report-name">
                      {t("investmentReport.totalOf", { name })}
                    </th>
                    <td />
                    <td />
                    {figures(group.total, currency)}
                  </tr>
                </Fragment>
              );
            })}
            <tr className="report-row total investment-total">
              <th scope="row" className="report-name">
                {t("report.column.total")}
              </th>
              <td />
              <td />
              {figures(total, currency)}
            </tr>
          </tbody>
        </table>
      </TableScroll>
    </>
  );
}

// ---------------------------------------------------------------------------------------
// The lots
// ---------------------------------------------------------------------------------------

function LotsBody(props: {
  t: Translate;
  locale: string;
  view: InvestmentReportView;
  report: LotsReport;
}) {
  const { t, locale, view, report } = props;
  if (report.holdings.length === 0) {
    return <p className="muted">{t("investmentReport.lots.none")}</p>;
  }
  const heads: [MessageId, boolean][] = [
    ["investmentReport.column.lotOrSale", false],
    ["investmentReport.column.date", false],
    ["investmentReport.column.shares", true],
    ["investmentReport.column.cost", true],
    ["investmentReport.column.costPerShare", true],
    ["investmentReport.column.proceeds", true],
    ["investmentReport.column.gain", true],
    ["investmentReport.column.term", false],
    ["investmentReport.column.left", true],
    ["investmentReport.column.leftCost", true],
    ["investmentReport.column.value", true],
    ["investmentReport.column.unrealized", true],
  ];
  const sale = (found: LotSale, accountId: string, words: string, key: string) => (
    <Fragment key={key}>
      <tr className="report-row">
        <th scope="row" className="report-name report-depth-1">
          {words}
        </th>
        <td>
          <DayLink accountId={accountId} date={found.date} locale={locale} />
        </td>
        <td className="num">{priceText(found.shares, locale)}</td>
        <td className="num">
          <Money amount={found.cost} commodity={found.costCurrency} />
        </td>
        <td />
        <td className="num">
          <Money amount={found.proceeds} commodity={found.currency} />
        </td>
        <td className="num">
          <Money amount={found.gain} commodity={found.currency} />
        </td>
        <td>
          <TermWord t={t} term={found.term} />
        </td>
        <td colSpan={4}>
          {found.wash && (
            <span className="status status-warning">
              <Icon name="warning" size={18} />
              {t("investmentReport.wash", {
                amount: priceText(found.wash.disallowed, locale),
              })}
            </span>
          )}
          {found.warnings.map((code) => (
            <span key={code} className="status status-warning">
              <Icon name="warning" size={18} />
              {t(`investmentReport.warning.${code.replace("lots.", "")}` as MessageId)}
            </span>
          ))}
        </td>
      </tr>
    </Fragment>
  );
  return (
    <>
      {report.holdings.map((holding) => (
        <section key={holding.account.id} className="investment-section">
          <h2>
            <Link to="/account/$accountId" params={{ accountId: holding.account.id }}>
              {holding.account.path}
            </Link>
          </h2>
          <p className="muted">
            {[
              `${holding.security.code} · ${holding.security.name}`,
              t(`settings.method.${holding.method}` as MessageId),
              holding.price
                ? t("investmentReport.priceOn", {
                    price: withUnit(
                      priceText(holding.price.price, locale),
                      holding.price.currency.code,
                    ),
                    date: formatDate(holding.price.date, locale),
                  })
                : t("holdings.price.missing"),
            ].join(" · ")}
          </p>
          <TableScroll>
            <table className="table report-table investment-table">
              <caption className="sr-only">
                {t("investmentReport.lots.caption", { account: holding.account.path })}
              </caption>
              <thead>
                <tr>
                  {heads.map(([head, figure], index) => (
                    <th key={head} scope="col" className={headClass(figure, index)}>
                      {t(head)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {holding.lots.map((lot) => (
                  <Fragment key={lot.lot}>
                    <tr className="report-row group">
                      <th scope="row" className="report-name">
                        {lot.cameIn
                          ? t("investmentReport.lot.cameIn", {
                              date: formatDate(lot.cameIn, locale),
                            })
                          : t("investmentReport.lot.bought")}
                      </th>
                      <td>{formatDate(lot.acquired, locale)}</td>
                      <td className="num">{priceText(lot.shares, locale)}</td>
                      <td className="num">
                        <Money amount={lot.cost} commodity={lot.currency} />
                      </td>
                      <td className="num">
                        {lot.costPerShare && priceText(lot.costPerShare, locale)}
                      </td>
                      <td className="num">
                        <Money amount={lot.proceeds} commodity={lot.currency} />
                      </td>
                      <td className="num">
                        <Money amount={lot.gain} commodity={lot.currency} />
                      </td>
                      <td>
                        <TermWord t={t} term={lot.term} />
                      </td>
                      <td className="num">{priceText(lot.left, locale)}</td>
                      <td className="num">
                        <Money amount={lot.leftCost} commodity={lot.currency} />
                      </td>
                      <td className="num">
                        <Money amount={lot.value} commodity={lot.currency} />
                      </td>
                      <td className="num">
                        <Money amount={lot.unrealized} commodity={lot.currency} />
                      </td>
                    </tr>
                    {lot.sales.map((found, index) =>
                      sale(
                        found,
                        holding.account.id,
                        t("investmentReport.lot.sold"),
                        `${lot.lot}-${index}`,
                      ),
                    )}
                  </Fragment>
                ))}
                {holding.unlotted.map((found, index) =>
                  sale(
                    found,
                    holding.account.id,
                    t("investmentReport.lot.noLot"),
                    `none-${found.transaction}-${index}`,
                  ),
                )}
              </tbody>
            </table>
          </TableScroll>
        </section>
      ))}
      {view.us && <p className="field-hint">{t("investmentReport.lots.terms")}</p>}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// The gains of a tax year
// ---------------------------------------------------------------------------------------

function GainsBody(props: {
  t: Translate;
  locale: string;
  view: InvestmentReportView;
  report: GainsReport;
}) {
  const { t, locale, view, report } = props;
  const currency = view.currency;
  const sum = (a: string, b: string) => {
    // Both are decimal text in the same currency's places.
    const places = currency.scale;
    const scaled = (text: string) => Math.round(Number(text) * 10 ** places);
    return ((scaled(a) + scaled(b)) / 10 ** places).toFixed(places);
  };
  const part = (title: MessageId, totalWords: MessageId, shown: GainsPart, id: string) => (
    <section className="investment-section" aria-labelledby={id}>
      <h2 id={id}>{t(title)}</h2>
      {shown.rows.length === 0 ? (
        <p className="muted">{t("investmentReport.gains.none")}</p>
      ) : (
        <TableScroll>
          <table className="table report-table investment-table">
            <caption className="sr-only">{t(title)}</caption>
            <thead>
              <tr>
                <th scope="col" className="report-head report-account-head">
                  {t("investmentReport.column.description")}
                </th>
                <th scope="col">{t("investmentReport.column.acquired")}</th>
                <th scope="col">{t("investmentReport.column.sold")}</th>
                <th scope="col" className="num">
                  {t("investmentReport.column.proceeds")}
                </th>
                <th scope="col" className="num">
                  {t("investmentReport.column.cost")}
                </th>
                <th scope="col">{t("investmentReport.column.code")}</th>
                <th scope="col" className="num">
                  {t("investmentReport.column.gainOrLoss")}
                </th>
                <th scope="col" className="num">
                  {t("investmentReport.column.disallowed")}
                </th>
              </tr>
            </thead>
            <tbody>
              {shown.rows.map((row) => (
                <tr
                  key={`${row.transaction}-${row.account.id}-${row.acquired}-${row.shares}`}
                  className="report-row"
                >
                  <th scope="row" className="report-name">
                    {gainsWords(t, row, locale)}
                  </th>
                  <td>{formatDate(row.acquired, locale)}</td>
                  <td>
                    <DayLink accountId={row.account.id} date={row.sold} locale={locale} />
                  </td>
                  <td className="num">
                    <Money amount={row.proceeds} commodity={currency} />
                  </td>
                  <td className="num">
                    <Money amount={row.cost} commodity={currency} />
                  </td>
                  <td>
                    {row.code && (
                      <span className="status status-warning">
                        <Icon name="warning" size={18} />
                        {row.code}
                      </span>
                    )}
                  </td>
                  <td className="num">
                    <Money amount={row.gain} commodity={currency} />
                  </td>
                  <td className="num">
                    <Money amount={row.disallowed} commodity={currency} />
                  </td>
                </tr>
              ))}
              <tr className="report-row total">
                <th scope="row" className="report-name">
                  {t(totalWords)}
                </th>
                <td />
                <td />
                <td className="num">
                  <Money amount={shown.proceeds} commodity={currency} />
                </td>
                <td className="num">
                  <Money amount={shown.cost} commodity={currency} />
                </td>
                <td />
                <td className="num">
                  <Money amount={shown.gain} commodity={currency} />
                </td>
                <td className="num">
                  <Money amount={shown.disallowed} commodity={currency} />
                </td>
              </tr>
            </tbody>
          </table>
        </TableScroll>
      )}
    </section>
  );
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t("investmentReport.tile.short")}
          amount={report.short.gain}
          commodity={currency}
        />
        <Tile
          label={t("investmentReport.tile.long")}
          amount={report.long.gain}
          commodity={currency}
        />
        <Tile
          label={t("investmentReport.tile.together")}
          amount={sum(report.short.gain, report.long.gain)}
          commodity={currency}
        />
      </div>
      {part(
        "investmentReport.gains.short",
        "investmentReport.gains.short.total",
        report.short,
        "gains-short",
      )}
      {part(
        "investmentReport.gains.long",
        "investmentReport.gains.long.total",
        report.long,
        "gains-long",
      )}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// A price history
// ---------------------------------------------------------------------------------------

/** The prices to draw: every one up to a year's worth, else the last of each week or month. */
function drawn(prices: readonly PriceDay[]): PriceDay[] {
  if (prices.length <= 400) {
    return [...prices];
  }
  const weekly = prices.length <= 2_000;
  const lasts = new Map<string, PriceDay>();
  for (const day of prices) {
    const [y = 2000, m = 1, d = 1] = day.date.split("-").map(Number);
    const bucket = weekly
      ? String(Math.floor(Date.UTC(y, m - 1, d) / (7 * 86_400_000)))
      : day.date.slice(0, 7);
    lasts.set(bucket, day);
  }
  return [...lasts.values()];
}

function PriceHistoryBody(props: {
  t: Translate;
  locale: string;
  view: InvestmentReportView;
  report: PriceHistoryReport;
}) {
  const { t, locale, report } = props;
  const code = report.currency.code;
  const shown = (price: string) => withUnit(priceText(price, locale), code);
  const points = drawn(report.prices);
  // Months are named over a year and a half or less; years over longer.
  const months = (date: string) => Number(date.slice(0, 4)) * 12 + Number(date.slice(5, 7));
  const yearly =
    points.length > 0 && months(points.at(-1)?.date ?? "") - months(points[0]?.date ?? "") > 18;
  const named = new Intl.DateTimeFormat(locale, {
    ...(yearly ? { year: "numeric" } : { month: "short" }),
    timeZone: "UTC",
  });
  const begins = (date: string) => (yearly ? date.slice(0, 4) : date.slice(0, 7));
  const at = (date: string) => {
    const [year = 2000, month = 1, day = 1] = date.split("-").map(Number);
    return Date.UTC(year, month - 1, day);
  };
  const lines: LinePoint[] = points.map((point, index) => ({
    key: point.date,
    label:
      index === 0 || begins(points[index - 1]?.date ?? "") !== begins(point.date)
        ? named.format(at(point.date))
        : "",
    words: formatDate(point.date, locale),
    value: point.price,
    shown: shown(point.price),
  }));
  const tile = (label: MessageId, day: PriceDay | null) =>
    day && (
      <div className="tile">
        <span className="label">{t(label)}</span>
        <span className="value">{shown(day.price)}</span>
        <span className="sub">{formatDate(day.date, locale)}</span>
      </div>
    );
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        {tile("investmentReport.tile.last", report.last)}
        {report.change !== null && (
          <div className="tile">
            <span className="label">{t("investmentReport.tile.change")}</span>
            <span className="value">
              <Percent figure={report.change} />
            </span>
            <span className="sub">
              {report.first &&
                t("investmentReport.tile.changeSince", {
                  date: formatDate(report.first.date, locale),
                })}
            </span>
          </div>
        )}
        {tile("investmentReport.tile.low", report.low)}
        {tile("investmentReport.tile.high", report.high)}
      </div>
      {report.prices.length === 0 ? (
        <p className="muted">{t("investmentReport.prices.none")}</p>
      ) : (
        <ChartFrame
          title={t("investmentReport.prices.chart", { code: report.commodity.code })}
          note={t("investmentReport.prices.chartNote", { code })}
          table={
            <table className="table">
              <caption className="sr-only">
                {t("investmentReport.prices.caption", { code: report.commodity.code })}
              </caption>
              <thead>
                <tr>
                  <th scope="col">{t("investmentReport.column.date")}</th>
                  <th scope="col" className="num">
                    {t("investmentReport.column.price")}
                  </th>
                  <th scope="col">{t("investmentReport.column.source")}</th>
                </tr>
              </thead>
              <tbody>
                {[...report.prices].reverse().map((day) => (
                  <tr key={day.date}>
                    <td>{formatDate(day.date, locale)}</td>
                    <td className="num">{priceText(day.price, locale)}</td>
                    <td>{sourceWords(t, day.source)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          }
        >
          {lines.length < 2 ? (
            <p className="muted">{t("securityPage.chart.none")}</p>
          ) : (
            <LineChart
              name={t("investmentReport.prices.chart", { code: report.commodity.code })}
              color={ONE}
              points={lines}
              locale={locale}
              labels="given"
              describe={(point) =>
                t("securityPage.chart.point", { date: point.words, price: point.shown })
              }
              renderHit={(point, attributes) => (
                <Link
                  key={point.key}
                  {...attributes}
                  to="/investments/prices/$commodity"
                  params={{ commodity: report.commodity.id }}
                />
              )}
            />
          )}
        </ChartFrame>
      )}
      {report.trades.length > 0 && (
        <section className="investment-section" aria-labelledby="price-trades">
          <h2 id="price-trades">{t("investmentReport.prices.trades")}</h2>
          <TableScroll>
            <table className="table report-table investment-table">
              <caption className="sr-only">{t("investmentReport.prices.trades")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("investmentReport.column.date")}</th>
                  <th scope="col">{t("investmentReport.column.what")}</th>
                  <th scope="col">{t("investmentReport.account")}</th>
                  <th scope="col" className="num">
                    {t("investmentReport.column.shares")}
                  </th>
                  <th scope="col" className="num">
                    {t("investmentReport.column.pricePaid")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {report.trades.map((trade) => (
                  <tr key={`${trade.transaction}-${trade.account.id}`}>
                    <td>
                      <DayLink accountId={trade.account.id} date={trade.date} locale={locale} />
                    </td>
                    <td>
                      {trade.kind
                        ? tradeWord(t, trade.kind)
                        : trade.shares.startsWith("-")
                          ? t("investmentReport.out")
                          : t("investmentReport.in")}
                    </td>
                    <td>{trade.account.path}</td>
                    <td className="num">{priceText(trade.shares, locale)}</td>
                    <td className="num">
                      {trade.price &&
                        withUnit(
                          priceText(trade.price, locale),
                          trade.currency.code !== code ? trade.currency.code : "",
                        )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableScroll>
        </section>
      )}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// A cost basis history
// ---------------------------------------------------------------------------------------

function CostBasisBody(props: {
  t: Translate;
  locale: string;
  view: InvestmentReportView;
  report: CostBasisReport;
}) {
  const { t, locale, report } = props;
  const currency = report.currency;
  const heads: [MessageId, boolean][] = [
    ["investmentReport.column.date", false],
    ["investmentReport.column.what", false],
    ["investmentReport.column.sharesIn", true],
    ["investmentReport.column.sharesOut", true],
    ["investmentReport.column.held", true],
    ["investmentReport.column.costAdded", true],
    ["investmentReport.column.costRemoved", true],
    ["investmentReport.column.costHeld", true],
    ["investmentReport.column.costPerShare", true],
    ["investmentReport.column.proceeds", true],
    ["investmentReport.column.gain", true],
  ];
  const shares = (value: string | null) => value && priceText(value, locale);
  const last = report.steps.at(-1);
  return (
    <>
      {last && (
        <div className="tiles tiles-fit report-tiles">
          <div className="tile">
            <span className="label">{t("investmentReport.column.held")}</span>
            <span className="value">{priceText(last.held, locale)}</span>
          </div>
          <Tile
            label={t("investmentReport.column.costHeld")}
            amount={last.cost}
            commodity={currency}
          />
          <div className="tile">
            <span className="label">{t("investmentReport.column.costPerShare")}</span>
            <span className="value">
              {last.costPerShare ? priceText(last.costPerShare, locale) : "–"}
            </span>
          </div>
        </div>
      )}
      <TableScroll>
        <table className="table report-table investment-table">
          <caption className="sr-only">{t("investmentReport.costBasis.caption")}</caption>
          <thead>
            <tr>
              {heads.map(([head, figure], index) => (
                <th key={head} scope="col" className={headClass(figure, index, 1)}>
                  {t(head)}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {report.opening && (
              <tr className="report-row line">
                <td>{formatDate(report.opening.date, locale)}</td>
                <th scope="row" className="report-name">
                  {t("investmentReport.costBasis.opening")}
                </th>
                <td />
                <td />
                <td className="num">{shares(report.opening.held)}</td>
                <td />
                <td />
                <td className="num">
                  <Money amount={report.opening.cost} commodity={currency} />
                </td>
                <td className="num">{shares(report.opening.costPerShare)}</td>
                <td />
                <td />
              </tr>
            )}
            {report.steps.map((step) => (
              <tr key={step.transaction} className="report-row">
                <td>
                  <DayLink accountId={step.account.id} date={step.date} locale={locale} />
                </td>
                <th scope="row" className="report-name">
                  {step.description || (step.kind ? tradeWord(t, step.kind) : "")}
                </th>
                <td className="num">{shares(step.sharesIn)}</td>
                <td className="num">{shares(step.sharesOut)}</td>
                <td className="num">{shares(step.held)}</td>
                <td className="num">
                  <Money amount={step.costAdded} commodity={currency} />
                </td>
                <td className="num">
                  <Money amount={step.costRemoved} commodity={currency} />
                </td>
                <td className="num">
                  <Money amount={step.cost} commodity={currency} />
                </td>
                <td className="num">{shares(step.costPerShare)}</td>
                <td className="num">
                  <Money amount={step.proceeds} commodity={currency} />
                </td>
                <td className="num">
                  <Money amount={step.gain} commodity={currency} />
                </td>
              </tr>
            ))}
            <tr className="report-row total">
              <td />
              <th scope="row" className="report-name">
                {t("report.column.total")}
              </th>
              <td className="num">{shares(report.sharesIn)}</td>
              <td className="num">{shares(report.sharesOut)}</td>
              <td />
              <td className="num">
                <Money amount={report.costAdded} commodity={currency} />
              </td>
              <td className="num">
                <Money amount={report.costRemoved} commodity={currency} />
              </td>
              <td />
              <td />
              <td className="num">
                <Money amount={report.proceeds} commodity={currency} />
              </td>
              <td className="num">
                <Money amount={report.gain} commodity={currency} />
              </td>
            </tr>
          </tbody>
        </table>
      </TableScroll>
    </>
  );
}

// ---------------------------------------------------------------------------------------
// Performance
// ---------------------------------------------------------------------------------------

function PerformanceBody(props: {
  t: Translate;
  locale: string;
  view: InvestmentReportView;
  report: PerformanceReport;
}) {
  const { t, locale, view, report } = props;
  const currency = view.currency;
  const heads: [MessageId, boolean][] = [
    ["investmentReport.column.period", false],
    ["investmentReport.column.startValue", true],
    ["investmentReport.column.endValue", true],
    ["investmentReport.column.moneyIn", true],
    ["investmentReport.column.moneyOut", true],
    ["investmentReport.column.income", true],
    ["investmentReport.column.realized", true],
    ["investmentReport.column.made", true],
    ["investmentReport.column.timeWeighted", true],
    ["investmentReport.column.moneyWeighted", true],
  ];
  const table = (
    title: MessageId,
    id: string,
    lines: PerformanceLine[],
    named: (line: PerformanceLine) => string,
  ) => (
    <section className="investment-section" aria-labelledby={id}>
      <h2 id={id}>{t(title)}</h2>
      <TableScroll>
        <table className="table report-table investment-table">
          <caption className="sr-only">{t(title)}</caption>
          <thead>
            <tr>
              {heads.map(([head, figure], index) => (
                <th key={head} scope="col" className={headClass(figure, index)}>
                  {t(head)}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {lines.map((line) => {
              const name = named(line);
              // A whole year's dates say no more than its name.
              const dates = rangeLabel(t, line.from, line.to, locale);
              return (
                <tr key={`${line.from}-${line.to}-${line.period ?? "year"}`} className="report-row">
                  <th scope="row" className="report-name">
                    {name}
                    {dates !== name && <span className="muted investment-span">{dates}</span>}
                  </th>
                  {[
                    line.startValue,
                    line.endValue,
                    line.moneyIn,
                    line.moneyOut,
                    line.income,
                    line.realized,
                    line.totalReturn,
                  ].map((amount, index) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the columns are fixed.
                    <td key={index} className="num">
                      <Money amount={amount} commodity={currency} />
                    </td>
                  ))}
                  <td className="num">
                    <Returned t={t} whole={line.timeWeighted} perYear={line.timeWeightedPerYear} />
                  </td>
                  <td className="num">
                    <Returned
                      t={t}
                      whole={line.moneyWeighted}
                      perYear={line.moneyWeightedPerYear}
                    />
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </TableScroll>
    </section>
  );
  return (
    <>
      {table(
        "investmentReport.performance.periods",
        "performance-periods",
        report.periods,
        (line) => (line.period ? t(`returns.period.${line.period}` as MessageId) : ""),
      )}
      {table("investmentReport.performance.years", "performance-years", report.years, (line) =>
        yearLabel(line.from, view.yearStart),
      )}
    </>
  );
}

/** A heading's class: a figure's is right-aligned, and the one over the rows' names, the first
 * unless `names` says otherwise, stays over them when the table scrolls sideways, as a
 * statement's does. */
function headClass(figure: boolean, index: number, names = 0): string | undefined {
  if (figure) {
    return "num";
  }
  return index === names ? "report-head report-account-head" : undefined;
}

/** A return over a period, and a year's worth of it beneath where the period is longer. */
function Returned(props: { t: Translate; whole: string | null; perYear: string | null }) {
  if (props.whole === null) {
    return null;
  }
  return (
    <>
      <Percent figure={props.whole} />
      {props.perYear !== null && (
        <span className="investment-per-year muted">
          {props.t("investmentReport.perYear")} <Percent figure={props.perYear} />
        </span>
      )}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// Notes
// ---------------------------------------------------------------------------------------

function Notes(props: { t: Translate; view: InvestmentReportView }) {
  const { t, view } = props;
  const notes: ReactNode[] = [];
  const body = view.body;
  if (body.type === "portfolio" || body.type === "performance") {
    notes.push(t("investmentReport.note.made"));
  }
  if (body.type === "realizedGains") {
    notes.push(t("investmentReport.note.wash"));
    if (!view.us) {
      notes.push(t("investmentReport.note.usTerms"));
    }
    if (body.unlisted > 0) {
      notes.push(
        t("investmentReport.note.unlisted", { count: body.unlisted, code: view.currency.code }),
      );
    }
    if (body.untaxedAccounts.length > 0) {
      notes.push(
        t("investmentReport.note.untaxed", {
          accounts: body.untaxedAccounts.map((account) => account.path).join(", "),
        }),
      );
    }
  }
  if (body.type === "costBasis" && body.otherCurrencies) {
    notes.push(t("investmentReport.note.otherCurrencies", { code: body.currency.code }));
  }
  for (const left of view.leftOut) {
    notes.push(
      t("investmentReport.note.leftOut", {
        count: left.accounts,
        code: left.commodity.code,
        currency: view.currency.code,
      }),
    );
  }
  if (view.problems.length > 0) {
    notes.push(
      <>
        {t("investmentReport.note.problems", { count: view.problems.length })}{" "}
        <Link to="/investments">{t("investmentReport.note.problems.link")}</Link>
      </>,
    );
  }
  if (notes.length === 0) {
    return null;
  }
  return (
    <ul className="report-notes">
      {notes.map((note, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the notes are fixed in their order.
        <li key={index}>
          <Icon name="question" size={18} />
          <span>{note}</span>
        </li>
      ))}
    </ul>
  );
}
