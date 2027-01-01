// One security's page: what every account holds of it, what that cost and is worth, what it
// has made, its returns, its price over time, the lots held, each sale, and its newest trades
// and income. Its details are changed in the same drawer as on the Securities tab.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { ChartFrame } from "../../components/charts/ChartFrame";
import { LineChart, type LinePoint } from "../../components/charts/LineChart";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { PageProblem } from "../../components/PageProblem";
import { TableScroll } from "../../components/TableScroll";
import { Tile } from "../../components/Tile";
import {
  type CommodityView,
  type PeriodReturn,
  type PricePoint,
  type SecurityPageView,
  type Term,
  toEngineError,
} from "../../engine";
import { readerLocale, withUnit } from "../../format/amount";
import { formatDate, today } from "../../format/entry";
import { describeError, type MessageId, type Translate, useT } from "../../i18n";
import { useAnnouncement, useSayOnward } from "../inbox/InboxFrame";
import { Percent, percentText } from "./HoldingsScreen";
import { priceText } from "./InvestmentsHead";
import { type SecurityDraft, SecurityDrawer, securityDraftOf } from "./SecurityDrawer";
import { SettingsDrawer } from "./SettingsDrawer";
import { tradeWord } from "./TradeDrawer";

const route = getRouteApi("/investments/security/$security");

const ONE = "var(--chart-one)";

/** How far back the price chart looks. */
type Range = "year" | "five" | "all";

export function SecurityScreen() {
  const { security } = route.useParams();
  const engine = useEngine();
  const navigate = useNavigate();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  // It cannot be asked for once it is deleted, and it is here until the list has opened.
  const [going, setGoing] = useState(false);
  const page = useQuery({
    queryKey: keys.securityPage(security, day),
    queryFn: () => engine.securityPage({ security }),
    enabled: !going,
  });
  const [announcement, announce] = useAnnouncement(security);
  const sayOnward = useSayOnward();
  const [editing, setEditing] = useState<SecurityDraft | null>(null);
  const [settings, setSettings] = useState(false);
  const view = page.data;

  return (
    <main className="main">
      <div className="page investments-page security-page">
        <ProblemBanner />
        <p className="security-back">
          <Link to="/investments">
            <Icon name="chevronLeft" />
            {t("securityPage.back")}
          </Link>
        </p>
        {page.isError && toEngineError(page.error).code === "commodity.not_found" ? (
          <PageProblem title={t("securityPage.gone.title")} gone>
            {t("securityPage.gone")}
          </PageProblem>
        ) : page.isError ? (
          <PageProblem title={t("securityPage.gone.title")}>
            {describeError(t, page.error)}
          </PageProblem>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <div className="page-head">
              <div>
                <h1>{view.security.commodity.name}</h1>
                <p>
                  {view.security.exchange
                    ? t("securityPage.subtitle", {
                        code: view.security.commodity.code,
                        exchange: view.security.exchange,
                      })
                    : t("securityPage.subtitle.unlisted", {
                        code: view.security.commodity.code,
                      })}
                </p>
              </div>
              <div className="page-actions">
                <button type="button" className="btn" onClick={() => setSettings(true)}>
                  <Icon name="settings" />
                  {t("investments.settings")}
                </button>
                <button
                  type="button"
                  className="btn"
                  onClick={() => setEditing(securityDraftOf(view.security))}
                >
                  <Icon name="edit" />
                  {t("securityPage.edit")}
                </button>
              </div>
            </div>
            <p className="register-note" role="status">
              {announcement}
            </p>
            <Tiles t={t} view={view} locale={locale} />
            <PriceChart t={t} view={view} locale={locale} />
            <Returns t={t} periods={view.returns} locale={locale} />
            <Lots t={t} view={view} locale={locale} />
            <Sales t={t} view={view} locale={locale} />
            <Trades t={t} view={view} locale={locale} />
            <HeldIn t={t} view={view} />
          </>
        )}
      </div>
      <SecurityDrawer
        draft={editing}
        onClose={() => setEditing(null)}
        onDone={announce}
        onDeleting={setGoing}
        onDeleted={(said) => {
          sayOnward(said);
          void navigate({ to: "/investments/securities" });
        }}
      />
      <SettingsDrawer isOpen={settings} onClose={() => setSettings(false)} onDone={announce} />
    </main>
  );
}

function Tiles(props: { t: Translate; view: SecurityPageView; locale: string }) {
  const { t, view, locale } = props;
  const security = view.security.commodity;
  const currency = view.currency;
  return (
    <div className="tiles tiles-fit">
      <Tile
        label={t("securityPage.tile.shares")}
        amount={view.shares}
        commodity={security}
        note={t("securityPage.tile.shares.note", { count: view.accounts.length })}
      />
      {view.value !== null && view.price ? (
        <Tile
          label={t("securityPage.tile.value")}
          amount={view.value}
          commodity={currency}
          note={t("securityPage.tile.value.note", {
            price: priceText(view.price.price, locale),
            date: formatDate(view.price.date, locale),
          })}
        />
      ) : (
        <div className="tile">
          <span className="label">{t("securityPage.tile.value")}</span>
          <span className="value">–</span>
          <span className="sub">{t("securityPage.tile.value.none")}</span>
        </div>
      )}
      {view.cost !== null && (
        <Tile label={t("securityPage.tile.cost")} amount={view.cost} commodity={currency} />
      )}
      {view.unrealized !== null && (
        <Tile
          label={t("securityPage.tile.unrealized")}
          amount={view.unrealized}
          commodity={currency}
        />
      )}
      <Tile label={t("securityPage.tile.realized")} amount={view.realized} commodity={currency} />
      <Tile label={t("securityPage.tile.income")} amount={view.income} commodity={currency} />
    </div>
  );
}

/**
 * The prices to draw: over a year, the last of each week; over five years or all, the last of
 * each month, or of each quarter where all is more than ten years. Each point keeps its own day.
 */
function sampled(prices: readonly PricePoint[], range: Range, day: string): PricePoint[] {
  const [year = 2000, month = 1, date = 1] = day.split("-").map(Number);
  const back = range === "year" ? 1 : range === "five" ? 5 : null;
  const from =
    back === null
      ? ""
      : `${year - back}-${String(month).padStart(2, "0")}-${String(date).padStart(2, "0")}`;
  const kept = prices.filter((point) => point.date > from);
  const first = kept[0]?.date ?? day;
  const years = year - Number(first.slice(0, 4));
  const bucket = (point: PricePoint): string => {
    if (range === "year") {
      // Weeks counted from the epoch, so a week's last price stands for it.
      const [y = 2000, m = 1, d = 1] = point.date.split("-").map(Number);
      return String(Math.floor(Date.UTC(y, m - 1, d) / (7 * 86_400_000)));
    }
    if (years > 10) {
      const quarter = Math.floor((Number(point.date.slice(5, 7)) - 1) / 3);
      return `${point.date.slice(0, 4)}-q${quarter}`;
    }
    return point.date.slice(0, 7);
  };
  const lasts = new Map<string, PricePoint>();
  for (const point of kept) {
    lasts.set(bucket(point), point);
  }
  return [...lasts.values()];
}

function PriceChart(props: { t: Translate; view: SecurityPageView; locale: string }) {
  const { t, view, locale } = props;
  const [range, setRange] = useState<Range>("year");
  const points = sampled(view.prices, range, view.asOf);
  // Over a year, each month is named where it begins; over years, each year.
  const named = new Intl.DateTimeFormat(locale, {
    ...(range === "year" ? { month: "short" } : { year: "numeric" }),
    timeZone: "UTC",
  });
  const at = (date: string) => {
    const [year = 2000, month = 1, day = 1] = date.split("-").map(Number);
    return Date.UTC(year, month - 1, day);
  };
  const begins = (date: string) => (range === "year" ? date.slice(0, 7) : date.slice(0, 4));
  const shown = (price: string) => withUnit(priceText(price, locale), view.currency.code);
  // Where each month or year begins; the first point is named only where the next name is
  // far enough on not to crowd it.
  const starts = points
    .map((_, index) => index)
    .filter(
      (index) =>
        index === 0 || begins(points[index - 1]?.date ?? "") !== begins(points[index]?.date ?? ""),
    );
  if (starts.length > 1 && (starts[1] ?? 0) < 3) {
    starts.shift();
  }
  const labelled = new Set(starts);
  const drawn: LinePoint[] = points.map((point, index) => ({
    key: point.date,
    label: labelled.has(index) ? named.format(at(point.date)) : "",
    words: formatDate(point.date, locale),
    value: point.price,
    shown: shown(point.price),
  }));
  const ranges: [Range, MessageId][] = [
    ["year", "securityPage.chart.range.year"],
    ["five", "securityPage.chart.range.five"],
    ["all", "securityPage.chart.range.all"],
  ];
  return (
    <section className="security-chart">
      <fieldset className="segmented security-range">
        <legend className="sr-only">{t("securityPage.chart.range")}</legend>
        {ranges.map(([value, words]) => (
          <button
            key={value}
            type="button"
            aria-pressed={range === value}
            onClick={() => setRange(value)}
          >
            {t(words)}
          </button>
        ))}
      </fieldset>
      <ChartFrame
        title={t("securityPage.chart.title")}
        note={t("securityPage.chart.note", { code: view.currency.code })}
        table={
          <table className="table">
            <thead>
              <tr>
                <th scope="col">{t("securityPage.chart.table.date")}</th>
                <th scope="col" className="num">
                  {t("securityPage.chart.table.price")}
                </th>
              </tr>
            </thead>
            <tbody>
              {[...points].reverse().map((point) => (
                <tr key={point.date}>
                  <td>{formatDate(point.date, locale)}</td>
                  <td className="num">{priceText(point.price, locale)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        }
      >
        {drawn.length < 2 ? (
          <p className="muted">{t("securityPage.chart.none")}</p>
        ) : (
          <LineChart
            name={t("securityPage.chart.title")}
            color={ONE}
            points={drawn}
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
                params={{ commodity: view.security.commodity.id }}
              />
            )}
          />
        )}
      </ChartFrame>
    </section>
  );
}

const PERIOD_WORDS: Record<PeriodReturn["period"], MessageId> = {
  year: "returns.period.year",
  one_year: "returns.period.one_year",
  three_years: "returns.period.three_years",
  five_years: "returns.period.five_years",
  ten_years: "returns.period.ten_years",
  all: "returns.period.all",
};

/** A return over a period, with what it comes to a year where the period is longer. */
function RateCell(props: {
  t: Translate;
  whole: string | null;
  perYear: string | null;
  locale: string;
}) {
  const { t, whole, perYear, locale } = props;
  if (whole === null) {
    return <span className="muted">{t("returns.none")}</span>;
  }
  return (
    <>
      <Percent figure={whole} />
      {perYear !== null && (
        <span className="muted returns-per-year">
          {t("returns.perYear", { figure: percentText(t, perYear, locale) })}
        </span>
      )}
    </>
  );
}

export function Returns(props: { t: Translate; periods: readonly PeriodReturn[]; locale: string }) {
  const { t, periods, locale } = props;
  return (
    <section className="security-section" aria-labelledby="security-returns">
      <h2 id="security-returns">{t("securityPage.returns.title")}</h2>
      <p className="field-hint">{t("returns.hint")}</p>
      {periods.length === 0 ? (
        <p className="muted">{t("returns.empty")}</p>
      ) : (
        <TableScroll>
          <table className="table returns-table">
            <caption className="sr-only">{t("securityPage.returns.caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("returns.period")}</th>
                <th scope="col">{t("returns.dates")}</th>
                <th scope="col" className="num">
                  {t("returns.timeWeighted")}
                </th>
                <th scope="col" className="num">
                  {t("returns.moneyWeighted")}
                </th>
              </tr>
            </thead>
            <tbody>
              {periods.map((period) => (
                <tr key={period.period}>
                  <th scope="row" className="returns-period">
                    {t(PERIOD_WORDS[period.period])}
                  </th>
                  <td>
                    {formatDate(period.from, locale)} – {formatDate(period.to, locale)}
                  </td>
                  <td className="num">
                    <RateCell
                      t={t}
                      whole={period.timeWeighted}
                      perYear={period.timeWeightedPerYear}
                      locale={locale}
                    />
                  </td>
                  <td className="num">
                    <RateCell
                      t={t}
                      whole={period.moneyWeighted}
                      perYear={period.moneyWeightedPerYear}
                      locale={locale}
                    />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </TableScroll>
      )}
    </section>
  );
}

function termWords(t: Translate, term: Term | null): string {
  return term ? t(`trade.term.${term}`) : "";
}

function Section(props: { id: string; title: string; children: ReactNode }) {
  return (
    <section className="security-section" aria-labelledby={props.id}>
      <h2 id={props.id}>{props.title}</h2>
      {props.children}
    </section>
  );
}

function Lots(props: { t: Translate; view: SecurityPageView; locale: string }) {
  const { t, view, locale } = props;
  const security = view.security.commodity;
  const termed = view.lots.some((lot) => lot.term !== null);
  return (
    <Section id="security-lots" title={t("securityPage.lots.title")}>
      {view.lots.length === 0 ? (
        <p className="muted">{t("securityPage.lots.none")}</p>
      ) : (
        <TableScroll>
          <table className="table">
            <caption className="sr-only">{t("securityPage.lots.caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("securityPage.lots.acquired")}</th>
                <th scope="col">{t("securityPage.lots.account")}</th>
                <th scope="col" className="num">
                  {t("securityPage.lots.shares")}
                </th>
                <th scope="col" className="num">
                  {t("securityPage.lots.cost")}
                </th>
                <th scope="col" className="num">
                  {t("securityPage.lots.perShare")}
                </th>
                <th scope="col" className="num">
                  {t("securityPage.lots.value")}
                </th>
                <th scope="col" className="num">
                  {t("securityPage.lots.gain")}
                </th>
                {termed && <th scope="col">{t("securityPage.lots.term")}</th>}
              </tr>
            </thead>
            <tbody>
              {view.lots.map((lot) => (
                <tr key={`${lot.account.id}-${lot.lot}`}>
                  <td>{formatDate(lot.acquired, locale)}</td>
                  <td>{lot.account.path}</td>
                  <td className="num">
                    <Figure amount={lot.shares} commodity={security} />
                  </td>
                  <td className="num">
                    <Figure amount={lot.cost} commodity={lot.currency} />
                  </td>
                  <td className="num">
                    {lot.costPerShare !== null && priceText(lot.costPerShare, locale)}
                  </td>
                  <td className="num">
                    {lot.value !== null && <Figure amount={lot.value} commodity={lot.currency} />}
                  </td>
                  <td className="num">
                    {lot.gain !== null && <Figure amount={lot.gain} commodity={lot.currency} />}
                  </td>
                  {termed && <td>{termWords(t, lot.term)}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        </TableScroll>
      )}
    </Section>
  );
}

function Sales(props: { t: Translate; view: SecurityPageView; locale: string }) {
  const { t, view, locale } = props;
  const security = view.security.commodity;
  const termed = view.sales.some((sale) => sale.term !== null);
  return (
    <Section id="security-sales" title={t("securityPage.sales.title")}>
      {view.sales.length === 0 ? (
        <p className="muted">{t("securityPage.sales.none")}</p>
      ) : (
        <TableScroll>
          <table className="table">
            <caption className="sr-only">{t("securityPage.sales.caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("securityPage.sales.date")}</th>
                <th scope="col">{t("securityPage.sales.acquired")}</th>
                <th scope="col" className="num">
                  {t("securityPage.sales.shares")}
                </th>
                <th scope="col" className="num">
                  {t("securityPage.sales.proceeds")}
                </th>
                <th scope="col" className="num">
                  {t("securityPage.sales.cost")}
                </th>
                <th scope="col" className="num">
                  {t("securityPage.sales.gain")}
                </th>
                {termed && <th scope="col">{t("securityPage.sales.term")}</th>}
              </tr>
            </thead>
            <tbody>
              {view.sales.map((sale, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: a sale may take from a lot in parts.
                <tr key={at}>
                  <td>{formatDate(sale.date, locale)}</td>
                  <td>{sale.acquired ? formatDate(sale.acquired, locale) : ""}</td>
                  <td className="num">
                    <Figure amount={sale.shares} commodity={security} />
                  </td>
                  <td className="num">
                    <Figure amount={sale.proceeds} commodity={sale.currency} />
                  </td>
                  <td className="num">
                    <Figure amount={sale.cost} commodity={sale.costCurrency} />
                  </td>
                  <td className="num">
                    {sale.gain !== null && <Figure amount={sale.gain} commodity={sale.currency} />}
                    {sale.wash && (
                      <span className="status status-warning security-wash">
                        <Icon name="warning" size={18} />
                        {t("securityPage.sales.wash")}
                        <span className="sr-only">
                          {t("securityPage.sales.wash.detail", {
                            disallowed: sale.wash.disallowed,
                          })}
                        </span>
                      </span>
                    )}
                  </td>
                  {termed && <td>{termWords(t, sale.term)}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        </TableScroll>
      )}
    </Section>
  );
}

function Trades(props: { t: Translate; view: SecurityPageView; locale: string }) {
  const { t, view, locale } = props;
  const security: CommodityView = view.security.commodity;
  return (
    <Section id="security-trades" title={t("securityPage.trades.title")}>
      <TableScroll>
        <table className="table">
          <caption className="sr-only">{t("securityPage.trades.caption")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("securityPage.trades.date")}</th>
              <th scope="col">{t("securityPage.trades.kind")}</th>
              <th scope="col">{t("securityPage.trades.description")}</th>
              <th scope="col" className="num">
                {t("securityPage.trades.shares")}
              </th>
              <th scope="col" className="num">
                {t("securityPage.trades.value")}
              </th>
              <th scope="col" className="num">
                {t("securityPage.trades.income")}
              </th>
            </tr>
          </thead>
          <tbody>
            {view.trades.map((trade) => (
              <tr key={`${trade.transaction}-${trade.account.id}`}>
                <td>{formatDate(trade.date, locale)}</td>
                <td>{trade.kind ? tradeWord(t, trade.kind) : ""}</td>
                <td className="col-words">
                  <Link to="/account/$accountId" params={{ accountId: trade.account.id }}>
                    {trade.description}
                  </Link>
                </td>
                <td className="num">
                  <Figure amount={trade.shares} commodity={security} />
                </td>
                <td className="num">
                  <Figure amount={trade.value} commodity={trade.currency} />
                </td>
                <td className="num">
                  {trade.income !== null && (
                    <Figure amount={trade.income} commodity={trade.currency} />
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableScroll>
      {view.tradeCount > view.trades.length && (
        <p className="field-hint">
          {t("securityPage.trades.more", { shown: view.trades.length, count: view.tradeCount })}
        </p>
      )}
    </Section>
  );
}

const METHOD_WORDS: Record<string, MessageId> = {
  fifo: "settings.method.fifo",
  lifo: "settings.method.lifo",
  average: "settings.method.average",
  chosen: "settings.method.chosen",
};

function HeldIn(props: { t: Translate; view: SecurityPageView }) {
  const { t, view } = props;
  if (view.accounts.length === 0) {
    return null;
  }
  return (
    <Section id="security-accounts" title={t("securityPage.accounts.title")}>
      <ul className="security-accounts">
        {view.accounts.map((setting) => (
          <li key={setting.account.id}>
            <Link to="/account/$accountId" params={{ accountId: setting.account.id }}>
              {t("securityPage.accounts.method", {
                account: setting.account.path,
                method: t(
                  setting.costBasis
                    ? (METHOD_WORDS[setting.costBasis] ?? "settings.method.book")
                    : "settings.method.book",
                ).toLowerCase(),
              })}
            </Link>
          </li>
        ))}
      </ul>
    </Section>
  );
}
