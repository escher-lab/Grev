// What the app shows when no book is open: an invitation to open one or start one.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { describeError, useT } from "../../i18n";
import { NewBookDrawer } from "./NewBookDrawer";

export function WelcomeScreen() {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const [creating, setCreating] = useState(false);

  const open = useMutation({
    mutationFn: () => engine.openBook(),
    // If the reader closed the folder picker without choosing, the session comes back
    // with no book and this screen simply stays.
    onSuccess: (session) => queryClient.setQueryData(keys.session, session),
  });

  return (
    <div className="app">
      <header className="topbar">
        <strong className="topbar-name">{t("app.name")}</strong>
      </header>
      <main className="main welcome pattern-blocks">
        <div className="card welcome-card">
          <div className="empty">
            <h1>{t("welcome.title")}</h1>
            <p>{t("welcome.body")}</p>
            {open.isError && (
              <div className="banner banner-negative" role="alert">
                <Icon name="error" />
                <span>{describeError(t, open.error)}</span>
              </div>
            )}
            <div className="welcome-actions">
              <button
                type="button"
                className="btn btn-primary btn-lg"
                onClick={() => setCreating(true)}
              >
                <Icon name="plus" />
                {t("welcome.new")}
              </button>
              <button
                type="button"
                className="btn btn-lg"
                disabled={open.isPending}
                onClick={() => open.mutate()}
              >
                <Icon name="folder" />
                {t("welcome.open")}
              </button>
            </div>
          </div>
        </div>
      </main>
      <NewBookDrawer isOpen={creating} onClose={() => setCreating(false)} />
    </div>
  );
}
