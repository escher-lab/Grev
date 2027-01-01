// The reconciliation report: one reconciliation of an account set out. What the statement
// covered, line by line; what was not yet on it on its date; and how its balance comes to the
// book's balance then, so a reconciliation can be checked, or shown to someone, long after.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { type ReactNode, useEffect, useId, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { ExportMenu } from "../../components/ExportMenu";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import { Tile } from "../../components/Tile";
import type {
  AccountKind,
  CommodityView,
  ReconciledLine,
  ReconciliationReport,
  ReconciliationReportView,
} from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { dayOf, formatDate, today } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import { fileName, printedReconciliation } from "./print";
import { agrees, type ReconciliationSearch, summaryLines } from "./reconciliation";

const route = getRouteApi("/reports/reconciliation");

export function ReconciliationScreen() {
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const day = today();
  const shown = useQuery({
    queryKey: keys.reconciliationReport(search.account ?? "", search.reconciliation ?? ""),
    queryFn: () =>
      engine.reconciliationReport({
        ...(search.account ? { account: search.account } : {}),
        ...(search.reconciliation ? { reconciliation: search.reconciliation } : {}),
      }),
    placeholderData: (previous) => previous,
  });
  const view = shown.data;
  const [message, setMessage] = useState("");

  // Where a file went is said once, and shown for a little while.
  useEffect(() => {
    if (message === "") {
      return;
    }
    const timer = setTimeout(() => setMessage(""), 10_000);
    return () => clearTimeout(timer);
  }, [message]);

  const account = view?.account ?? null;
  const report = view?.report ?? null;
  return (
    <main className="main">
      <div className="page report-page reconciliation-page">
        <ProblemBanner />
        <p className="report-back">
          <Link to="/reports">
            <Icon name="chevronLeft" size={18} />
            {t("report.back")}
          </Link>
        </p>
        <div className="page-head">
          <div>
            <h1>{t("reconciliation.title")}</h1>
            <p>
              {account && report
                ? t("reconciliation.line", {
                    account: account.path,
                    date: formatDate(report.statementDate, locale),
                  })
                : " "}
            </p>
          </div>
          {view && account && report && (
            <div className="page-actions">
              <ExportMenu
                prepare={async () => ({
                  report: printedReconciliation(t, view, locale, day),
                  name: fileName(
                    t("reconciliation.file", { account: account.path }),
                    null,
                    report.statementDate,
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
        ) : view.accounts.length === 0 ? (
          <div className="card pattern-blocks">
            <div className="empty">
              <h2>{t("reconciliation.none.title")}</h2>
              <p>{t("reconciliation.none.body")}</p>
            </div>
          </div>
        ) : (
          <>
            <Choices
              t={t}
              locale={locale}
              view={view}
              onChange={(next) => void navigate({ search: next })}
            />
            {account && report ? (
              <Report
                t={t}
                locale={locale}
                report={report}
                kind={account.kind}
                commodity={account.commodity}
                accountId={account.id}
              />
            ) : (
              <p className="muted">{t("reconciliation.notReconciled")}</p>
            )}
          </>
        )}
      </div>
    </main>
  );
}

/** Which account, and which of its reconciliations. */
function Choices(props: {
  t: Translate;
  locale: string;
  view: ReconciliationReportView;
  onChange: (search: ReconciliationSearch) => void;
}) {
  const { t, view, locale } = props;
  const ids = { account: useId(), statement: useId() };
  return (
    <div className="control-strip report-strip">
      <label className="report-control" htmlFor={ids.account}>
        <span className="label">{t("reconciliation.account")}</span>
        <select
          id={ids.account}
          value={view.account?.id ?? ""}
          onChange={(event) => props.onChange({ account: event.target.value })}
        >
          {view.accounts.map((account) => (
            <option key={account.id} value={account.id}>
              {account.path}
            </option>
          ))}
        </select>
      </label>
      {view.reconciliations.length > 0 && (
        <label className="report-control" htmlFor={ids.statement}>
          <span className="label">{t("reconciliation.statement")}</span>
          <select
            id={ids.statement}
            value={view.report?.id ?? ""}
            onChange={(event) =>
              props.onChange({
                ...(view.account ? { account: view.account.id } : {}),
                reconciliation: event.target.value,
              })
            }
          >
            {view.reconciliations.map((choice) => (
              <option key={choice.id} value={choice.id}>
                {choice.changed
                  ? t("reconciliation.choice.changed", {
                      date: formatDate(choice.statementDate, locale),
                    })
                  : formatDate(choice.statementDate, locale)}
              </option>
            ))}
          </select>
        </label>
      )}
    </div>
  );
}

function Report(props: {
  t: Translate;
  locale: string;
  report: ReconciliationReport;
  kind: AccountKind;
  commodity: CommodityView;
  accountId: string;
}) {
  const { t, report, locale, commodity } = props;
  const date = formatDate(report.statementDate, locale);
  const difference = formatAmount(report.difference, commodity, { locale }).magnitude;
  return (
    <>
      {report.changed && (
        <div className="banner banner-warning" role="status">
          <Icon name="warning" />
          <span>{t("reconciliation.changed")}</span>
        </div>
      )}
      <div className="tiles tiles-fit report-tiles">
        <Tile
          label={t("reconciliation.tile.statement")}
          amount={report.closing}
          commodity={commodity}
          note={t("reconciliation.tile.on", { date })}
        />
        <Tile
          label={t("reconciliation.tile.book")}
          amount={report.bookBalance}
          commodity={commodity}
          note={t("reconciliation.tile.on", { date })}
        />
        <div className="tile">
          <span className="label">{t("reconciliation.tile.check")}</span>
          <span className="value reconciliation-status">
            {agrees(report) ? (
              <span className="status status-positive">
                <Icon name="check" />
                {t("reconciliation.agree")}
              </span>
            ) : (
              <span className="status status-negative">
                <Icon name="error" />
                {t("reconciliation.differ", { amount: difference })}
              </span>
            )}
          </span>
          <span className="sub">{t("reconciliation.tile.checkNote")}</span>
        </div>
      </div>

      <section aria-labelledby="reconciliation-summary" className="reconciliation-section">
        <h2 id="reconciliation-summary">{t("reconciliation.summary")}</h2>
        <table className="table report-table reconciliation-summary">
          <tbody>
            {summaryLines(t, report, props.kind, locale).map((line) => (
              <tr key={line.words} className={line.balance ? "report-row total" : "report-row"}>
                <th scope="row" className="report-name">
                  {line.words}
                </th>
                <td className="num report-cell">
                  <Figure amount={line.figure} commodity={commodity} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>

      <Lines
        t={t}
        locale={locale}
        title={t("reconciliation.covered", { count: report.covered.length })}
        id="reconciliation-covered"
        lines={report.covered}
        commodity={commodity}
        accountId={props.accountId}
        empty={t("reconciliation.covered.none")}
      />
      <Lines
        t={t}
        locale={locale}
        title={t("reconciliation.outstanding", { date })}
        id="reconciliation-outstanding"
        lines={report.outstanding}
        commodity={commodity}
        accountId={props.accountId}
        empty={t("reconciliation.outstanding.none")}
        later
      />

      <ul className="report-notes">
        {report.document ? (
          <li>
            <Icon name="document" size={18} />
            <span>
              {t("reconciliation.document")}{" "}
              <Link to="/documents/all" search={{ doc: report.document.id }}>
                {report.document.title}
              </Link>
            </span>
          </li>
        ) : (
          report.statementFile && (
            <li>
              <Icon name="file" size={18} />
              {t("reconciliation.file.name", { file: report.statementFile })}
            </li>
          )
        )}
        <li>
          <Icon name="question" size={18} />
          {t("reconciliation.finished", {
            who: report.finishedBy,
            when: formatDate(dayOf(report.finishedAt), locale),
          })}
        </li>
      </ul>
    </>
  );
}

/** A list of lines: each opens its transaction, in the account's register on its day. */
function Lines(props: {
  t: Translate;
  locale: string;
  title: string;
  id: string;
  lines: readonly ReconciledLine[];
  commodity: CommodityView;
  accountId: string;
  empty: string;
  /** Whether to say when each reached the bank. */
  later?: boolean;
}) {
  const { t, locale } = props;
  let body: ReactNode;
  if (props.lines.length === 0) {
    body = <p className="muted">{props.empty}</p>;
  } else {
    body = (
      <TableScroll>
        <table className="table reconciliation-lines">
          <thead>
            <tr>
              <th scope="col">{t("register.column.date")}</th>
              <th scope="col">{t("register.column.description")}</th>
              <th scope="col" className="num">
                {t("reconciliation.amount")}
              </th>
              {props.later && <th scope="col">{t("reconciliation.reached")}</th>}
            </tr>
          </thead>
          <tbody>
            {props.lines.map((line) => (
              <tr key={`${line.transactionId}-${line.amount}`}>
                <td>{formatDate(line.date, locale)}</td>
                <td>
                  <Link
                    to="/account/$accountId"
                    params={{ accountId: props.accountId }}
                    search={{
                      q: `from:${line.date} to:${line.date} amount:${line.amount.replace("-", "")}`,
                    }}
                  >
                    {line.description || t("reconciliation.noDescription")}
                  </Link>
                </td>
                <td className="num">
                  <Figure amount={line.amount} commodity={props.commodity} />
                </td>
                {props.later && (
                  <td>
                    {line.reconciledOn
                      ? t("reconciliation.reachedOn", {
                          date: formatDate(line.reconciledOn, locale),
                        })
                      : t("reconciliation.notReached")}
                  </td>
                )}
              </tr>
            ))}
          </tbody>
        </table>
      </TableScroll>
    );
  }
  return (
    <section aria-labelledby={props.id} className="reconciliation-section">
      <h2 id={props.id}>{props.title}</h2>
      {body}
    </section>
  );
}
