// The frame around every screen of an open book: the ink bar with the app's name, its
// sections and the actions that apply everywhere, and beneath it the section itself.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, Outlet, useRouterState } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { Icon } from "../components/Icon";
import type { EnteredSchedules, ImportReport } from "../engine";
import { readerLocale } from "../format/amount";
import { today } from "../format/entry";
import { useT } from "../i18n";
import { invoiceWords } from "../screens/schedules/draft";
import { ImportReportDrawer } from "../screens/welcome/ImportReportDrawer";
import { keys, useEngine, useProblems } from "./context";
import { UndoRedo } from "./UndoRedo";

/**
 * When a book opens, the dates of schedules entered without asking that have fallen due are
 * entered, in one step, and said, with a way to undo them while that is still the latest. A
 * schedule that makes invoices issues each, or leaves it as a draft to look over.
 */
function DueOnOpen() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const book = useQuery({ queryKey: keys.bookInfo, queryFn: () => engine.book() });
  const bookId = book.data?.id;
  const dueNow = book.data?.dueAutomatic ?? 0;
  const done = useRef<string | null>(null);
  const [entered, setEntered] = useState<EnteredSchedules | null>(null);

  // Once for each book opened, and only when its figures say something is due.
  useEffect(() => {
    if (!bookId || done.current === bookId) {
      return;
    }
    done.current = bookId;
    if (dueNow === 0) {
      return;
    }
    engine
      .dispatch({ type: "enterDueSchedules", today: today() })
      .then(async (outcome) => {
        const result = outcome.result;
        if (result.type === "dueSchedulesEntered" && result.count > 0) {
          await queryClient.invalidateQueries({ queryKey: keys.book });
          setEntered({ count: result.count, invoices: result.invoices, drafts: result.drafts });
        }
      })
      .catch(problems.report);
  }, [bookId, dueNow, engine, queryClient, problems.report]);

  if (entered === null) {
    return null;
  }
  const latest = book.data?.undo.undo?.command === "schedule.enter_due";
  const transactions = entered.count - entered.invoices - entered.drafts;
  const words = [
    ...(transactions > 0 ? [t("schedules.enteredOnOpen", { count: transactions })] : []),
    ...invoiceWords(t, entered),
  ];
  return (
    <div className="banner banner-positive shell-banner" role="status">
      <Icon name="repeat" />
      <span>{words.join(". ")}</span>
      {latest && (
        <button
          type="button"
          className="btn"
          onClick={async () => {
            await engine.dispatch({ type: "undo" });
            await queryClient.invalidateQueries({ queryKey: keys.book });
            setEntered(null);
          }}
        >
          {t("schedules.undo", { count: entered.count })}
        </button>
      )}
      <button type="button" className="btn btn-ghost" onClick={() => setEntered(null)}>
        {t("schedules.close")}
      </button>
    </div>
  );
}

export function Shell() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const path = useRouterState({ select: (state) => state.location.pathname });

  const book = useQuery({ queryKey: keys.bookInfo, queryFn: () => engine.book() });
  // Left by an import, to be shown once the book it made is open.
  const report = useQuery<ImportReport | null>({
    queryKey: keys.importReport,
    queryFn: () => null,
    enabled: false,
    initialData: null,
  });

  const close = useMutation({
    mutationFn: () => engine.closeBook(),
    onSuccess: (session) => {
      queryClient.setQueryData(keys.session, session);
      queryClient.removeQueries({ queryKey: keys.book });
    },
    onError: problems.report,
  });

  // An account's register is part of the accounts section.
  const inOverview = path === "/";
  const inAccounts = path === "/accounts" || path.startsWith("/account/");
  const inInvestments = path === "/investments" || path.startsWith("/investments/");
  const inBusiness = path === "/business" || path.startsWith("/business/");
  const inInbox = path === "/inbox" || path.startsWith("/inbox/");
  const inDocuments = path === "/documents" || path.startsWith("/documents/");
  const inReports = path === "/reports" || path.startsWith("/reports/");
  const waiting = book.data?.waitingLines ?? 0;
  const due = book.data?.dueSchedules ?? 0;
  const toReview = book.data?.documentsToReview ?? 0;

  return (
    <div className="app">
      <header className="topbar">
        <strong className="topbar-name">{t("app.name")}</strong>
        <nav className="topbar-sections" aria-label={t("nav.sections")}>
          <Link
            to="/"
            className="topbar-section"
            activeOptions={{ exact: true }}
            aria-current={inOverview ? "page" : undefined}
          >
            {t("nav.overview")}
          </Link>
          <Link
            to="/accounts"
            className="topbar-section"
            aria-current={inAccounts ? "page" : undefined}
          >
            {t("nav.accounts")}
          </Link>
          <Link
            to="/investments"
            className="topbar-section"
            aria-current={inInvestments ? "page" : undefined}
          >
            {t("nav.investments")}
          </Link>
          <Link
            to="/business"
            className="topbar-section"
            aria-current={inBusiness ? "page" : undefined}
          >
            {t("nav.business")}
          </Link>
          <Link to="/inbox" className="topbar-section" aria-current={inInbox ? "page" : undefined}>
            {t("nav.inbox")}
            {waiting > 0 && (
              <span className="topbar-count">
                <span aria-hidden="true">{waiting.toLocaleString(readerLocale())}</span>
                <span className="sr-only">{t("nav.inbox.waiting", { count: waiting })}</span>
              </span>
            )}
          </Link>
          <Link
            to="/documents"
            className="topbar-section"
            aria-current={inDocuments ? "page" : undefined}
          >
            {t("nav.documents")}
            {toReview > 0 && (
              <span className="topbar-count">
                <span aria-hidden="true">{toReview.toLocaleString(readerLocale())}</span>
                <span className="sr-only">{t("nav.documents.toReview", { count: toReview })}</span>
              </span>
            )}
          </Link>
          <Link to="/schedules" className="topbar-section">
            {t("nav.schedules")}
            {due > 0 && (
              <span className="topbar-count">
                <span aria-hidden="true">{due.toLocaleString(readerLocale())}</span>
                <span className="sr-only">{t("nav.schedules.due", { count: due })}</span>
              </span>
            )}
          </Link>
          <Link to="/budgets" className="topbar-section">
            {t("nav.budgets")}
          </Link>
          <Link
            to="/reports"
            className="topbar-section"
            aria-current={inReports ? "page" : undefined}
          >
            {t("nav.reports")}
          </Link>
          <Link to="/history" className="topbar-section">
            {t("nav.history")}
          </Link>
        </nav>
        <span className="topbar-grow" />
        <UndoRedo state={book.data?.undo ?? null} />
        {engine.canChooseBook && (
          <button
            type="button"
            className="bar-button"
            disabled={close.isPending}
            onClick={() => close.mutate()}
          >
            {t("book.close")}
          </button>
        )}
      </header>
      <DueOnOpen />
      <div className="shell">
        <Outlet />
      </div>
      <ImportReportDrawer
        report={report.data}
        onClose={() => queryClient.setQueryData(keys.importReport, null)}
      />
    </div>
  );
}
