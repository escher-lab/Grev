// The frame around every screen of an open book: the ink bar with the app's name, its
// sections and the actions that apply everywhere, and beneath it the section itself.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, Outlet, useRouterState } from "@tanstack/react-router";
import type { ImportReport } from "../engine";
import { readerLocale } from "../format/amount";
import { useT } from "../i18n";
import { ImportReportDrawer } from "../screens/welcome/ImportReportDrawer";
import { keys, useEngine, useProblems } from "./context";
import { UndoRedo } from "./UndoRedo";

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
  const inAccounts = path === "/" || path.startsWith("/account/");
  const inInbox = path === "/inbox" || path.startsWith("/inbox/");
  const waiting = book.data?.waitingLines ?? 0;

  return (
    <div className="app">
      <header className="topbar">
        <strong className="topbar-name">{t("app.name")}</strong>
        <nav className="topbar-sections" aria-label={t("nav.sections")}>
          <Link
            to="/"
            className="topbar-section"
            activeOptions={{ exact: true }}
            aria-current={inAccounts ? "page" : undefined}
          >
            {t("nav.accounts")}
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
