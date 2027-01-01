// Everything done to the book, newest first: what, when, by whom, how much it touched,
// and whether it has since been undone. Nothing in a book changes without a line here.

import { useQuery } from "@tanstack/react-query";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { useScrollStop } from "../../components/useScrollStop";
import { WithPath } from "../../components/Words";
import type { HistoryEntryView } from "../../engine";
import { formatMoment, readerLocale } from "../../format/amount";
import { describeAction, describeError, type Translate, useT } from "../../i18n";

/** How many of the latest changes the screen shows. */
const SHOWN = 200;

export function HistoryScreen() {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const history = useQuery({ queryKey: keys.history, queryFn: () => engine.history(SHOWN) });
  const scrollStop = useScrollStop(t("historyScreen.title"));

  return (
    <main className="main">
      <div className="page" {...scrollStop}>
        <ProblemBanner />
        <div className="page-head">
          <div>
            <h1>{t("historyScreen.title")}</h1>
            <p>{t("historyScreen.subtitle")}</p>
          </div>
        </div>

        {history.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, history.error)}</span>
          </div>
        ) : history.isPending ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <table className="table history-table">
            <caption className="sr-only">{t("historyScreen.caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("historyScreen.when")}</th>
                <th scope="col">{t("historyScreen.what")}</th>
                <th scope="col">{t("historyScreen.who")}</th>
                <th scope="col" className="num">
                  {t("historyScreen.rows")}
                </th>
              </tr>
            </thead>
            <tbody>
              {history.data.entries.map((entry) => (
                <tr key={entry.changeSet.id} className="table-row-h">
                  <td>
                    <time dateTime={entry.changeSet.at}>
                      {formatMoment(entry.changeSet.at, locale)}
                    </time>
                  </td>
                  <td className="col-words history-what">
                    <WithPath text={what(t, entry)} />
                    {entry.reverted && (
                      <span className="pill history-undone">
                        <Icon name="undo" size={14} />
                        {t("historyScreen.undone")}
                      </span>
                    )}
                  </td>
                  <td>{entry.actor}</td>
                  <td className="num">{entry.changes}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </main>
  );
}

/** What a change set did. A reversal names what it reversed. */
function what(t: Translate, entry: HistoryEntryView): string {
  const action = describeAction(t, entry.changeSet);
  switch (entry.changeSet.kind) {
    case "undo":
      return t("historyScreen.undoOf", { action });
    case "redo":
      return t("historyScreen.redoOf", { action });
    case "do":
      return action;
  }
}
