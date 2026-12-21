// Every report there is, as a list to open, and the day the book's financial year starts on,
// which every report's "this year" and "last year" follow.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type FormEvent, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { readerLocale } from "../../format/amount";
import { describeError, type Translate, useT } from "../../i18n";
import { isMessageId } from "../../i18n/en";
import { useAnnouncement } from "../inbox/InboxFrame";
import { BUSINESS_REPORTS, businessAbout, businessTitle, isBusinessReport } from "./business";
import {
  INVESTMENT_REPORTS,
  investmentAbout,
  investmentTitle,
  isInvestmentReport,
} from "./investment";

/** A month and day, MM-DD, in the reader's words: 1 January. */
export function yearStartWords(yearStart: string, locale: string): string {
  const [month = 1, day = 1] = yearStart.split("-").map(Number);
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "long", timeZone: "UTC" }).format(
    new Date(Date.UTC(2001, month - 1, day)),
  );
}

export function reportTitle(t: Translate, report: string): string {
  const id = `report.${report}.title`;
  return isMessageId(id) ? t(id) : report;
}

export function ReportsScreen() {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const reports = useQuery({ queryKey: keys.reports, queryFn: () => engine.reports() });
  const [announcement, announce] = useAnnouncement();
  const [changing, setChanging] = useState(false);
  const view = reports.data;

  return (
    <main className="main">
      <div className="page reports-page">
        <ProblemBanner />
        <div className="page-head">
          <div>
            <h1>{t("reports.title")}</h1>
            <p>{t("reports.subtitle")}</p>
          </div>
        </div>
        <p className="register-note" role="status">
          {announcement}
        </p>

        {reports.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, reports.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <div className="control-strip reports-year">
              <span>
                {t("reports.yearStart", { date: yearStartWords(view.yearStart, locale) })}
              </span>
              <button type="button" className="btn" onClick={() => setChanging(true)}>
                <Icon name="edit" />
                {t("reports.yearStart.change")}
              </button>
            </div>

            <section aria-labelledby="reports-statements">
              <h2 id="reports-statements">{t("reports.statements")}</h2>
              <ul className="report-list">
                {view.statements
                  .filter((statement) => statement.group === "statements")
                  .map((statement) => (
                    <StatementLink key={statement.id} id={statement.id} />
                  ))}
              </ul>
            </section>

            <section aria-labelledby="reports-tax">
              <h2 id="reports-tax">{t("reports.tax")}</h2>
              <ul className="report-list">
                <li>
                  <Link to="/reports/reconciliation" className="report-link">
                    <span className="report-link-title">{t("reconciliation.title")}</span>
                    <span className="report-link-about">{t("reconciliation.about")}</span>
                    <Icon name="chevron" />
                  </Link>
                </li>
                {view.statements
                  .filter((statement) => statement.group === "tax")
                  .map((statement) => (
                    <StatementLink key={statement.id} id={statement.id} />
                  ))}
              </ul>
            </section>

            <section aria-labelledby="reports-investments">
              <h2 id="reports-investments">{t("reports.investments")}</h2>
              <ul className="report-list">
                {INVESTMENT_REPORTS.map((report) => (
                  <li key={report}>
                    <Link
                      to="/reports/investments/$report"
                      params={{ report }}
                      className="report-link"
                    >
                      <span className="report-link-title">{investmentTitle(t, report)}</span>
                      <span className="report-link-about">{investmentAbout(t, report)}</span>
                      <Icon name="chevron" />
                    </Link>
                  </li>
                ))}
              </ul>
            </section>

            <section aria-labelledby="reports-business">
              <h2 id="reports-business">{t("reports.business")}</h2>
              <ul className="report-list">
                {BUSINESS_REPORTS.map((report) => (
                  <li key={report}>
                    <Link
                      to="/reports/business/$report"
                      params={{ report }}
                      className="report-link"
                    >
                      <span className="report-link-title">{businessTitle(t, report)}</span>
                      <span className="report-link-about">{businessAbout(t, report)}</span>
                      <Icon name="chevron" />
                    </Link>
                  </li>
                ))}
              </ul>
            </section>

            <section aria-labelledby="reports-explore">
              <h2 id="reports-explore">{t("reports.explore")}</h2>
              <ul className="report-list">
                <li>
                  <Link to="/reports/explore" className="report-link">
                    <span className="report-link-title">{t("explore.title")}</span>
                    <span className="report-link-about">{t("explore.about")}</span>
                    <Icon name="chevron" />
                  </Link>
                </li>
              </ul>
            </section>

            <section aria-labelledby="reports-saved">
              <h2 id="reports-saved">{t("reports.saved")}</h2>
              {view.saved.length === 0 ? (
                <p className="muted">{t("reports.saved.none")}</p>
              ) : (
                <ul className="report-list">
                  {view.saved.map((saved) => (
                    <li key={saved.id}>
                      <Link
                        to="/reports/saved/$id"
                        params={{ id: saved.id }}
                        className="report-link"
                      >
                        <span className="report-link-title">{saved.name}</span>
                        <span className="report-link-about">
                          {[
                            saved.kind === "statement" && saved.report
                              ? reportTitle(t, saved.report)
                              : saved.kind === "investment" &&
                                  saved.report &&
                                  isInvestmentReport(saved.report)
                                ? investmentTitle(t, saved.report)
                                : saved.kind === "business" &&
                                    saved.report &&
                                    isBusinessReport(saved.report)
                                  ? businessTitle(t, saved.report)
                                  : t("explore.title"),
                            saved.notes,
                          ]
                            .filter((part) => part !== "")
                            .join(" · ")}
                        </span>
                        <Icon name="chevron" />
                      </Link>
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </>
        )}
      </div>
      <YearStartDrawer
        open={changing}
        yearStart={view?.yearStart ?? "01-01"}
        onClose={() => setChanging(false)}
        onDone={(start) => announce(t("yearStart.saved", { date: yearStartWords(start, locale) }))}
      />
    </main>
  );
}

/** A statement in the list: its name and a line about it. */
function StatementLink(props: { id: string }) {
  const t = useT();
  return (
    <li>
      <Link to="/reports/$report" params={{ report: props.id }} className="report-link">
        <span className="report-link-title">{reportTitle(t, props.id)}</span>
        <span className="report-link-about">{t(`report.${props.id}.about` as never)}</span>
        <Icon name="chevron" />
      </Link>
    </li>
  );
}

function YearStartDrawer(props: {
  open: boolean;
  yearStart: string;
  onClose: () => void;
  onDone: (yearStart: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.open}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer">{props.open && <YearStartForm {...props} />}</Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function YearStartForm(props: {
  yearStart: string;
  onClose: () => void;
  onDone: (yearStart: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const ids = { month: useId(), day: useId(), hint: useId() };
  const [month, setMonth] = useState(props.yearStart.slice(0, 2));
  const [day, setDay] = useState(String(Number(props.yearStart.slice(3, 5))));
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const monthName = new Intl.DateTimeFormat(locale, { month: "long", timeZone: "UTC" });

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    const yearStart = `${month}-${day.trim().padStart(2, "0")}`;
    try {
      await engine.dispatch({ type: "setYearStart", yearStart });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(yearStart);
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("yearStart.title")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("yearStart.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <form id={formId} className="body" onSubmit={save}>
        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
        <div className="field">
          <label htmlFor={ids.month}>{t("yearStart.month")}</label>
          <select
            id={ids.month}
            value={month}
            aria-describedby={ids.hint}
            onChange={(event) => setMonth(event.target.value)}
          >
            {Array.from({ length: 12 }, (_, index) => {
              const value = String(index + 1).padStart(2, "0");
              return (
                <option key={value} value={value}>
                  {monthName.format(new Date(Date.UTC(2001, index, 1)))}
                </option>
              );
            })}
          </select>
        </div>
        <div className="field">
          <label htmlFor={ids.day}>{t("yearStart.day")}</label>
          <input
            type="text"
            id={ids.day}
            inputMode="numeric"
            value={day}
            aria-describedby={ids.hint}
            onChange={(event) => setDay(event.target.value)}
          />
          <span id={ids.hint} className="field-hint">
            {t("yearStart.hint")}
          </span>
        </div>
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy}>
          {t("yearStart.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("yearStart.cancel")}
        </button>
      </footer>
    </>
  );
}
