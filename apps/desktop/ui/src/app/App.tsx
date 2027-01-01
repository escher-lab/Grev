// The interface, from the top: what it needs to run, and which screen to show.

import { I18nProvider } from "@lingui/react";
import { QueryClient, QueryClientProvider, useQuery, useQueryClient } from "@tanstack/react-query";
import { RouterProvider } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { Icon } from "../components/Icon";
import { useFocusInView } from "../components/useFocusInView";
import { useFocusKeeper } from "../components/useFocusKeeper";
import type { Engine } from "../engine";
import { createI18n, describeError, useT } from "../i18n";
import { WelcomeScreen } from "../screens/welcome/WelcomeScreen";
import { EngineProvider, keys, ProblemsProvider, useEngine } from "./context";
import { createAppRouter } from "./router";
import { TextSizeKeys } from "./textSize";

export function App({ engine }: { engine: Engine }) {
  const [queryClient] = useState(
    () =>
      new QueryClient({
        defaultOptions: {
          queries: {
            // An answer from the engine stays good until the engine says the book has
            // changed. Nothing is refetched on a timer or when the window regains focus.
            staleTime: Number.POSITIVE_INFINITY,
            refetchOnWindowFocus: false,
            retry: false,
          },
        },
      }),
  );
  const [i18n] = useState(createI18n);

  return (
    <I18nProvider i18n={i18n}>
      <QueryClientProvider client={queryClient}>
        <EngineProvider engine={engine}>
          <ProblemsProvider>
            <TextSizeKeys />
            <Root />
          </ProblemsProvider>
        </EngineProvider>
      </QueryClientProvider>
    </I18nProvider>
  );
}

function Root() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  useFocusKeeper();
  useFocusInView();

  const session = useQuery({ queryKey: keys.session, queryFn: () => engine.session() });

  // Whenever the book changes, in this window or any other, every screen showing it
  // asks the engine again.
  useEffect(
    () =>
      engine.onChanged(() => {
        void queryClient.invalidateQueries({ queryKey: keys.book });
      }),
    [engine, queryClient],
  );

  // As each document is read in the background, the screens showing documents ask again.
  useEffect(
    () =>
      engine.onRead(() => {
        void queryClient.invalidateQueries({ queryKey: keys.documents });
      }),
    [engine, queryClient],
  );

  // The desktop app sees to the book's copies by itself, and says when it has.
  useEffect(
    () =>
      engine.onBackupsChanged(() => {
        void queryClient.invalidateQueries({ queryKey: keys.backups });
      }),
    [engine, queryClient],
  );

  // It looks for new versions by itself too, once it may, and says when it has.
  useEffect(
    () =>
      engine.onUpdatesChanged(() => {
        void queryClient.invalidateQueries({ queryKey: keys.updates });
      }),
    [engine, queryClient],
  );

  // With no book open, there is no page of one either. The next book begins at its Overview, and not
  // at an account, say, that only the one before it had.
  const isClosed = session.data?.book === null;
  useEffect(() => {
    if (isClosed) {
      window.history.replaceState(null, "", "#/");
    }
  }, [isClosed]);

  if (session.isPending) {
    return (
      <div className="app" aria-busy="true">
        <header className="topbar">
          <strong className="topbar-name">{t("app.name")}</strong>
        </header>
        <p className="sr-only" role="status">
          {t("app.loading")}
        </p>
      </div>
    );
  }

  if (session.isError) {
    return (
      <div className="app">
        <header className="topbar">
          <strong className="topbar-name">{t("app.name")}</strong>
        </header>
        <main className="main">
          <div className="page">
            <div className="banner banner-negative problem" role="alert">
              <Icon name="error" />
              <span className="problem-text">{describeError(t, session.error)}</span>
              <button type="button" className="btn btn-sm" onClick={() => void session.refetch()}>
                {t("app.retry")}
              </button>
            </div>
          </div>
        </main>
      </div>
    );
  }

  if (session.data.book === null) {
    return <WelcomeScreen trouble={session.data.trouble} />;
  }
  return <Book />;
}

/** The screens of a book. Each book that is opened has them from the beginning. */
function Book() {
  const [router] = useState(createAppRouter);
  return <RouterProvider router={router} />;
}
