// The business reports: what is owed by how long it has been due, a contact's statement of
// account, sales and purchases by contact, sales tax by jurisdiction, tax by code, job profit
// and the invoice journal. Each leads with its figures, takes its choices from one strip and
// keeps them in its address, opens what lies behind a row, and can be saved by name or made
// into a PDF, a workbook or a CSV file as the screen shows it.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { ExportMenu } from "../../components/ExportMenu";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { Tile } from "../../components/Tile";
import type {
  AgeingView,
  BusinessReportView,
  ByContactReport,
  ByContactRow,
  CommodityView,
  DatePreset,
  JobProfitReport,
  JobProfitRow,
  JournalReport,
  SalesTaxReport,
  StatementAccount,
  StatementReport,
  TaxByCodeReport,
  TaxByCodeRow,
} from "../../engine";
import { readerLocale } from "../../format/amount";
import { formatDate, today } from "../../format/entry";
import { describeError, type MessageId, type Translate, useT } from "../../i18n";
import { ActiveStatus } from "../business/parts";
import { RemindersDrawer } from "../business/RemindersDrawer";
import {
  AGE_HEADS,
  type BusinessSearch,
  businessDates,
  businessNotes,
  businessQueryOf,
  businessTitle,
  isAgeing,
  isBusinessReport,
  isUntaxed,
  keptBusiness,
  ratesWords,
  sumOf,
  untaxedAddress,
  untaxedWords,
} from "./business";
import { fileName } from "./print";
import { printedBusiness } from "./printBusiness";
import { DateField } from "./ReportScreen";
import { isMissing, SavedActions, useSavedReport } from "./SavedActions";

const route = getRouteApi("/reports/business/$report");

/** The days the ageing can be asked for by name, and the spans the other reports can. */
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

export function BusinessReportScreen() {
  const { report: asked } = route.useParams();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  const report = isBusinessReport(asked) ? asked : "receivables-ageing";
  const query = businessQueryOf(report, search, day);
  const shown = useQuery({
    queryKey: keys.businessReport(JSON.stringify(query)),
    queryFn: () => engine.businessReport(query),
    // Changing a choice keeps the last answer on screen until the next arrives.
    placeholderData: (previous) => (previous?.report === report ? previous : undefined),
  });
  const view = shown.data;
  const savedReport = useSavedReport(search.saved);
  const saved = savedReport.isError && isMissing(savedReport.error) ? undefined : savedReport.data;
  const [message, setMessage] = useState("");
  const [reminding, setReminding] = useState(false);

  // What happened is said once, and shown for a little while.
  useEffect(() => {
    if (message === "") {
      return;
    }
    const timer = setTimeout(() => setMessage(""), 10_000);
    return () => clearTimeout(timer);
  }, [message]);

  /** Changes what the address says, keeping the rest. */
  function change(patch: Partial<BusinessSearch>) {
    void navigate({
      search: (previous) => {
        const next: Record<string, unknown> = { ...previous, ...patch };
        for (const [key, value] of Object.entries(next)) {
          if (value === undefined || value === "") {
            delete next[key];
          }
        }
        return next as BusinessSearch;
      },
    });
  }

  const title = saved?.name ?? businessTitle(t, report);
  const dates = view ? businessDates(t, view, locale) : " ";
  const about =
    view?.contact && report === "contact-statement" ? `${view.contact.name} · ${dates}` : dates;
  const chosen = view !== undefined && view.body.type !== "chooseContact";
  return (
    <main className="main">
      <div className="page report-page business-report">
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
                ? t("report.savedLine", { report: businessTitle(t, report), dates: about })
                : about}
            </p>
          </div>
          {view && chosen && (
            <div className="page-actions">
              {view.body.type === "statement" && (
                <StatementLetter view={view} onDone={setMessage} />
              )}
              {report === "receivables-ageing" && (
                <button type="button" className="btn" onClick={() => setReminding(true)}>
                  <Icon name="letter" />
                  {t("reminders.open")}
                </button>
              )}
              <SavedActions
                definition={{ kind: "business", ...keptBusiness(query) }}
                saved={saved}
                onDone={setMessage}
                onSaved={(id) => change({ saved: id })}
              />
              <ExportMenu
                prepare={async () => ({
                  report: printedBusiness(t, view, locale, day, saved?.name),
                  name: fileName(
                    view.contact && report === "contact-statement"
                      ? `${title} ${view.contact.name}`
                      : title,
                    view.from,
                    view.to,
                  ),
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
            <Controls t={t} locale={locale} view={view} search={search} onChange={change} />
            <Body t={t} locale={locale} view={view} />
            <Notes t={t} locale={locale} view={view} />
          </>
        )}
      </div>
      {report === "receivables-ageing" && (
        <RemindersDrawer open={reminding} onClose={() => setReminding(false)} onSent={setMessage} />
      )}
    </main>
  );
}

function Body(props: { t: Translate; locale: string; view: BusinessReportView }) {
  const { view } = props;
  switch (view.body.type) {
    case "ageing":
      return <AgeingBody {...props} report={view.body} />;
    case "statement":
      return <StatementBody {...props} report={view.body} />;
    case "byContact":
      return <ByContactBody {...props} report={view.body} />;
    case "salesTax":
      return <SalesTaxBody {...props} report={view.body} />;
    case "taxByCode":
      return <TaxByCodeBody {...props} report={view.body} />;
    case "jobProfit":
      return <JobProfitBody {...props} report={view.body} />;
    case "journal":
      return <JournalBody {...props} report={view.body} />;
    default:
      return (
        <div className="card pattern-blocks">
          <div className="empty">
            <h3>{props.t("businessReport.choose.title")}</h3>
            <p>{props.t("businessReport.choose.body")}</p>
          </div>
        </div>
      );
  }
}

// ---------------------------------------------------------------------------------------
// The one strip of choices
// ---------------------------------------------------------------------------------------

function Controls(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  search: BusinessSearch;
  onChange: (patch: Partial<BusinessSearch>) => void;
}) {
  const { t, view, search, locale } = props;
  const engine = useEngine();
  const ids = { dates: useId(), basis: useId(), sort: useId(), contact: useId(), side: useId() };
  const strip = useRef<HTMLDivElement>(null);
  const report = view.report;
  const asOf = isAgeing(report);
  const byContact = report === "sales-by-customer" || report === "purchases-by-supplier";
  const statement = report === "contact-statement";
  const journal = report === "invoice-journal";
  // Every contact, those no longer active too: a statement may be of one who has left.
  const contacts = useQuery({
    queryKey: keys.contacts("", "", true),
    queryFn: () => engine.contacts({ search: "", inactive: true }),
    enabled: statement || journal,
  });
  const listed = contacts.data?.contacts ?? [];
  // Job profit, asked for no dates, covers each job's whole life, and says so.
  const whole = report === "job-profit";
  const custom = search.from !== undefined || search.to !== undefined;
  const preset = custom
    ? "custom"
    : (search.preset ?? (asOf ? "today" : whole ? "whole" : "this_year"));
  const presets = asOf ? AS_OF_PRESETS : SPAN_PRESETS;
  const presetWord = (value: DatePreset) =>
    asOf && value !== "today"
      ? t(`report.preset.end_of_${value}` as MessageId)
      : t(`report.preset.${value}` as MessageId);
  const contact = view.contact;
  const bothSides = contact?.customer === true && (contact.supplier || contact.employee);
  const filters: { words: string; clear: Partial<BusinessSearch> }[] = [];
  if (view.taxCode) {
    filters.push({
      words: t("businessReport.filter.taxCode", { code: view.taxCode.code }),
      clear: { taxCode: undefined },
    });
  }
  if (view.jurisdiction) {
    filters.push({
      words: t("businessReport.filter.jurisdiction", { name: view.jurisdiction.name }),
      clear: { jurisdiction: undefined },
    });
  }
  if (view.untaxed) {
    filters.push({ words: untaxedWords(t, view.untaxed), clear: { untaxed: undefined } });
  }
  if (view.noTaxCode) {
    filters.push({
      words: t("businessReport.filter.noTaxCode"),
      clear: { noTaxCode: undefined },
    });
  }
  if (view.job) {
    filters.push({
      words: t("businessReport.filter.job", { name: `${view.job.number} ${view.job.name}` }),
      clear: { job: undefined },
    });
  }

  return (
    <div ref={strip} className="control-strip report-strip">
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
              } else if (value === "whole") {
                props.onChange({ preset: undefined, from: undefined, to: undefined });
              } else {
                props.onChange({ preset: value as DatePreset, from: undefined, to: undefined });
              }
            }}
          >
            {whole && <option value="whole">{t("businessReport.preset.whole")}</option>}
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
      {asOf && (
        <label className="report-control" htmlFor={ids.basis}>
          <span className="label">{t("businessReport.basis")}</span>
          <select
            id={ids.basis}
            value={view.basis}
            onChange={(event) =>
              props.onChange({ issued: event.target.value === "issued" ? 1 : undefined })
            }
          >
            <option value="due">{t("businessReport.basis.due")}</option>
            <option value="issued">{t("businessReport.basis.issued")}</option>
          </select>
        </label>
      )}
      {(asOf || byContact) && (
        <label className="report-control" htmlFor={ids.sort}>
          <span className="label">{t("businessReport.sort")}</span>
          <select
            id={ids.sort}
            value={view.sort}
            onChange={(event) => {
              const value = event.target.value;
              props.onChange({ sort: value === "total" || value === "oldest" ? value : undefined });
            }}
          >
            <option value="name">{t("businessReport.sort.name")}</option>
            <option value="total">{t("businessReport.sort.total")}</option>
            {asOf && <option value="oldest">{t("businessReport.sort.oldest")}</option>}
          </select>
        </label>
      )}
      {(statement || journal) && (
        <label className="report-control" htmlFor={ids.contact}>
          <span className="label">{t("businessReport.contact")}</span>
          <select
            id={ids.contact}
            value={contact?.id ?? ""}
            onChange={(event) =>
              props.onChange({
                contact: event.target.value || undefined,
                // A statement's side follows whoever it is of.
                ...(statement ? { side: undefined } : {}),
              })
            }
          >
            <option value="">
              {t(statement ? "businessReport.contact.choose" : "businessReport.contact.every")}
            </option>
            {contact !== null && !listed.some((known) => known.id === contact.id) && (
              <option value={contact.id}>{contact.name}</option>
            )}
            {listed.map((known) => (
              <option key={known.id} value={known.id}>
                {known.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {statement && bothSides && (
        <label className="report-control" htmlFor={ids.side}>
          <span className="label">{t("businessReport.statementSide")}</span>
          <select
            id={ids.side}
            value={view.side ?? "sales"}
            onChange={(event) =>
              props.onChange({ side: event.target.value === "purchases" ? "purchases" : "sales" })
            }
          >
            <option value="sales">{t("businessReport.statementSide.sales")}</option>
            <option value="purchases">{t("businessReport.statementSide.purchases")}</option>
          </select>
        </label>
      )}
      {journal && (
        <label className="report-control" htmlFor={ids.side}>
          <span className="label">{t("businessReport.side")}</span>
          <select
            id={ids.side}
            value={view.side ?? ""}
            onChange={(event) => {
              const value = event.target.value;
              props.onChange({
                side: value === "sales" || value === "purchases" ? value : undefined,
              });
            }}
          >
            <option value="">{t("businessReport.side.every")}</option>
            <option value="sales">{t("businessReport.side.sales")}</option>
            <option value="purchases">{t("businessReport.side.purchases")}</option>
          </select>
        </label>
      )}
      {filters.map((filter) => (
        <span key={filter.words} className="report-chip">
          {filter.words}
          <button
            type="button"
            className="btn btn-ghost btn-icon"
            aria-label={t("businessReport.filter.remove", { filter: filter.words })}
            onClick={() => {
              props.onChange(filter.clear);
              // The button goes with its choice: the keyboard stays in the strip, on its last
              // control, rather than falling back to the top of the page.
              const controls = strip.current?.querySelectorAll<HTMLElement>("select, input");
              controls?.[controls.length - 1]?.focus();
            }}
          >
            <Icon name="close" />
          </button>
        </span>
      ))}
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

/** Figures in a row, each in its own right-aligned cell. */
function Figures(props: { amounts: readonly (string | null)[]; commodity: CommodityView }) {
  return props.amounts.map((amount, index) => (
    // biome-ignore lint/suspicious/noArrayIndexKey: the columns are fixed.
    <td key={index} className="num">
      <Money amount={amount} commodity={props.commodity} />
    </td>
  ));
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

/** A heading over one currency's part, where the report has more than one. */
function CurrencyHead(props: { t: Translate; currency: CommodityView; shown: boolean }) {
  return props.shown ? (
    <h2 className="business-report-currency">
      {props.t("businessReport.currency", { code: props.currency.code })}
    </h2>
  ) : null;
}

function Heads(props: {
  t: Translate;
  first: MessageId;
  text?: MessageId[];
  figures: MessageId[];
}) {
  const { t } = props;
  return (
    <thead>
      <tr>
        <th scope="col" className="report-head report-account-head">
          {t(props.first)}
        </th>
        {(props.text ?? []).map((head) => (
          <th key={head} scope="col" className="report-head">
            {t(head)}
          </th>
        ))}
        {props.figures.map((head) => (
          <th key={head} scope="col" className="report-head num">
            {t(head)}
          </th>
        ))}
      </tr>
    </thead>
  );
}

// ---------------------------------------------------------------------------------------
// Ageing
// ---------------------------------------------------------------------------------------

function AgeingBody(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  report: AgeingView;
}) {
  const { t, locale, report } = props;
  const groups = report.groups.filter((group) => group.rows.length > 0);
  const first = groups[0];
  if (!first) {
    return (
      <p className="muted">
        {t("businessReport.ageing.none", { date: formatDate(report.on, locale) })}
      </p>
    );
  }
  const due = report.basis === "due";
  const several = groups.length > 1;
  const currency = first.currency;
  const heads: MessageId[] = [
    due ? "businessReport.column.notYetDue" : "businessReport.column.today",
    ...AGE_HEADS,
    "businessReport.column.credit",
    "businessReport.column.total",
  ];
  // What is owed, before any credit is set against it: the credit has a tile of its own, and
  // the Overview counts what is owed the same way.
  const owed = sumOf(first.total.buckets, currency.scale);
  // Overdue is everything past its due day; by issue date, what is over thirty days old.
  const late = sumOf(first.total.buckets.slice(due ? 1 : 2), currency.scale);
  const inCode = several ? t("businessReport.currency", { code: currency.code }) : undefined;
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t(
            report.side === "sales"
              ? "businessReport.tile.owedToYou"
              : "businessReport.tile.youOwe",
          )}
          amount={owed}
          commodity={currency}
          note={inCode}
        />
        <Tile
          label={t(due ? "businessReport.tile.overdue" : "businessReport.tile.over30")}
          amount={late}
          commodity={currency}
          note={inCode}
        />
        <Tile
          label={t(due ? "businessReport.tile.over90due" : "businessReport.tile.over90issued")}
          amount={first.total.buckets[4] ?? "0"}
          commodity={currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.tile.credit")}
          amount={first.total.credit}
          commodity={currency}
          note={inCode ?? t("businessReport.tile.credit.note")}
        />
      </div>
      {groups.map((group) => (
        <section key={group.currency.id} className="business-report-part">
          <CurrencyHead t={t} currency={group.currency} shown={several} />
          <div className="table-scroll">
            <table className="table report-table">
              <caption className="sr-only">{t("businessReport.ageing.caption")}</caption>
              <thead>
                <tr>
                  <th scope="col" className="report-head report-account-head">
                    {t("businessReport.column.contact")}
                  </th>
                  {heads.map((head) => (
                    <th key={head} scope="col" className="report-head num">
                      {t(head)}
                    </th>
                  ))}
                  <th scope="col" className="report-head">
                    {t(
                      due
                        ? "businessReport.column.oldestDue"
                        : "businessReport.column.oldestIssued",
                    )}
                  </th>
                </tr>
              </thead>
              <tbody>
                {group.rows.map((row) => (
                  <tr key={row.contact ?? "none"} className="report-row">
                    <th scope="row" className="report-name">
                      {row.contact === null ? (
                        row.contactName || t("businessReport.noContact")
                      ) : (
                        <Link
                          to="/reports/business/$report"
                          params={{ report: "contact-statement" }}
                          search={{ contact: row.contact, side: report.side, to: report.on }}
                        >
                          {row.contactName}
                        </Link>
                      )}
                    </th>
                    <Figures
                      amounts={[...row.buckets, row.credit, row.total]}
                      commodity={group.currency}
                    />
                    <td className="report-cell">
                      {row.oldest === null ? "" : formatDate(row.oldest, locale)}
                    </td>
                  </tr>
                ))}
                <tr className="report-row total">
                  <th scope="row" className="report-name">
                    {t("report.column.total")}
                  </th>
                  <Figures
                    amounts={[...group.total.buckets, group.total.credit, group.total.total]}
                    commodity={group.currency}
                  />
                  <td className="report-cell" />
                </tr>
              </tbody>
            </table>
          </div>
        </section>
      ))}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// A statement of account
// ---------------------------------------------------------------------------------------

function StatementBody(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  report: StatementReport;
}) {
  const { t, locale, view, report } = props;
  if (report.accounts.length === 0) {
    return (
      <p className="muted">
        {t("businessReport.statement.empty", {
          name: report.contact.name,
          date: formatDate(view.to, locale),
        })}
      </p>
    );
  }
  const several = report.accounts.length > 1;
  return report.accounts.map((account) => (
    <StatementPart
      key={account.account.id}
      t={t}
      locale={locale}
      view={view}
      name={report.contact.name}
      account={account}
      several={several}
    />
  ));
}

function StatementPart(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  name: string;
  account: StatementAccount;
  several: boolean;
}) {
  const { t, locale, view, account } = props;
  const currency = account.currency;
  const from = formatDate(view.from ?? view.to, locale);
  const to = formatDate(view.to, locale);
  const described = account.lines.some((line) => line.description !== "");
  const width = described ? 5 : 4;
  const inCode = props.several ? t("businessReport.currency", { code: currency.code }) : undefined;
  return (
    <section className="business-report-part">
      {props.several && <h2 className="business-report-currency">{account.account.path}</h2>}
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t("businessReport.statement.before", { date: from })}
          amount={account.before}
          commodity={currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.statement.after", { date: to })}
          amount={account.after}
          commodity={currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.tile.overdue")}
          amount={sumOf(account.buckets.slice(1), currency.scale)}
          commodity={currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.tile.credit")}
          amount={account.credit}
          commodity={currency}
          note={inCode ?? t("businessReport.tile.credit.note")}
        />
      </div>
      <div className="table-scroll">
        <table className="table report-table">
          <caption className="sr-only">
            {t("businessReport.statement.caption", { name: props.name })}
          </caption>
          <thead>
            <tr>
              <th scope="col" className="report-head report-account-head">
                {t("businessReport.column.date")}
              </th>
              <th scope="col" className="report-head">
                {t("businessReport.column.what")}
              </th>
              <th scope="col" className="report-head">
                {t("businessReport.column.number")}
              </th>
              {described && (
                <th scope="col" className="report-head">
                  {t("businessReport.column.description")}
                </th>
              )}
              <th scope="col" className="report-head">
                {t("businessReport.column.due")}
              </th>
              <th scope="col" className="report-head num">
                {t("businessReport.column.amount")}
              </th>
              <th scope="col" className="report-head num">
                {t("businessReport.column.balance")}
              </th>
            </tr>
          </thead>
          <tbody>
            <tr className="report-row">
              <th scope="row" colSpan={width + 1} className="report-name">
                {t("businessReport.statement.before", { date: from })}
              </th>
              <td className="num">
                <Money amount={account.before} commodity={currency} />
              </td>
            </tr>
            {account.lines.map((line, index) => (
              // A transaction can come twice, as an invoice and the payment set against it.
              // biome-ignore lint/suspicious/noArrayIndexKey: the lines are fixed in their order.
              <tr key={`${line.transaction}-${index}`} className="report-row">
                <th scope="row" className="report-name report-date">
                  <DayLink accountId={account.account.id} date={line.date} locale={locale} />
                </th>
                <td className="report-cell">{t(`openItem.kind.${line.kind}` as MessageId)}</td>
                <td className="report-cell">
                  {line.invoice === null ? (
                    line.number
                  ) : (
                    <Link to="/business/invoice/$id" params={{ id: line.invoice }}>
                      {line.number}
                    </Link>
                  )}
                </td>
                {described && <td className="report-cell">{line.description}</td>}
                <td className="report-cell">
                  {line.due === null ? "" : formatDate(line.due, locale)}
                </td>
                <td className="num">
                  <Money amount={line.amount} commodity={currency} />
                </td>
                <td className="num">
                  <Money amount={line.balance} commodity={currency} />
                </td>
              </tr>
            ))}
            <tr className="report-row total">
              <th scope="row" colSpan={width + 1} className="report-name">
                {t("businessReport.statement.after", { date: to })}
              </th>
              <td className="num report-cell">
                <Money amount={account.after} commodity={currency} />
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <h3 className="business-report-sub">{t("businessReport.statement.ageing", { date: to })}</h3>
      <div className="table-scroll">
        <table className="table report-table">
          <caption className="sr-only">{t("businessReport.statement.ageing.caption")}</caption>
          <Heads
            t={t}
            first="businessReport.column.amount"
            figures={[
              "businessReport.column.notYetDue",
              ...AGE_HEADS,
              "businessReport.column.credit",
            ]}
          />
          <tbody>
            <tr className="report-row">
              <th scope="row" className="report-name">
                {t("businessReport.statement.after", { date: to })}
              </th>
              <Figures amounts={[...account.buckets, account.credit]} commodity={currency} />
            </tr>
          </tbody>
        </table>
      </div>
    </section>
  );
}

// ---------------------------------------------------------------------------------------
// Sales by customer, purchases by supplier
// ---------------------------------------------------------------------------------------

function ByContactBody(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  report: ByContactReport;
}) {
  const { t, view, report } = props;
  const sales = report.side === "sales";
  const first = report.groups[0];
  if (!first) {
    return (
      <p className="muted">
        {t(
          sales ? "businessReport.byContact.none.sales" : "businessReport.byContact.none.purchases",
        )}
      </p>
    );
  }
  const several = report.groups.length > 1;
  const heads: MessageId[] = [
    "businessReport.column.documents",
    "businessReport.column.net",
    "businessReport.column.tax",
    "businessReport.column.total",
    ...(sales
      ? (["businessReport.column.costsCharged", "businessReport.column.margin"] as const)
      : []),
  ];
  const inCode = several ? t("businessReport.currency", { code: first.currency.code }) : undefined;
  const figures = (row: ByContactRow) => [
    row.net,
    row.tax,
    row.total,
    ...(sales ? [row.costs, row.margin] : []),
  ];
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t("businessReport.column.net")}
          amount={first.total.net}
          commodity={first.currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.column.tax")}
          amount={first.total.tax}
          commodity={first.currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.column.total")}
          amount={first.total.total}
          commodity={first.currency}
          note={inCode}
        />
        {sales && (
          <Tile
            label={t("businessReport.column.margin")}
            amount={first.total.margin ?? "0"}
            commodity={first.currency}
            note={inCode}
          />
        )}
      </div>
      {report.groups.map((group) => (
        <section key={group.currency.id} className="business-report-part">
          <CurrencyHead t={t} currency={group.currency} shown={several} />
          <div className="table-scroll">
            <table className="table report-table">
              <caption className="sr-only">{businessTitle(t, view.report)}</caption>
              <Heads
                t={t}
                first={sales ? "businessReport.column.customer" : "businessReport.column.supplier"}
                figures={heads}
              />
              <tbody>
                {group.rows.map((row) => (
                  <tr key={row.contact?.id ?? "none"} className="report-row">
                    <th scope="row" className="report-name">
                      {row.contact === null ? (
                        t("businessReport.noContact")
                      ) : (
                        <Link
                          to="/reports/business/$report"
                          params={{ report: "invoice-journal" }}
                          search={{
                            contact: row.contact.id,
                            side: report.side,
                            ...(view.from === null ? {} : { from: view.from }),
                            to: view.to,
                          }}
                        >
                          {row.contact.name}
                        </Link>
                      )}
                    </th>
                    <td className="num">{row.documents}</td>
                    <Figures amounts={figures(row)} commodity={group.currency} />
                  </tr>
                ))}
                <tr className="report-row total">
                  <th scope="row" className="report-name">
                    {t("report.column.total")}
                  </th>
                  <td className="num report-cell">{group.total.documents}</td>
                  <Figures amounts={figures(group.total)} commodity={group.currency} />
                </tr>
              </tbody>
            </table>
          </div>
        </section>
      ))}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// Sales tax by jurisdiction
// ---------------------------------------------------------------------------------------

function SalesTaxBody(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  report: SalesTaxReport;
}) {
  const { t, locale, view, report } = props;
  const first = report.groups[0];
  if (!first) {
    return <p className="muted">{t("businessReport.salesTax.none")}</p>;
  }
  const several = report.groups.length > 1;
  const inCode = several ? t("businessReport.currency", { code: first.currency.code }) : undefined;
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t("businessReport.tile.taxable")}
          amount={first.taxable}
          commodity={first.currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.tile.untaxed")}
          amount={first.untaxedTotal}
          commodity={first.currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.tile.tax")}
          amount={first.tax}
          commodity={first.currency}
          note={inCode}
        />
      </div>
      {report.groups.map((group) => (
        <section key={group.currency.id} className="business-report-part">
          <CurrencyHead t={t} currency={group.currency} shown={several} />
          <div className="table-scroll">
            <table className="table report-table">
              <caption className="sr-only">{t("businessReport.salesTax.caption")}</caption>
              <Heads
                t={t}
                first="businessReport.column.jurisdiction"
                text={["businessReport.column.rate"]}
                figures={[
                  "businessReport.column.documents",
                  "businessReport.column.sales",
                  "businessReport.column.tax",
                ]}
              />
              <tbody>
                {group.jurisdictions.length > 0 && (
                  <tr className="report-row">
                    <th scope="rowgroup" colSpan={5} className="report-section-name">
                      {t("businessReport.salesTax.taxed")}
                    </th>
                  </tr>
                )}
                {group.jurisdictions.map((row) => (
                  <tr key={row.rate.id} className="report-row">
                    <th scope="row" className="report-name report-depth-1">
                      <Link
                        to="/reports/business/$report"
                        params={{ report: "invoice-journal" }}
                        search={{
                          jurisdiction: row.rate.id,
                          side: "sales",
                          ...(view.from === null ? {} : { from: view.from }),
                          to: view.to,
                        }}
                      >
                        {row.rate.name}
                      </Link>{" "}
                      <span className="muted">{row.rate.code}</span>
                    </th>
                    <td className="report-cell">{ratesWords(t, row.percents, locale)}</td>
                    <td className="num">{row.documents}</td>
                    <Figures amounts={[row.taxable, row.tax]} commodity={group.currency} />
                  </tr>
                ))}
                <tr className="report-row total">
                  <th scope="row" colSpan={3} className="report-name">
                    {t("businessReport.salesTax.taxable")}
                  </th>
                  <Figures amounts={[group.taxable, group.tax]} commodity={group.currency} />
                </tr>
                {group.untaxed.length > 0 && (
                  <tr className="report-row">
                    <th scope="rowgroup" colSpan={5} className="report-section-name">
                      {t("businessReport.salesTax.untaxed")}
                    </th>
                  </tr>
                )}
                {group.untaxed.map((row) => (
                  <tr key={untaxedAddress(row.reason)} className="report-row">
                    <th scope="row" className="report-name report-depth-1">
                      <Link
                        to="/reports/business/$report"
                        params={{ report: "invoice-journal" }}
                        search={{
                          untaxed: untaxedAddress(row.reason),
                          side: "sales",
                          ...(view.from === null ? {} : { from: view.from }),
                          to: view.to,
                        }}
                      >
                        {untaxedWords(t, row.reason)}
                      </Link>
                    </th>
                    <td className="report-cell" />
                    <td className="num">{row.documents}</td>
                    <Figures amounts={[row.amount, null]} commodity={group.currency} />
                  </tr>
                ))}
                {group.untaxed.length > 0 && (
                  <tr className="report-row total">
                    <th scope="row" colSpan={3} className="report-name">
                      {t("businessReport.salesTax.untaxedTotal")}
                    </th>
                    <Figures amounts={[group.untaxedTotal, null]} commodity={group.currency} />
                  </tr>
                )}
                <tr className="report-row total">
                  <th scope="row" colSpan={3} className="report-name">
                    {t("businessReport.salesTax.all")}
                  </th>
                  <Figures amounts={[group.sales, group.tax]} commodity={group.currency} />
                </tr>
              </tbody>
            </table>
          </div>
        </section>
      ))}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// Tax by code
// ---------------------------------------------------------------------------------------

function TaxByCodeBody(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  report: TaxByCodeReport;
}) {
  const { t, view, report } = props;
  const first = report.groups[0];
  if (!first) {
    return <p className="muted">{t("businessReport.taxByCode.none")}</p>;
  }
  const several = report.groups.length > 1;
  const inCode = several ? t("businessReport.currency", { code: first.currency.code }) : undefined;
  const figures = (row: TaxByCodeRow) => [
    row.salesNet,
    row.salesTax,
    row.purchasesNet,
    row.purchasesTax,
    row.reclaimed,
  ];
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t("businessReport.column.salesTax")}
          amount={first.total.salesTax}
          commodity={first.currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.column.purchasesTax")}
          amount={first.total.purchasesTax}
          commodity={first.currency}
          note={inCode}
        />
        <Tile
          label={t("businessReport.column.reclaimed")}
          amount={first.total.reclaimed}
          commodity={first.currency}
          note={inCode}
        />
      </div>
      {report.groups.map((group) => (
        <section key={group.currency.id} className="business-report-part">
          <CurrencyHead t={t} currency={group.currency} shown={several} />
          <div className="table-scroll">
            <table className="table report-table">
              <caption className="sr-only">{t("businessReport.taxByCode.caption")}</caption>
              <Heads
                t={t}
                first="businessReport.column.taxCode"
                figures={[
                  "businessReport.column.sales",
                  "businessReport.column.salesTax",
                  "businessReport.column.purchases",
                  "businessReport.column.purchasesTax",
                  "businessReport.column.reclaimed",
                ]}
              />
              <tbody>
                {group.rows.map((row) => (
                  <tr key={row.code?.id ?? "none"} className="report-row">
                    <th scope="row" className="report-name">
                      {row.code === null ? (
                        <Link
                          to="/reports/business/$report"
                          params={{ report: "invoice-journal" }}
                          search={{
                            noTaxCode: 1,
                            ...(view.from === null ? {} : { from: view.from }),
                            to: view.to,
                          }}
                        >
                          {t("businessReport.taxByCode.noCode")}
                        </Link>
                      ) : (
                        <>
                          <Link
                            to="/reports/business/$report"
                            params={{ report: "invoice-journal" }}
                            search={{
                              taxCode: row.code.id,
                              ...(view.from === null ? {} : { from: view.from }),
                              to: view.to,
                            }}
                          >
                            {row.code.code}
                          </Link>{" "}
                          <span className="muted">{row.code.name}</span>
                        </>
                      )}
                    </th>
                    <Figures amounts={figures(row)} commodity={group.currency} />
                  </tr>
                ))}
                <tr className="report-row total">
                  <th scope="row" className="report-name">
                    {t("report.column.total")}
                  </th>
                  <Figures amounts={figures(group.total)} commodity={group.currency} />
                </tr>
              </tbody>
            </table>
          </div>
        </section>
      ))}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// Job profit
// ---------------------------------------------------------------------------------------

function JobProfitBody(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  report: JobProfitReport;
}) {
  const { t, view, report } = props;
  if (report.rows.length === 0) {
    return <p className="muted">{t("businessReport.jobProfit.none")}</p>;
  }
  const currency = view.currency;
  const figures = (row: JobProfitRow) => [row.income, row.costs, row.margin];
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t("businessReport.column.income")}
          amount={report.total.income}
          commodity={currency}
        />
        <Tile
          label={t("businessReport.column.costs")}
          amount={report.total.costs}
          commodity={currency}
        />
        <Tile
          label={t("businessReport.column.margin")}
          amount={report.total.margin}
          commodity={currency}
        />
      </div>
      <div className="table-scroll">
        <table className="table report-table">
          <caption className="sr-only">{t("businessReport.jobProfit.caption")}</caption>
          <thead>
            <tr>
              <th scope="col" className="report-head report-account-head">
                {t("businessReport.column.job")}
              </th>
              <th scope="col" className="report-head">
                {t("businessReport.column.contact")}
              </th>
              <th scope="col" className="report-head num">
                {t("businessReport.column.income")}
              </th>
              <th scope="col" className="report-head num">
                {t("businessReport.column.costs")}
              </th>
              <th scope="col" className="report-head num">
                {t("businessReport.column.margin")}
              </th>
              <th scope="col" className="report-head">
                {t("jobs.column.status")}
              </th>
            </tr>
          </thead>
          <tbody>
            {report.rows.map((row) => (
              <tr key={row.job?.id ?? "none"} className="report-row">
                <th scope="row" className="report-name">
                  {row.job === null ? null : (
                    <>
                      <Link to="/business/job/$id" params={{ id: row.job.id }}>
                        {row.job.name}
                      </Link>{" "}
                      <span className="muted">{row.job.number}</span>
                    </>
                  )}
                </th>
                <td className="report-cell">
                  {row.contact === null ? null : (
                    <Link to="/business/contact/$id" params={{ id: row.contact.id }}>
                      {row.contact.name}
                    </Link>
                  )}
                </td>
                <Figures amounts={figures(row)} commodity={currency} />
                <td className="report-cell">
                  <ActiveStatus
                    active={row.open}
                    activeWords={t("jobs.status.open")}
                    inactiveWords={t("jobs.status.closed")}
                  />
                </td>
              </tr>
            ))}
            <tr className="report-row total">
              <th scope="row" colSpan={2} className="report-name">
                {t("report.column.total")}
              </th>
              <Figures amounts={figures(report.total)} commodity={currency} />
              <td className="report-cell" />
            </tr>
          </tbody>
        </table>
      </div>
    </>
  );
}

// ---------------------------------------------------------------------------------------
// The invoice journal
// ---------------------------------------------------------------------------------------

function JournalBody(props: {
  t: Translate;
  locale: string;
  view: BusinessReportView;
  report: JournalReport;
}) {
  const { t, locale, report } = props;
  const first = report.groups[0];
  if (!first) {
    return <p className="muted">{t("businessReport.journal.none")}</p>;
  }
  const several = report.groups.length > 1;
  const byTax = report.byTax;
  // Narrowed to one contact, the journal leaves their name out of each row: the control strip
  // says whose documents these are.
  const named = props.view.contact === null;
  // Opened from what was not taxed, each document shows that part of it, and there is no tax.
  const untaxed = isUntaxed(props.view);
  const taxed = untaxed ? "businessReport.column.untaxed" : "businessReport.column.taxed";
  const inCode = several ? t("businessReport.currency", { code: first.currency.code }) : undefined;
  const heads: MessageId[] = byTax
    ? [
        taxed,
        ...(untaxed ? [] : (["businessReport.column.tax"] as const)),
        "businessReport.column.documentTotal",
      ]
    : [
        "businessReport.column.net",
        "businessReport.column.tax",
        "businessReport.column.total",
        "businessReport.column.settled",
        "businessReport.column.open",
      ];
  const figures = (row: {
    net: string;
    tax: string;
    total: string;
    settled: string;
    open: string;
  }) =>
    byTax
      ? [row.net, ...(untaxed ? [] : [row.tax]), row.total]
      : [row.net, row.tax, row.total, row.settled, row.open];
  return (
    <>
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t(byTax ? taxed : "businessReport.column.net")}
          amount={first.total.net}
          commodity={first.currency}
          note={inCode}
        />
        {!untaxed && (
          <Tile
            label={t("businessReport.column.tax")}
            amount={first.total.tax}
            commodity={first.currency}
            note={inCode}
          />
        )}
        {!byTax && (
          <Tile
            label={t("businessReport.column.open")}
            amount={first.total.open}
            commodity={first.currency}
            note={inCode}
          />
        )}
      </div>
      {report.groups.map((group) => (
        <section key={group.currency.id} className="business-report-part">
          <CurrencyHead t={t} currency={group.currency} shown={several} />
          <div className="table-scroll">
            <table className="table report-table">
              <caption className="sr-only">{t("businessReport.journal.caption")}</caption>
              <Heads
                t={t}
                first={byTax ? "businessReport.column.taxPoint" : "businessReport.column.date"}
                text={[
                  "businessReport.column.number",
                  "businessReport.column.what",
                  ...(named ? (["businessReport.column.contact"] as const) : []),
                ]}
                figures={heads}
              />
              <tbody>
                {group.rows.map((row) => (
                  <tr key={row.invoice.id} className="report-row">
                    <th scope="row" className="report-name report-date">
                      {formatDate(byTax ? row.taxPoint : row.invoice.date, locale)}
                    </th>
                    <td className="report-cell">
                      <Link to="/business/invoice/$id" params={{ id: row.invoice.id }}>
                        {row.invoice.number}
                      </Link>
                    </td>
                    <td className="report-cell">
                      {t(`invoice.kind.${row.invoice.kind}` as MessageId)}
                    </td>
                    {named && (
                      <td className="report-cell">
                        <Link to="/business/contact/$id" params={{ id: row.contact.id }}>
                          {row.contact.name}
                        </Link>
                      </td>
                    )}
                    <Figures amounts={figures(row)} commodity={group.currency} />
                  </tr>
                ))}
                <tr className="report-row total">
                  <th scope="row" colSpan={named ? 4 : 3} className="report-name">
                    {t("businessReport.journal.total", { count: group.total.documents })}
                  </th>
                  <Figures amounts={figures(group.total)} commodity={group.currency} />
                </tr>
              </tbody>
            </table>
          </div>
        </section>
      ))}
    </>
  );
}

// ---------------------------------------------------------------------------------------
// Notes
// ---------------------------------------------------------------------------------------

function Notes(props: { t: Translate; locale: string; view: BusinessReportView }) {
  const notes: ReactNode[] = businessNotes(props.t, props.view, props.locale);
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

// ---------------------------------------------------------------------------------------
// The statement as a letter
// ---------------------------------------------------------------------------------------

function StatementLetter(props: { view: BusinessReportView; onDone: (message: string) => void }) {
  const { view } = props;
  const engine = useEngine();
  const problems = useProblems();
  const t = useT();
  const [busy, setBusy] = useState(false);

  async function save() {
    if (view.contact === null) {
      return;
    }
    setBusy(true);
    try {
      const place = await engine.saveStatementLetter(
        {
          contact: view.contact.id,
          ...(view.side === null ? {} : { side: view.side }),
          ...(view.from === null ? {} : { from: view.from }),
          to: view.to,
          today: view.today,
        },
        t("invoiceFile.pdf"),
      );
      if (place !== null) {
        props.onDone(t("businessReport.statement.letter.saved", { place }));
      }
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <button type="button" className="btn" disabled={busy} onClick={() => void save()}>
      <Icon name="letter" />
      {t("businessReport.statement.letter")}
    </button>
  );
}
