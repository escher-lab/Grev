// An investment report as a file shows it: the screen's own words, each figure as the screen
// writes it for the reader's locale, and as the book keeps it, for a spreadsheet.

import type {
  CommodityView,
  CostBasisReport,
  GainsPart,
  GainsReport,
  GainsRow,
  InvestmentReportView,
  LotSale,
  LotsReport,
  PerformanceLine,
  PerformanceReport,
  PortfolioFigures,
  PortfolioReport,
  PriceHistoryReport,
  PrintedCell,
  PrintedColumn,
  PrintedReport,
  PrintedRow,
  PrintedRowStyle,
} from "../../engine";
import { formatDecimal } from "../../format/amount";
import { formatDate } from "../../format/entry";
import type { MessageId, Translate } from "../../i18n";
import { percentText } from "../investments/HoldingsScreen";
import { sourceWords } from "../investments/InvestmentsHead";
import { tradeWord } from "../investments/TradeDrawer";
import { investmentTitle } from "./investment";
import { figureCell, paperFor, text } from "./print";

/** A figure that has no currency's places: shares, a price, a cost a share. */
function decimal(
  value: string | null | undefined,
  locale: string,
  unit: string | null,
): PrintedCell {
  if (value === null || value === undefined) {
    return text("");
  }
  const shown = formatDecimal(value, locale);
  return {
    text: unit ? `${shown.text} ${unit}` : shown.text,
    negative: shown.negative,
    amount: { value, places: value.split(".")[1]?.length ?? 0, unit },
    date: null,
  };
}

function money(
  value: string | null | undefined,
  commodity: CommodityView,
  locale: string,
  report: CommodityView,
): PrintedCell {
  if (value === null || value === undefined) {
    return text("");
  }
  return figureCell(value, commodity, locale, commodity.id !== report.id ? commodity.code : null);
}

function percent(t: Translate, value: string | null | undefined, locale: string): PrintedCell {
  if (value === null || value === undefined) {
    return text("");
  }
  return {
    text: percentText(t, value, locale),
    negative: value.startsWith("-"),
    amount: { value, places: 1, unit: "%" },
    date: null,
  };
}

function day(date: string, locale: string): PrintedCell {
  return { text: formatDate(date, locale), negative: false, amount: null, date };
}

function row(style: PrintedRowStyle, depth: number, cells: PrintedCell[]): PrintedRow {
  return { style, depth, account: null, cells };
}

function section(words: string, width: number): PrintedRow {
  return row("section", 0, [text(words), ...Array.from({ length: width - 1 }, () => text(""))]);
}

function textColumns(t: Translate, heads: MessageId[]): PrintedColumn[] {
  return heads.map((head) => ({ head: t(head), group: null, kind: "text" }));
}

function figureColumns(t: Translate, heads: MessageId[]): PrintedColumn[] {
  return heads.map((head) => ({ head: t(head), group: null, kind: "figure" }));
}

/** What a line of the realized gains sold: so many shares, or cash for part of them. */
export function gainsWords(t: Translate, row: GainsRow, locale: string): string {
  if (/^0*\.?0*$/.test(row.shares)) {
    return t("investmentReport.gains.cash", {
      code: row.security.code,
      name: row.security.name,
    });
  }
  return t("investmentReport.gains.shares", {
    shares: formatDecimal(row.shares, locale).text,
    code: row.security.code,
    name: row.security.name,
  });
}

/** An investment report as a file shows it, made on `day`. */
export function printedInvestment(
  t: Translate,
  view: InvestmentReportView,
  locale: string,
  made: string,
  name?: string,
): PrintedReport {
  const lines: string[] = [];
  if (name !== undefined) {
    lines.push(investmentTitle(t, view.report));
  }
  if (view.report === "realized-gains" && view.year !== null && view.from !== null) {
    lines.push(
      t("investmentReport.gains.year", {
        year: view.year,
        dates: `${formatDate(view.from, locale)} – ${formatDate(view.to, locale)}`,
      }),
    );
  } else if (view.from === null) {
    lines.push(t("report.dates.on", { date: formatDate(view.to, locale) }));
  } else {
    lines.push(`${formatDate(view.from, locale)} – ${formatDate(view.to, locale)}`);
  }
  if (view.account) {
    lines.push(view.account.path);
  }
  if (view.security) {
    lines.push(`${view.security.code} · ${view.security.name}`);
  }
  lines.push(t("investmentReport.print.currency", { code: view.currency.code }));
  const notes: string[] = [];
  let columns: PrintedColumn[] = [];
  let rows: PrintedRow[] = [];
  const body = view.body;
  switch (body.type) {
    case "portfolio":
      [columns, rows] = portfolio(t, view, body, locale);
      notes.push(t("investmentReport.note.made"));
      break;
    case "lots":
      [columns, rows] = lots(t, view, body, locale);
      if (view.us) {
        notes.push(t("investmentReport.lots.terms"));
      }
      break;
    case "realizedGains":
      [columns, rows] = gains(t, view, body, locale);
      notes.push(t("investmentReport.note.wash"));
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
      break;
    case "priceHistory":
      [columns, rows] = priceHistory(t, body, locale);
      break;
    case "costBasis":
      [columns, rows] = costBasis(t, body, locale);
      if (body.otherCurrencies) {
        notes.push(t("investmentReport.note.otherCurrencies", { code: body.currency.code }));
      }
      break;
    case "performance":
      [columns, rows] = performance(t, view, body, locale);
      notes.push(t("investmentReport.note.made"));
      break;
    default:
      columns = textColumns(t, ["investmentReport.column.holding"]);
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
    notes.push(t("investmentReport.note.problems", { count: view.problems.length }));
  }
  return {
    title: name ?? investmentTitle(t, view.report),
    lines,
    columns,
    rows,
    notes,
    footer: t("report.print.footer", {
      date: formatDate(made, locale),
      page: "{page}",
      pages: "{pages}",
    }),
    paper: paperFor(locale),
  };
}

function portfolio(
  t: Translate,
  view: InvestmentReportView,
  report: PortfolioReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, ["investmentReport.column.holding"]),
    ...figureColumns(t, [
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
    ]),
  ];
  const currency = view.currency;
  const figures = (shown: PortfolioFigures, commodity: CommodityView): PrintedCell[] => [
    ...[
      shown.value,
      shown.cost,
      shown.unrealized,
      shown.realized,
      shown.income,
      shown.fees,
      shown.moneyIn,
      shown.moneyOut,
      shown.totalReturn,
    ].map((amount) => money(amount, commodity, locale, currency)),
    percent(t, shown.timeWeighted, locale),
    percent(t, shown.moneyWeighted, locale),
  ];
  const rows: PrintedRow[] = [];
  for (const group of report.groups) {
    const name = group.account?.path ?? t("investmentReport.top");
    rows.push(section(name, columns.length));
    for (const holding of group.rows) {
      let words = `${holding.security.code} · ${holding.security.name}`;
      if (holding.priceStatus === "missing") {
        words = `${words} (${t("holdings.price.missing")})`;
      } else if (holding.priceStatus === "old") {
        words = `${words} (${t("holdings.price.old")})`;
      }
      const priced = holding.price;
      rows.push({
        style: "plain",
        depth: 1,
        account: holding.account.path,
        cells: [
          text(words),
          decimal(holding.shares, locale, null),
          decimal(
            priced?.price,
            locale,
            priced && priced.currency.id !== currency.id ? priced.currency.code : null,
          ),
          ...figures(holding.figures, holding.currency ?? currency),
        ],
      });
    }
    if (group.cash !== null) {
      rows.push(
        row("line", 1, [
          text(t("investmentReport.cash")),
          text(""),
          text(""),
          money(group.cash, currency, locale, currency),
          ...Array.from({ length: columns.length - 4 }, () => text("")),
        ]),
      );
    }
    rows.push(
      row("total", 0, [
        text(t("investmentReport.totalOf", { name })),
        text(""),
        text(""),
        ...figures(group.total, currency),
      ]),
    );
  }
  rows.push(
    row("total", 0, [
      text(t("report.column.total")),
      text(""),
      text(""),
      ...figures(report.total, currency),
    ]),
  );
  return [columns, rows];
}

function lots(
  t: Translate,
  view: InvestmentReportView,
  report: LotsReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, ["investmentReport.column.lotOrSale", "investmentReport.column.date"]),
    ...figureColumns(t, [
      "investmentReport.column.shares",
      "investmentReport.column.cost",
      "investmentReport.column.costPerShare",
      "investmentReport.column.proceeds",
      "investmentReport.column.gain",
    ]),
    ...textColumns(t, ["investmentReport.column.term"]),
    ...figureColumns(t, [
      "investmentReport.column.left",
      "investmentReport.column.leftCost",
      "investmentReport.column.value",
      "investmentReport.column.unrealized",
    ]),
    ...textColumns(t, ["investmentReport.column.notes"]),
  ];
  const currency = view.currency;
  const term = (value: "short" | "long" | null) =>
    text(value === null ? "" : t(`investmentReport.term.${value}`));
  const sale = (found: LotSale, words: string): PrintedRow => {
    const said = [
      ...(found.wash
        ? [
            t("investmentReport.wash", {
              amount: formatDecimal(found.wash.disallowed, locale).text,
            }),
          ]
        : []),
      ...found.warnings.map((code) =>
        t(`investmentReport.warning.${code.replace("lots.", "")}` as MessageId),
      ),
    ];
    return row("plain", 1, [
      text(words),
      day(found.date, locale),
      decimal(found.shares, locale, null),
      money(found.cost, found.costCurrency, locale, currency),
      text(""),
      money(found.proceeds, found.currency, locale, currency),
      money(found.gain, found.currency, locale, currency),
      term(found.term),
      text(""),
      text(""),
      text(""),
      text(""),
      text(said.join("; ")),
    ]);
  };
  const rows: PrintedRow[] = [];
  for (const holding of report.holdings) {
    rows.push(
      section(
        [
          holding.account.path,
          holding.security.code,
          t(`settings.method.${holding.method}` as MessageId),
        ].join(" · "),
        columns.length,
      ),
    );
    for (const lot of holding.lots) {
      const notes = [
        ...(lot.cameIn
          ? [t("investmentReport.lot.cameIn", { date: formatDate(lot.cameIn, locale) })]
          : []),
        ...(lot.closed
          ? [t("investmentReport.lot.closed", { date: formatDate(lot.closed, locale) })]
          : []),
      ];
      rows.push(
        row("group", 0, [
          text(t("investmentReport.lot.bought")),
          day(lot.acquired, locale),
          decimal(lot.shares, locale, null),
          money(lot.cost, lot.currency, locale, currency),
          decimal(lot.costPerShare, locale, null),
          money(lot.proceeds, lot.currency, locale, currency),
          money(lot.gain, lot.currency, locale, currency),
          term(lot.term),
          decimal(lot.left, locale, null),
          money(lot.leftCost, lot.currency, locale, currency),
          money(lot.value, lot.currency, locale, currency),
          money(lot.unrealized, lot.currency, locale, currency),
          text(notes.join("; ")),
        ]),
      );
      for (const found of lot.sales) {
        rows.push(sale(found, t("investmentReport.lot.sold")));
      }
    }
    for (const found of holding.unlotted) {
      rows.push(sale(found, t("investmentReport.lot.noLot")));
    }
  }
  return [columns, rows];
}

function gains(
  t: Translate,
  view: InvestmentReportView,
  report: GainsReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, [
      "investmentReport.column.description",
      "investmentReport.column.acquired",
      "investmentReport.column.sold",
    ]),
    ...figureColumns(t, ["investmentReport.column.proceeds", "investmentReport.column.cost"]),
    ...textColumns(t, ["investmentReport.column.code"]),
    ...figureColumns(t, [
      "investmentReport.column.gainOrLoss",
      "investmentReport.column.disallowed",
    ]),
  ];
  const currency = view.currency;
  const rows: PrintedRow[] = [];
  const part = (title: MessageId, totalWords: MessageId, shown: GainsPart) => {
    rows.push(section(t(title), columns.length));
    for (const line of shown.rows) {
      rows.push(
        row("plain", 0, [
          text(gainsWords(t, line, locale)),
          day(line.acquired, locale),
          day(line.sold, locale),
          money(line.proceeds, currency, locale, currency),
          money(line.cost, currency, locale, currency),
          text(line.code ?? ""),
          money(line.gain, currency, locale, currency),
          money(line.disallowed, currency, locale, currency),
        ]),
      );
    }
    rows.push(
      row("total", 0, [
        text(t(totalWords)),
        text(""),
        text(""),
        money(shown.proceeds, currency, locale, currency),
        money(shown.cost, currency, locale, currency),
        text(""),
        money(shown.gain, currency, locale, currency),
        money(shown.disallowed, currency, locale, currency),
      ]),
    );
  };
  part("investmentReport.gains.short", "investmentReport.gains.short.total", report.short);
  part("investmentReport.gains.long", "investmentReport.gains.long.total", report.long);
  return [columns, rows];
}

function priceHistory(
  t: Translate,
  report: PriceHistoryReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, ["investmentReport.column.date"]),
    ...figureColumns(t, ["investmentReport.column.price"]),
    ...textColumns(t, ["investmentReport.column.sourceOrTrade"]),
  ];
  const rows: PrintedRow[] = report.prices.map((price) =>
    row("plain", 0, [
      day(price.date, locale),
      decimal(price.price, locale, null),
      text(sourceWords(t, price.source)),
    ]),
  );
  if (report.trades.length > 0) {
    rows.push(section(t("investmentReport.prices.trades"), columns.length));
    for (const trade of report.trades) {
      const what = trade.kind
        ? tradeWord(t, trade.kind)
        : trade.shares.startsWith("-")
          ? t("investmentReport.out")
          : t("investmentReport.in");
      rows.push(
        row("plain", 0, [
          day(trade.date, locale),
          decimal(
            trade.price,
            locale,
            trade.currency.code !== report.currency.code ? trade.currency.code : null,
          ),
          text(
            `${what} ${formatDecimal(trade.shares.replace("-", ""), locale).text} · ${trade.account.path}`,
          ),
        ]),
      );
    }
  }
  return [columns, rows];
}

function costBasis(
  t: Translate,
  report: CostBasisReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, ["investmentReport.column.date", "investmentReport.column.what"]),
    ...figureColumns(t, [
      "investmentReport.column.sharesIn",
      "investmentReport.column.sharesOut",
      "investmentReport.column.held",
      "investmentReport.column.costAdded",
      "investmentReport.column.costRemoved",
      "investmentReport.column.costHeld",
      "investmentReport.column.costPerShare",
      "investmentReport.column.proceeds",
      "investmentReport.column.gain",
    ]),
  ];
  const currency = report.currency;
  const cost = (value: string | null | undefined) => money(value, currency, locale, currency);
  const rows: PrintedRow[] = [];
  if (report.opening) {
    rows.push(
      row("line", 0, [
        day(report.opening.date, locale),
        text(t("investmentReport.costBasis.opening")),
        text(""),
        text(""),
        decimal(report.opening.held, locale, null),
        text(""),
        text(""),
        cost(report.opening.cost),
        decimal(report.opening.costPerShare, locale, null),
        text(""),
        text(""),
      ]),
    );
  }
  for (const step of report.steps) {
    rows.push(
      row("plain", 0, [
        day(step.date, locale),
        text(step.description || (step.kind ? tradeWord(t, step.kind) : "")),
        decimal(step.sharesIn, locale, null),
        decimal(step.sharesOut, locale, null),
        decimal(step.held, locale, null),
        cost(step.costAdded),
        cost(step.costRemoved),
        cost(step.cost),
        decimal(step.costPerShare, locale, null),
        cost(step.proceeds),
        cost(step.gain),
      ]),
    );
  }
  rows.push(
    row("total", 0, [
      text(t("report.column.total")),
      text(""),
      decimal(report.sharesIn, locale, null),
      decimal(report.sharesOut, locale, null),
      text(""),
      cost(report.costAdded),
      cost(report.costRemoved),
      text(""),
      text(""),
      cost(report.proceeds),
      cost(report.gain),
    ]),
  );
  return [columns, rows];
}

function performance(
  t: Translate,
  view: InvestmentReportView,
  report: PerformanceReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, [
      "investmentReport.column.period",
      "investmentReport.column.from",
      "investmentReport.column.to",
    ]),
    ...figureColumns(t, [
      "investmentReport.column.startValue",
      "investmentReport.column.endValue",
      "investmentReport.column.moneyIn",
      "investmentReport.column.moneyOut",
      "investmentReport.column.income",
      "investmentReport.column.realized",
      "investmentReport.column.made",
      "investmentReport.column.timeWeighted",
      "investmentReport.column.perYear",
      "investmentReport.column.moneyWeighted",
      "investmentReport.column.perYear",
    ]),
  ];
  const currency = view.currency;
  const line = (name: string, shown: PerformanceLine): PrintedRow =>
    row("plain", 0, [
      text(name),
      day(shown.from, locale),
      day(shown.to, locale),
      ...[
        shown.startValue,
        shown.endValue,
        shown.moneyIn,
        shown.moneyOut,
        shown.income,
        shown.realized,
        shown.totalReturn,
      ].map((amount) => money(amount, currency, locale, currency)),
      percent(t, shown.timeWeighted, locale),
      percent(t, shown.timeWeightedPerYear, locale),
      percent(t, shown.moneyWeighted, locale),
      percent(t, shown.moneyWeightedPerYear, locale),
    ]);
  const rows: PrintedRow[] = [
    section(t("investmentReport.performance.periods"), columns.length),
    ...report.periods.map((shown) =>
      line(shown.period ? t(`returns.period.${shown.period}` as MessageId) : "", shown),
    ),
    section(t("investmentReport.performance.years"), columns.length),
    ...report.years.map((shown) => line(yearLabel(shown.from, view.yearStart), shown)),
  ];
  return [columns, rows];
}

/** A year of the performance, by the financial year it is: 2026, or 2025–26. */
export function yearLabel(from: string, yearStart: string): string {
  const year = Number(from.slice(0, 4));
  if (yearStart === "01-01") {
    return String(year);
  }
  const begins = from.slice(5) >= yearStart ? year : year - 1;
  return `${begins}–${String((begins + 1) % 100).padStart(2, "0")}`;
}
