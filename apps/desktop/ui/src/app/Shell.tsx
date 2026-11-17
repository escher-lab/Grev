// The frame around every screen of an open book: the ink bar with the app's name, its
// sections and the actions that apply everywhere, and beneath it the section itself.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, Outlet } from "@tanstack/react-router";
import { useT } from "../i18n";
import { keys, useEngine, useProblems } from "./context";
import { UndoRedo } from "./UndoRedo";

export function Shell() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();

  const book = useQuery({ queryKey: keys.bookInfo, queryFn: () => engine.book() });

  const close = useMutation({
    mutationFn: () => engine.closeBook(),
    onSuccess: (session) => {
      queryClient.setQueryData(keys.session, session);
      queryClient.removeQueries({ queryKey: keys.book });
    },
    onError: problems.report,
  });

  return (
    <div className="app">
      <header className="topbar">
        <strong className="topbar-name">{t("app.name")}</strong>
        <nav className="topbar-sections" aria-label={t("nav.sections")}>
          <Link to="/" className="topbar-section">
            {t("nav.accounts")}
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
    </div>
  );
}
