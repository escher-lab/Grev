// The Overview: the book at a glance, where a book opens. Its headline figures first, then
// what needs attention, then the last year in charts, each with its figures as a table. Every
// figure opens what lies behind it: a statement, a register, or the screen that deals with it.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useRef, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { drawn } from "../../components/charts/axis";
import { ChartFrame } from "../../components/charts/ChartFrame";
import { ColumnChart, type ColumnGroup } from "../../components/charts/ColumnChart";
import { LineChart, type LinePoint } from "../../components/charts/LineChart";
import { MOST_RANKED, RankedBars, type RankedItem } from "../../components/charts/RankedBars";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { Tile } from "../../components/Tile";
import { useFocusKeeper } from "../../components/useFocusKeeper";
import type { BookWhereaboutsView, CommodityView, OverviewView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { canonical, dayOf, formatDate, today, toMinor } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import { isNought } from "../business/openItems";
import { MoveDrawer } from "../places/MoveDrawer";
import { whereaboutsLine } from "../places/words";
import { rangeLabel } from "../reports/data";

/** The most accounts over their plan named one by one; the rest are counted. */
const MOST_OVER = 3;

const INCOME = "var(--chart-1)";
const SPENDING = "var(--chart-2)";
const ONE = "var(--chart-one)";

export function OverviewScreen() {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  const shown = useQuery({
    queryKey: keys.overview(day),
    queryFn: () => engine.overview(day),
  });
  const view = shown.data;
  const page = useRef<HTMLDivElement>(null);
  useFocusKeeper(page);

  return (
    <main className="main">
      <div className="page overview-page" ref={page}>
        <ProblemBanner />
        <div className="page-head">
          <div>
            <h1>{t("overview.title")}</h1>
            <p>{t("overview.subtitle", { date: formatDate(day, locale) })}</p>
          </div>
        </div>
        {shown.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, shown.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <Glance t={t} view={view} locale={locale} />
        )}
      </div>
    </main>
  );
}

function Glance(props: { t: Translate; view: OverviewView; locale: string }) {
  const { t, view, locale } = props;
  const money = (amount: string) => formatAmount(amount, view.currency, { locale });
  // An amount says apart how many documents in other currencies it leaves out.
  const leftOut = (others: number) =>
    others === 0 ? undefined : t("overview.tile.leftOut", { count: others });
  return (
    <>
      <div className="tiles tiles-fit overview-tiles">
        <Tile
          label={t("overview.tile.netWorth")}
          amount={view.netWorth}
          commodity={view.currency}
          note={changeWords(t, view, locale)}
          trend={view.netWorthByMonth.map((point) => drawn(point.figure))}
        />
        <Tile
          label={t("overview.tile.income")}
          amount={view.thisMonth.income}
          commodity={view.currency}
          note={t("overview.tile.lastMonth", { amount: money(view.lastMonth.income).text })}
        />
        <Tile
          label={t("overview.tile.spending")}
          amount={view.thisMonth.spending}
          commodity={view.currency}
          note={t("overview.tile.lastMonth", { amount: money(view.lastMonth.spending).text })}
        />
        {view.investments && (
          <Tile
            label={t("overview.tile.investments")}
            amount={view.investments.value}
            commodity={view.currency}
            note={investmentWords(t, view, locale)}
          />
        )}
        {view.business && (
          <Tile
            label={t("overview.tile.owedToYou")}
            amount={view.business.owedToYou}
            commodity={view.currency}
            note={
              isNought(view.business.overdue)
                ? t("overview.tile.owedToYou.none")
                : t("overview.tile.owedToYou.overdue", {
                    amount: money(view.business.overdue).text,
                  })
            }
            leftOut={leftOut(view.business.owedToYouOtherCurrencies)}
          />
        )}
        {view.business && (
          <Tile
            label={t("overview.tile.youOwe")}
            amount={view.business.youOwe}
            commodity={view.currency}
            note={
              // What is late matters first; then what falls due within the week.
              !isNought(view.business.youOweOverdue)
                ? t("overview.tile.youOwe.overdue", {
                    amount: money(view.business.youOweOverdue).text,
                  })
                : isNought(view.business.dueSoon)
                  ? t("overview.tile.youOwe.none")
                  : t("overview.tile.youOwe.dueSoon", { amount: money(view.business.dueSoon).text })
            }
            leftOut={leftOut(view.business.youOweOtherCurrencies)}
          />
        )}
        {view.budget && (
          <Tile
            label={t("overview.tile.left")}
            amount={view.budget.left}
            commodity={view.currency}
            note={t(
              view.budget.left.startsWith("-")
                ? "overview.tile.left.over"
                : "overview.tile.left.of",
              {
                planned: money(view.budget.planned).text,
                dates: rangeLabel(t, view.budget.from, view.budget.to, locale),
              },
            )}
          />
        )}
      </div>

      <Attention t={t} view={view} />

      <div className="overview-panels">
        <NetWorthChart t={t} view={view} locale={locale} />
        <FlowsChart t={t} view={view} locale={locale} />
        <Categories t={t} view={view} locale={locale} />
      </div>

      {view.leftOut.length > 0 && (
        <ul className="report-notes">
          {view.leftOut.map((leftOut) => (
            <li key={leftOut.commodity.code}>
              <Icon name="warning" size={18} />
              {leftOut.on === null
                ? t("report.note.leftOut", {
                    count: leftOut.accounts,
                    code: leftOut.commodity.code,
                  })
                : t("report.note.noRate", {
                    count: leftOut.accounts,
                    code: leftOut.commodity.code,
                    date: formatDate(leftOut.on, readerLocale()),
                  })}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/** How net worth has moved since the financial year began, in words that carry the sign. */
function changeWords(t: Translate, view: OverviewView, locale: string): string {
  const scale = view.currency.scale;
  const now = toMinor(view.netWorth, scale) ?? 0n;
  const before = toMinor(view.netWorthBefore, scale) ?? 0n;
  const date = formatDate(view.yearBegan, locale);
  if (now === before) {
    return t("overview.tile.netWorth.same", { date });
  }
  const change = now > before ? now - before : before - now;
  const amount = formatAmount(canonical(change, scale), view.currency, { locale }).text;
  return t(now > before ? "overview.tile.netWorth.up" : "overview.tile.netWorth.down", {
    amount,
    date,
  });
}

/** How the holdings' value has moved since the financial year began. */
function investmentWords(t: Translate, view: OverviewView, locale: string): string {
  const scale = view.currency.scale;
  const now = toMinor(view.investments?.value ?? "0", scale) ?? 0n;
  const before = toMinor(view.investments?.valueBefore ?? "0", scale) ?? 0n;
  const date = formatDate(view.yearBegan, locale);
  if (now === before) {
    return t("holdings.tile.value.same", { date });
  }
  const change = now > before ? now - before : before - now;
  const amount = formatAmount(canonical(change, scale), view.currency, { locale }).text;
  return t(now > before ? "holdings.tile.value.up" : "holdings.tile.value.down", {
    amount,
    date,
  });
}

/** What needs doing, each with an icon, words and a way there. */
function Attention(props: { t: Translate; view: OverviewView }) {
  const { t, view } = props;
  const engine = useEngine();
  // Asked for apart, so that the figures need not wait for it.
  const backups = useQuery({ queryKey: keys.backups, queryFn: () => engine.backups() });
  const whereabouts = useQuery({
    queryKey: keys.whereabouts,
    queryFn: () => engine.whereabouts(),
  });
  const [moving, setMoving] = useState(false);
  const attention = view.attention;
  const items: ReactNode[] = [];
  const whereItIs = whereabouts.data;
  if (whereItIs && whereItIs.place.kind !== "fine" && !whereItIs.stays) {
    items.push(<BadPlace key="place" where={whereItIs} onMove={() => setMoving(true)} />);
  }
  if (attention.waitingLines > 0) {
    items.push(
      <li key="lines">
        <Icon name="inbox" />
        <Link to="/inbox">{t("overview.attention.lines", { count: attention.waitingLines })}</Link>
      </li>,
    );
  }
  if (attention.documentsToReview > 0) {
    items.push(
      <li key="documents">
        <Icon name="document" />
        <Link to="/documents">
          {t("overview.attention.documents", { count: attention.documentsToReview })}
        </Link>
      </li>,
    );
  }
  if (attention.dueSchedules > 0) {
    items.push(
      <li key="schedules">
        <Icon name="repeat" />
        <Link to="/schedules">
          {t("overview.attention.schedules", { count: attention.dueSchedules })}
        </Link>
      </li>,
    );
  }
  if (attention.investments > 0) {
    items.push(
      <li key="investments">
        <Icon name="chart" />
        <Link to="/investments">
          {t("overview.attention.investments", { count: attention.investments })}
        </Link>
      </li>,
    );
  }
  if (attention.overdueInvoices > 0) {
    items.push(
      <li key="overdue-invoices">
        <Icon name="warning" />
        <Link to="/business" search={{ state: "overdue" }}>
          {t("overview.attention.overdueInvoices", { count: attention.overdueInvoices })}
        </Link>
      </li>,
    );
  }
  if (attention.billsDue > 0) {
    items.push(
      <li key="bills-due">
        <Icon name="document" />
        <Link to="/business/purchases" search={{ kind: "bill", state: "due" }}>
          {t("overview.attention.billsDue", { count: attention.billsDue })}
        </Link>
      </li>,
    );
  }
  if (attention.salesDrafts > 0) {
    items.push(
      <li key="sales-drafts">
        <Icon name="edit" />
        <Link to="/business" search={{ state: "draft" }}>
          {t("overview.attention.salesDrafts", { count: attention.salesDrafts })}
        </Link>
      </li>,
    );
  }
  if (attention.purchaseDrafts > 0) {
    items.push(
      <li key="purchase-drafts">
        <Icon name="edit" />
        <Link to="/business/purchases" search={{ state: "draft" }}>
          {t("overview.attention.purchaseDrafts", { count: attention.purchaseDrafts })}
        </Link>
      </li>,
    );
  }
  if (attention.unallocatedPayments > 0) {
    items.push(
      <li key="unallocated">
        <Icon name="payment" />
        <Link to="/business/payments" search={{ state: "unallocated" }}>
          {t("overview.attention.unallocated", { count: attention.unallocatedPayments })}
        </Link>
      </li>,
    );
  }
  for (const over of attention.overBudget.slice(0, MOST_OVER)) {
    items.push(
      <li key={over.account.id}>
        <Icon name="warning" />
        <Link to="/budgets">
          {t("overview.attention.over", {
            account: over.account.path,
            spent: formatAmount(over.spent, view.currency, { locale: readerLocale() }).text,
            planned: formatAmount(over.planned, view.currency, { locale: readerLocale() }).text,
          })}
        </Link>
      </li>,
    );
  }
  const more = attention.overBudget.length - MOST_OVER;
  if (more > 0) {
    items.push(
      <li key="more-over">
        <Icon name="warning" />
        <Link to="/budgets">{t("overview.attention.overMore", { count: more })}</Link>
      </li>,
    );
  }
  const copies = backups.data?.attention;
  if (copies) {
    const uncopied = copies.kind === "not_copied";
    items.push(
      <li key="backups">
        <Icon name="warning" />
        <Link to="/settings">
          {t(uncopied ? "overview.attention.notCopied" : "overview.attention.placeNotReached", {
            never: String(copies.since === null),
            since: copies.since === null ? "" : formatDate(dayOf(copies.since), readerLocale()),
            why: t(uncopied ? "backup.why" : "place.why", { reason: copies.reason }),
          })}
        </Link>
      </li>,
    );
  }
  return (
    <section className="attention" aria-labelledby="attention-title">
      <h2 id="attention-title">{t("overview.attention.title")}</h2>
      {items.length > 0 ? (
        <ul className="attention-list">{items}</ul>
      ) : (
        <p className="attention-none">
          <span className="status status-positive">
            <Icon name="checkCircle" />
            {t("overview.attention.none")}
          </span>
        </p>
      )}
      <MoveDrawer isOpen={moving} onClose={() => setMoving(false)} />
    </section>
  );
}

/** That the book is in no good place, with the two things to do about it. */
function BadPlace(props: { where: BookWhereaboutsView; onMove: () => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const keep = useMutation({
    mutationFn: () => engine.keepBookHere(),
    onSuccess: () => {
      const stays: BookWhereaboutsView = { ...props.where, stays: true };
      queryClient.setQueryData(keys.whereabouts, stays);
    },
    onError: problems.report,
  });
  return (
    <li className="attention-place">
      <Icon name="warning" />
      <span id="attention-place">{whereaboutsLine(t, props.where.place)}</span>
      <span className="attention-place-ways">
        <button
          type="button"
          className="btn"
          aria-describedby="attention-place"
          onClick={props.onMove}
        >
          {t("whereabouts.move")}
        </button>
        <button
          type="button"
          className="btn btn-ghost"
          aria-describedby="attention-place"
          {...oneAtATime(keep.isPending, () => keep.mutate())}
        >
          {t("whereabouts.keep")}
        </button>
      </span>
    </li>
  );
}

/** A month's name under an axis, and in full. */
function monthNames(locale: string) {
  const short = new Intl.DateTimeFormat(locale, { month: "short", timeZone: "UTC" });
  const long = new Intl.DateTimeFormat(locale, {
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });
  const at = (date: string) => {
    const [year = 2000, month = 1] = date.split("-").map(Number);
    return Date.UTC(year, month - 1, 1);
  };
  return {
    short: (date: string) => short.format(at(date)),
    long: (date: string) => long.format(at(date)),
  };
}

function NetWorthChart(props: { t: Translate; view: OverviewView; locale: string }) {
  const { t, view, locale } = props;
  const names = monthNames(locale);
  const points: LinePoint[] = view.netWorthByMonth.map((point) => ({
    key: point.on,
    label: names.short(point.on),
    words: formatDate(point.on, locale),
    value: point.figure,
    shown: formatAmount(point.figure, view.currency, { locale }).text,
  }));
  return (
    <ChartFrame
      title={t("overview.netWorth.title")}
      note={t("overview.netWorth.note")}
      table={
        <table className="table">
          <thead>
            <tr>
              <th scope="col">{t("overview.table.day")}</th>
              <th scope="col" className="num">
                {t("overview.tile.netWorth")}
              </th>
            </tr>
          </thead>
          <tbody>
            {view.netWorthByMonth.map((point) => (
              <tr key={point.on}>
                <td>{formatDate(point.on, locale)}</td>
                <td className="num">
                  <Figure amount={point.figure} commodity={view.currency} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      }
    >
      <LineChart
        name={t("overview.netWorth.title")}
        color={ONE}
        points={points}
        locale={locale}
        describe={(point) =>
          t("overview.netWorth.point", { date: point.words, figure: point.shown })
        }
        renderHit={(point, attributes) => (
          <Link
            key={point.key}
            {...attributes}
            to="/reports/$report"
            params={{ report: "balance-sheet" }}
            search={{ to: point.key }}
          />
        )}
      />
    </ChartFrame>
  );
}

function FlowsChart(props: { t: Translate; view: OverviewView; locale: string }) {
  const { t, view, locale } = props;
  const names = monthNames(locale);
  const money = (amount: string) => formatAmount(amount, view.currency, { locale }).text;
  const groups: (ColumnGroup & { from: string; to: string })[] = view.months.map((month) => ({
    key: month.from,
    from: month.from,
    to: month.to,
    label: names.short(month.from),
    words: names.long(month.from),
    figures: [
      { value: month.income, shown: money(month.income) },
      { value: month.spending, shown: money(month.spending) },
    ],
  }));
  const series = [
    { name: t("overview.income"), color: INCOME },
    { name: t("overview.spending"), color: SPENDING },
  ];
  return (
    <ChartFrame
      title={t("overview.flows.title")}
      note={t("overview.flows.note")}
      legend={series.map((entry) => ({ ...entry, mark: "bar" as const }))}
      table={
        <table className="table">
          <thead>
            <tr>
              <th scope="col">{t("overview.table.month")}</th>
              <th scope="col" className="num">
                {t("overview.income")}
              </th>
              <th scope="col" className="num">
                {t("overview.spending")}
              </th>
            </tr>
          </thead>
          <tbody>
            {view.months.map((month) => (
              <tr key={month.from}>
                <td>{names.long(month.from)}</td>
                <td className="num">
                  <Figure amount={month.income} commodity={view.currency} />
                </td>
                <td className="num">
                  <Figure amount={month.spending} commodity={view.currency} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      }
    >
      <ColumnChart
        series={series}
        groups={groups}
        locale={locale}
        describe={(group) =>
          t("overview.flows.month", {
            month: group.words,
            income: group.figures[0]?.shown ?? "",
            spending: group.figures[1]?.shown ?? "",
          })
        }
        renderHit={(group, attributes) => {
          const month = groups.find((candidate) => candidate.key === group.key);
          return (
            <Link
              key={group.key}
              {...attributes}
              to="/reports/$report"
              params={{ report: "income-statement" }}
              search={{ from: month?.from, to: month?.to }}
            />
          );
        }}
      />
    </ChartFrame>
  );
}

function Categories(props: { t: Translate; view: OverviewView; locale: string }) {
  const { t, view, locale } = props;
  const currency: CommodityView = view.currency;
  const money = (amount: string) => formatAmount(amount, currency, { locale }).text;
  const items: RankedItem[] = view.categories.slice(0, MOST_RANKED).map((category) => ({
    key: category.account.id,
    name: category.account.path.split(":").pop() ?? category.account.path,
    value: category.figure,
    shown: money(category.figure),
  }));
  const rest = view.categories.slice(MOST_RANKED);
  let restItem: RankedItem | undefined;
  if (rest.length > 0) {
    const total = rest.reduce(
      (sum, category) => sum + (toMinor(category.figure, currency.scale) ?? 0n),
      0n,
    );
    const value = canonical(total, currency.scale);
    restItem = {
      key: "rest",
      name: t("overview.categories.rest", { count: rest.length }),
      value,
      shown: money(value),
    };
  }
  const month = view.thisMonth;
  return (
    <ChartFrame title={t("overview.categories.title")} note={t("overview.categories.note")}>
      {items.length === 0 ? (
        <p className="muted">{t("overview.categories.none")}</p>
      ) : (
        <RankedBars
          label={t("overview.categories.title")}
          items={items}
          {...(restItem ? { rest: restItem } : {})}
          renderLink={(item, inside) => (
            <Link
              className="ranked-row"
              to="/account/$accountId"
              params={{ accountId: item.key }}
              search={{ q: `from:${month.from} to:${month.to}`, sub: 1 }}
            >
              {inside}
            </Link>
          )}
        />
      )}
    </ChartFrame>
  );
}
