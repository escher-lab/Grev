// The frame around every screen of an open book: the ink bar with the app's name, its
// sections and the actions that apply everywhere, and beneath it the section itself.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Outlet, useRouterState } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { focusIfLost, pageHeading } from "../components/focus";
import { Icon } from "../components/Icon";
import type { EnteredSchedules, ImportReport } from "../engine";
import { today } from "../format/entry";
import { useT } from "../i18n";
import { type Returned, ReturnedDrawer } from "../screens/backups/ReturnedDrawer";
import { invoiceWords } from "../screens/schedules/draft";
import { UpdateBanner } from "../screens/updates/UpdateBanner";
import { ImportReportDrawer } from "../screens/welcome/ImportReportDrawer";
import { keys, useEngine, useProblems } from "./context";
import { MoreMenu } from "./MoreMenu";
import { Sections } from "./Sections";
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

  // Left by going back to a copy, or by bringing a book back from one.
  const returned = useQuery<Returned | null>({
    queryKey: keys.returned,
    queryFn: () => null,
    enabled: false,
    initialData: null,
  });

  return (
    <div className="app">
      <header className="topbar">
        <strong className="topbar-name">{t("app.name")}</strong>
        <Sections book={book.data} />
        <UndoRedo state={book.data?.undo ?? null} />
        <MoreMenu />
      </header>
      <DueOnOpen />
      {/* The settings say all of it themselves. */}
      {path !== "/settings" && <UpdateBanner asks />}
      <div className="shell">
        <Outlet />
      </div>
      <ImportReportDrawer
        report={report.data}
        onClose={() => queryClient.setQueryData(keys.importReport, null)}
      />
      <ReturnedDrawer
        returned={returned.data}
        onClose={() => {
          queryClient.setQueryData(keys.returned, null);
          // What it was asked with was in a drawer, or on a screen, that has gone.
          focusIfLost(pageHeading);
        }}
      />
    </div>
  );
}
