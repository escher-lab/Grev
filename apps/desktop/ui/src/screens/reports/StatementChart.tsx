// A statement's figures as a chart, where a chart says something the table does not: net
// worth over a balance sheet's columns, income and spending over an income statement's, and
// the largest accounts of a single period. The table stays the default and is one switch
// away, so the chart needs no table of its own; which one shows is kept in the address.

import { Link } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { drawn } from "../../components/charts/axis";
import { ChartFrame } from "../../components/charts/ChartFrame";
import { ColumnChart, type ColumnGroup } from "../../components/charts/ColumnChart";
import { LineChart, type LinePoint } from "../../components/charts/LineChart";
import { MOST_RANKED, RankedBars, type RankedItem } from "../../components/charts/RankedBars";
import type { ReportColumn, ReportRow, ReportView } from "../../engine";
import { formatAmount } from "../../format/amount";
import { canonical, toMinor } from "../../format/entry";
import type { Translate } from "../../i18n";
import { columnHead, type FigureTarget, rowName, targetOf } from "./data";

export type StatementChartKind = "net-worth" | "flows" | "largest";

/** The statement's own periods, without a total, a comparison or a change. */
function periods(view: ReportView): { column: ReportColumn; index: number }[] {
  return view.columns
    .map((column, index) => ({ column, index }))
    .filter(({ column }) => column.kind === "period");
}

function total(view: ReportView, key: string): ReportRow | undefined {
  return view.rows.find((row) => row.kind === "total" && row.key === key);
}

/** The accounts with the largest figures in a single period: spending, or what is owned. */
function largest(view: ReportView): { row: ReportRow; value: string }[] {
  const section = view.measure === "balance" ? "assets" : "expenses";
  const at = periods(view)[0]?.index ?? 0;
  return view.rows
    .filter(
      (row) =>
        row.kind === "account" &&
        !row.hasChildren &&
        row.key === section &&
        row.account?.commodity.id === view.currency.id,
    )
    .flatMap((row) => {
      const value = row.figures[at];
      return value != null && drawn(value) > 0 ? [{ row, value }] : [];
    })
    .sort((a, b) => drawn(b.value) - drawn(a.value));
}

/** Which chart, if any, says something about this statement. */
export function chartOf(view: ReportView): StatementChartKind | null {
  if (view.layout !== "tree") {
    return null;
  }
  const shown = periods(view);
  if (shown.length >= 2) {
    if (view.measure === "balance" && total(view, "net-worth")) {
      return "net-worth";
    }
    if (view.measure === "flow" && total(view, "income") && total(view, "expenses")) {
      return "flows";
    }
    return null;
  }
  if (shown.length === 1 && largest(view).length > 0) {
    return "largest";
  }
  return null;
}

/** A link to where a figure's transactions are, around what it is given. */
function targetLink(target: FigureTarget, className: string, inside: ReactNode) {
  switch (target.kind) {
    case "register":
      return (
        <Link
          className={className}
          to="/account/$accountId"
          params={{ accountId: target.account }}
          search={target.search}
        >
          {inside}
        </Link>
      );
    case "report":
      return (
        <Link
          className={className}
          to="/reports/$report"
          params={{ report: target.report }}
          search={target.search}
        >
          {inside}
        </Link>
      );
    case "plan":
      return (
        <Link className={className} to="/budgets" search={target.search}>
          {inside}
        </Link>
      );
  }
}

export function StatementChart(props: {
  t: Translate;
  view: ReportView;
  locale: string;
  kind: StatementChartKind;
}) {
  const { t, view, locale } = props;
  const money = (amount: string) => formatAmount(amount, view.currency, { locale }).text;
  const shown = periods(view);

  if (props.kind === "net-worth") {
    const row = total(view, "net-worth");
    const points: LinePoint[] = shown.map(({ column, index }) => {
      const value = row?.figures[index] ?? "0";
      const head = columnHead(t, view, column, locale);
      return { key: column.to, label: head, words: head, value, shown: money(value) };
    });
    return (
      <ChartFrame title={t("report.chart.netWorth")} note={t("report.chart.netWorth.note")}>
        <LineChart
          name={t("report.chart.netWorth")}
          color="var(--chart-one)"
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

  if (props.kind === "flows") {
    const income = total(view, "income");
    const spending = total(view, "expenses");
    const groups: (ColumnGroup & { from: string; to: string })[] = shown.map(
      ({ column, index }) => {
        const head = columnHead(t, view, column, locale);
        const earned = income?.figures[index] ?? "0";
        const spent = spending?.figures[index] ?? "0";
        return {
          key: `${column.from}..${column.to}`,
          from: column.from,
          to: column.to,
          label: head,
          words: head,
          figures: [
            { value: earned, shown: money(earned) },
            { value: spent, shown: money(spent) },
          ],
        };
      },
    );
    const series = [
      { name: t("overview.income"), color: "var(--chart-1)" },
      { name: t("overview.spending"), color: "var(--chart-2)" },
    ];
    return (
      <ChartFrame
        title={t("report.chart.flows")}
        legend={series.map((entry) => ({ ...entry, mark: "bar" as const }))}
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
            const period = groups.find((candidate) => candidate.key === group.key);
            return (
              <Link
                key={group.key}
                {...attributes}
                to="/reports/$report"
                params={{ report: "income-statement" }}
                search={{ from: period?.from, to: period?.to }}
              />
            );
          }}
        />
      </ChartFrame>
    );
  }

  const ranked = largest(view);
  const column = shown[0]?.column;
  const items: (RankedItem & { row: ReportRow })[] = ranked
    .slice(0, MOST_RANKED)
    .map(({ row, value }) => ({
      key: row.account?.id ?? row.key,
      name: rowName(t, view, row),
      value,
      shown: money(value),
      row,
    }));
  const rest = ranked.slice(MOST_RANKED);
  let restItem: RankedItem | undefined;
  if (rest.length > 0) {
    const sum = rest.reduce(
      (all, entry) => all + (toMinor(entry.value, view.currency.scale) ?? 0n),
      0n,
    );
    const value = canonical(sum, view.currency.scale);
    restItem = {
      key: "rest",
      name: t("overview.categories.rest", { count: rest.length }),
      value,
      shown: money(value),
    };
  }
  const title =
    view.measure === "balance"
      ? t("report.chart.largestAssets")
      : t("report.chart.largestSpending");
  return (
    <ChartFrame title={title} note={column ? columnHead(t, view, column, locale) : undefined}>
      <RankedBars
        label={title}
        items={items}
        {...(restItem ? { rest: restItem } : {})}
        renderLink={(item, inside) => {
          const row = items.find((candidate) => candidate.key === item.key)?.row;
          const target = row && column ? targetOf(view, row, column) : null;
          return target ? (
            targetLink(target, "ranked-row", inside)
          ) : (
            <span className="ranked-row">{inside}</span>
          );
        }}
      />
    </ChartFrame>
  );
}
