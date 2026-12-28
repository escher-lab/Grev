// A business report as a file shows it: the screen's own words, each figure as the screen
// writes it for the reader's locale, and as the book keeps it, for a spreadsheet.

import type {
  AgeingView,
  BusinessReportView,
  ByContactReport,
  ByContactRow,
  CommodityView,
  JobProfitReport,
  JobProfitRow,
  JournalReport,
  JournalTotals,
  PrintedCell,
  PrintedColumn,
  PrintedReport,
  PrintedRow,
  PrintedRowStyle,
  SalesTaxReport,
  StatementReport,
  TaxByCodeReport,
  TaxByCodeRow,
} from "../../engine";
import { formatDate } from "../../format/entry";
import type { MessageId, Translate } from "../../i18n";
import {
  AGE_HEADS,
  businessDates,
  businessNotes,
  businessTitle,
  isUntaxed,
  ratesWords,
  untaxedWords,
} from "./business";
import { figureCell, paperFor, text } from "./print";

function day(date: string, locale: string): PrintedCell {
  return { text: formatDate(date, locale), negative: false, amount: null, date };
}

function money(value: string | null, commodity: CommodityView, locale: string): PrintedCell {
  return value === null ? text("") : figureCell(value, commodity, locale, null);
}

function count(value: number, locale: string): PrintedCell {
  return {
    text: new Intl.NumberFormat(locale).format(value),
    negative: false,
    amount: { value: String(value), places: 0, unit: null },
    date: null,
  };
}

function row(style: PrintedRowStyle, cells: PrintedCell[]): PrintedRow {
  return { style, depth: 0, account: null, cells };
}

/** A row of words that heads the rows under it, across the whole width. */
function section(words: string, width: number): PrintedRow {
  return row("section", [text(words), ...Array.from({ length: width - 1 }, () => text(""))]);
}

function textColumns(t: Translate, heads: readonly MessageId[]): PrintedColumn[] {
  return heads.map((head) => ({ head: t(head), group: null, kind: "text" }));
}

function figureColumns(t: Translate, heads: readonly MessageId[]): PrintedColumn[] {
  return heads.map((head) => ({ head: t(head), group: null, kind: "figure" }));
}

/** Empty cells, to fill a row out to its width. */
function blanks(how: number): PrintedCell[] {
  return Array.from({ length: how }, () => text(""));
}

/** A business report as a file shows it, made on `made`. */
export function printedBusiness(
  t: Translate,
  view: BusinessReportView,
  locale: string,
  made: string,
  name?: string,
): PrintedReport {
  const lines: string[] = [];
  if (name !== undefined) {
    lines.push(businessTitle(t, view.report));
  }
  lines.push(businessDates(t, view, locale));
  if (view.contact) {
    lines.push(view.contact.name);
  }
  if (view.report === "invoice-journal" && view.side) {
    lines.push(t(`businessReport.side.${view.side}`));
  }
  if (view.taxCode) {
    lines.push(t("businessReport.filter.taxCode", { code: view.taxCode.code }));
  }
  if (view.jurisdiction) {
    lines.push(t("businessReport.filter.jurisdiction", { name: view.jurisdiction.name }));
  }
  if (view.untaxed) {
    lines.push(untaxedWords(t, view.untaxed));
  }
  if (view.noTaxCode) {
    lines.push(t("businessReport.filter.noTaxCode"));
  }
  if (view.job) {
    lines.push(t("businessReport.filter.job", { name: `${view.job.number} ${view.job.name}` }));
  }
  let columns: PrintedColumn[];
  let rows: PrintedRow[] = [];
  let currencies: string[] = [];
  const body = view.body;
  switch (body.type) {
    case "ageing":
      lines.push(
        t(
          body.basis === "due" ? "businessReport.print.daysDue" : "businessReport.print.daysIssued",
        ),
      );
      currencies = body.groups.filter((group) => group.rows.length > 0).map(codeOf);
      [columns, rows] = ageing(t, body, locale);
      break;
    case "statement":
      currencies = body.accounts.map((account) => account.currency.code);
      [columns, rows] = statement(t, view, body, locale);
      break;
    case "byContact":
      currencies = body.groups.map(codeOf);
      [columns, rows] = byContact(t, body, locale);
      break;
    case "salesTax":
      currencies = body.groups.map(codeOf);
      [columns, rows] = salesTax(t, body, locale);
      break;
    case "taxByCode":
      currencies = body.groups.map(codeOf);
      [columns, rows] = taxByCode(t, body, locale);
      break;
    case "jobProfit":
      currencies = [view.currency.code];
      [columns, rows] = jobProfit(t, view, body, locale);
      break;
    case "journal":
      currencies = body.groups.map(codeOf);
      [columns, rows] = journal(t, body, isUntaxed(view), locale);
      break;
    default:
      columns = textColumns(t, ["businessReport.column.contact"]);
  }
  // One currency is said once; several each head their own rows.
  if (currencies.length === 1) {
    lines.push(t("businessReport.currency", { code: currencies[0] ?? "" }));
  }
  return {
    title: name ?? businessTitle(t, view.report),
    lines,
    columns,
    rows,
    notes: [...emptyNote(t, view, locale), ...businessNotes(t, view, locale)],
    footer: t("report.print.footer", {
      date: formatDate(made, locale),
      page: "{page}",
      pages: "{pages}",
    }),
    paper: paperFor(locale),
  };
}

const codeOf = (group: { currency: CommodityView }) => group.currency.code;

/** What the screen says in place of a table that would be empty. */
function emptyNote(t: Translate, view: BusinessReportView, locale: string): string[] {
  const body = view.body;
  switch (body.type) {
    case "ageing":
      return body.groups.every((group) => group.rows.length === 0)
        ? [t("businessReport.ageing.none", { date: formatDate(body.on, locale) })]
        : [];
    case "statement":
      return body.accounts.length === 0
        ? [
            t("businessReport.statement.empty", {
              name: body.contact.name,
              date: formatDate(view.to, locale),
            }),
          ]
        : [];
    case "byContact":
      return body.groups.length === 0
        ? [
            t(
              body.side === "sales"
                ? "businessReport.byContact.none.sales"
                : "businessReport.byContact.none.purchases",
            ),
          ]
        : [];
    case "salesTax":
      return body.groups.length === 0 ? [t("businessReport.salesTax.none")] : [];
    case "taxByCode":
      return body.groups.length === 0 ? [t("businessReport.taxByCode.none")] : [];
    case "jobProfit":
      return body.rows.length === 0 ? [t("businessReport.jobProfit.none")] : [];
    case "journal":
      return body.groups.length === 0 ? [t("businessReport.journal.none")] : [];
    case "chooseContact":
      return [t("businessReport.choose.body")];
    default:
      return [];
  }
}

function ageing(t: Translate, report: AgeingView, locale: string): [PrintedColumn[], PrintedRow[]] {
  const due = report.basis === "due";
  const columns = [
    ...textColumns(t, ["businessReport.column.contact"]),
    ...figureColumns(t, [
      due ? "businessReport.column.notYetDue" : "businessReport.column.today",
      ...AGE_HEADS,
      "businessReport.column.credit",
      "businessReport.column.total",
    ]),
    ...textColumns(t, [
      due ? "businessReport.column.oldestDue" : "businessReport.column.oldestIssued",
    ]),
  ];
  const groups = report.groups.filter((group) => group.rows.length > 0);
  const rows: PrintedRow[] = [];
  for (const group of groups) {
    if (groups.length > 1) {
      rows.push(
        section(t("businessReport.currency", { code: group.currency.code }), columns.length),
      );
    }
    const figures = (amounts: string[]) =>
      amounts.map((amount) => money(amount, group.currency, locale));
    for (const line of group.rows) {
      rows.push(
        row("plain", [
          text(line.contactName || t("businessReport.noContact")),
          ...figures([...line.buckets, line.credit, line.total]),
          line.oldest === null ? text("") : day(line.oldest, locale),
        ]),
      );
    }
    rows.push(
      row("total", [
        text(t("report.column.total")),
        ...figures([...group.total.buckets, group.total.credit, group.total.total]),
        text(""),
      ]),
    );
  }
  return [columns, rows];
}

function statement(
  t: Translate,
  view: BusinessReportView,
  report: StatementReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const described = report.accounts.some((account) =>
    account.lines.some((line) => line.description !== ""),
  );
  const columns = [
    ...textColumns(t, [
      "businessReport.column.date",
      "businessReport.column.what",
      "businessReport.column.number",
      ...(described ? (["businessReport.column.description"] as const) : []),
      "businessReport.column.due",
    ]),
    ...figureColumns(t, ["businessReport.column.amount", "businessReport.column.balance"]),
  ];
  const width = columns.length;
  const from = formatDate(view.from ?? view.to, locale);
  const to = formatDate(view.to, locale);
  const rows: PrintedRow[] = [];
  for (const account of report.accounts) {
    const currency = account.currency;
    if (report.accounts.length > 1) {
      rows.push(section(account.account.path, width));
    }
    rows.push(
      row("plain", [
        text(t("businessReport.statement.before", { date: from })),
        ...blanks(width - 2),
        money(account.before, currency, locale),
      ]),
    );
    for (const line of account.lines) {
      rows.push(
        row("plain", [
          day(line.date, locale),
          text(t(`openItem.kind.${line.kind}` as MessageId)),
          text(line.number),
          ...(described ? [text(line.description)] : []),
          line.due === null ? text("") : day(line.due, locale),
          money(line.amount, currency, locale),
          money(line.balance, currency, locale),
        ]),
      );
    }
    rows.push(
      row("total", [
        text(t("businessReport.statement.after", { date: to })),
        ...blanks(width - 2),
        money(account.after, currency, locale),
      ]),
    );
    // What is owed, by when it fell due: each part on a line of its own.
    rows.push(section(t("businessReport.statement.ageing", { date: to }), width));
    const parts: MessageId[] = [
      "businessReport.column.notYetDue",
      ...AGE_HEADS,
      "businessReport.column.credit",
    ];
    [...account.buckets, account.credit].forEach((amount, index) => {
      rows.push(
        row("plain", [
          text(t(parts[index] ?? "businessReport.column.amount")),
          ...blanks(width - 2),
          money(amount, currency, locale),
        ]),
      );
    });
  }
  return [columns, rows];
}

function byContact(
  t: Translate,
  report: ByContactReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const sales = report.side === "sales";
  const columns = [
    ...textColumns(t, [
      sales ? "businessReport.column.customer" : "businessReport.column.supplier",
    ]),
    ...figureColumns(t, [
      "businessReport.column.documents",
      "businessReport.column.net",
      "businessReport.column.tax",
      "businessReport.column.total",
      ...(sales
        ? (["businessReport.column.costsCharged", "businessReport.column.margin"] as const)
        : []),
    ]),
  ];
  const rows: PrintedRow[] = [];
  for (const group of report.groups) {
    if (report.groups.length > 1) {
      rows.push(
        section(t("businessReport.currency", { code: group.currency.code }), columns.length),
      );
    }
    const cells = (line: ByContactRow) => [
      count(line.documents, locale),
      ...[line.net, line.tax, line.total, ...(sales ? [line.costs, line.margin] : [])].map(
        (amount) => money(amount, group.currency, locale),
      ),
    ];
    for (const line of group.rows) {
      rows.push(
        row("plain", [text(line.contact?.name ?? t("businessReport.noContact")), ...cells(line)]),
      );
    }
    rows.push(row("total", [text(t("report.column.total")), ...cells(group.total)]));
  }
  return [columns, rows];
}

function salesTax(
  t: Translate,
  report: SalesTaxReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, ["businessReport.column.jurisdiction", "businessReport.column.rate"]),
    ...figureColumns(t, [
      "businessReport.column.documents",
      "businessReport.column.sales",
      "businessReport.column.tax",
    ]),
  ];
  const width = columns.length;
  const rows: PrintedRow[] = [];
  for (const group of report.groups) {
    const currency = group.currency;
    if (report.groups.length > 1) {
      rows.push(section(t("businessReport.currency", { code: currency.code }), width));
    }
    if (group.jurisdictions.length > 0) {
      rows.push(section(t("businessReport.salesTax.taxed"), width));
    }
    for (const line of group.jurisdictions) {
      rows.push(
        row("plain", [
          text(`${line.rate.name} · ${line.rate.code}`),
          text(ratesWords(t, line.percents, locale)),
          count(line.documents, locale),
          money(line.taxable, currency, locale),
          money(line.tax, currency, locale),
        ]),
      );
    }
    rows.push(
      row("total", [
        text(t("businessReport.salesTax.taxable")),
        ...blanks(2),
        money(group.taxable, currency, locale),
        money(group.tax, currency, locale),
      ]),
    );
    if (group.untaxed.length > 0) {
      rows.push(section(t("businessReport.salesTax.untaxed"), width));
      for (const line of group.untaxed) {
        rows.push(
          row("plain", [
            text(untaxedWords(t, line.reason)),
            text(""),
            count(line.documents, locale),
            money(line.amount, currency, locale),
            text(""),
          ]),
        );
      }
      rows.push(
        row("total", [
          text(t("businessReport.salesTax.untaxedTotal")),
          ...blanks(2),
          money(group.untaxedTotal, currency, locale),
          text(""),
        ]),
      );
    }
    rows.push(
      row("total", [
        text(t("businessReport.salesTax.all")),
        ...blanks(2),
        money(group.sales, currency, locale),
        money(group.tax, currency, locale),
      ]),
    );
  }
  return [columns, rows];
}

function taxByCode(
  t: Translate,
  report: TaxByCodeReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, ["businessReport.column.taxCode"]),
    ...figureColumns(t, [
      "businessReport.column.sales",
      "businessReport.column.salesTax",
      "businessReport.column.purchases",
      "businessReport.column.purchasesTax",
      "businessReport.column.reclaimed",
    ]),
  ];
  const rows: PrintedRow[] = [];
  for (const group of report.groups) {
    if (report.groups.length > 1) {
      rows.push(
        section(t("businessReport.currency", { code: group.currency.code }), columns.length),
      );
    }
    const cells = (line: TaxByCodeRow) =>
      [line.salesNet, line.salesTax, line.purchasesNet, line.purchasesTax, line.reclaimed].map(
        (amount) => money(amount, group.currency, locale),
      );
    for (const line of group.rows) {
      rows.push(
        row("plain", [
          text(
            line.code === null
              ? t("businessReport.taxByCode.noCode")
              : `${line.code.code} · ${line.code.name}`,
          ),
          ...cells(line),
        ]),
      );
    }
    rows.push(row("total", [text(t("report.column.total")), ...cells(group.total)]));
  }
  return [columns, rows];
}

function jobProfit(
  t: Translate,
  view: BusinessReportView,
  report: JobProfitReport,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const columns = [
    ...textColumns(t, ["businessReport.column.job", "businessReport.column.contact"]),
    ...figureColumns(t, [
      "businessReport.column.income",
      "businessReport.column.costs",
      "businessReport.column.margin",
    ]),
    ...textColumns(t, ["jobs.column.status"]),
  ];
  const currency = view.currency;
  const cells = (line: JobProfitRow) =>
    [line.income, line.costs, line.margin].map((amount) => money(amount, currency, locale));
  const rows = report.rows.map((line) =>
    row("plain", [
      text(line.job === null ? "" : `${line.job.name} · ${line.job.number}`),
      text(line.contact?.name ?? ""),
      ...cells(line),
      text(t(line.open ? "jobs.status.open" : "jobs.status.closed")),
    ]),
  );
  if (report.rows.length > 0) {
    rows.push(
      row("total", [text(t("report.column.total")), text(""), ...cells(report.total), text("")]),
    );
  }
  return [columns, rows];
}

function journal(
  t: Translate,
  report: JournalReport,
  untaxed: boolean,
  locale: string,
): [PrintedColumn[], PrintedRow[]] {
  const byTax = report.byTax;
  const columns = [
    ...textColumns(t, [
      byTax ? "businessReport.column.taxPoint" : "businessReport.column.date",
      "businessReport.column.number",
      "businessReport.column.what",
      "businessReport.column.contact",
    ]),
    ...figureColumns(
      t,
      byTax
        ? [
            untaxed ? "businessReport.column.untaxed" : "businessReport.column.taxed",
            ...(untaxed ? [] : (["businessReport.column.tax"] as const)),
            "businessReport.column.documentTotal",
          ]
        : [
            "businessReport.column.net",
            "businessReport.column.tax",
            "businessReport.column.total",
            "businessReport.column.settled",
            "businessReport.column.open",
          ],
    ),
  ];
  const rows: PrintedRow[] = [];
  for (const group of report.groups) {
    if (report.groups.length > 1) {
      rows.push(
        section(t("businessReport.currency", { code: group.currency.code }), columns.length),
      );
    }
    const cells = (line: Omit<JournalTotals, "documents">) =>
      (byTax
        ? [line.net, ...(untaxed ? [] : [line.tax]), line.total]
        : [line.net, line.tax, line.total, line.settled, line.open]
      ).map((amount) => money(amount, group.currency, locale));
    for (const line of group.rows) {
      rows.push(
        row("plain", [
          day(byTax ? line.taxPoint : line.invoice.date, locale),
          text(line.invoice.number),
          text(t(`invoice.kind.${line.invoice.kind}` as MessageId)),
          text(line.contact.name),
          ...cells(line),
        ]),
      );
    }
    rows.push(
      row("total", [
        text(t("businessReport.journal.total", { count: group.total.documents })),
        ...blanks(3),
        ...cells(group.total),
      ]),
    );
  }
  return [columns, rows];
}
