// The account's reconciliations, latest first: the statement's date, the balance it went
// from and to, how many transactions it covered, and whether it still adds up. The
// latest can be reopened, and the one before it then can be in turn.

import { useState } from "react";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import type { CommodityView, ReconciliationView } from "../../engine";
import { formatMoment, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { useT } from "../../i18n";

export function PastReconciliations(props: {
  reconciliations: readonly ReconciliationView[];
  commodity: CommodityView;
  onReopen: (reconciliation: ReconciliationView) => void;
}) {
  const t = useT();
  const locale = readerLocale();
  const [reopening, setReopening] = useState<ReconciliationView | null>(null);

  return (
    <section className="reconcile-past" aria-labelledby="reconcile-past">
      <h2 id="reconcile-past">{t("reconcile.past")}</h2>
      {props.reconciliations.length === 0 ? (
        <p className="muted">{t("reconcile.past.empty")}</p>
      ) : (
        <div className="table-scroll">
          <table className="table">
            <caption className="sr-only">{t("reconcile.past.caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("reconcile.past.date")}</th>
                <th scope="col" className="num">
                  {t("reconcile.past.from")}
                </th>
                <th scope="col" className="num">
                  {t("reconcile.past.to")}
                </th>
                <th scope="col" className="num">
                  {t("reconcile.past.splits")}
                </th>
                <th scope="col">{t("reconcile.past.statement")}</th>
                <th scope="col">{t("reconcile.past.finished")}</th>
                <th scope="col">{t("reconcile.past.state")}</th>
                <th scope="col">
                  <span className="sr-only">{t("rules.column.actions")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {props.reconciliations.map((reconciliation) => (
                <tr key={reconciliation.id} className="table-row-h">
                  <td>{formatDate(reconciliation.statementDate, locale)}</td>
                  <td className="num">
                    <Figure amount={reconciliation.opening} commodity={props.commodity} />
                  </td>
                  <td className="num">
                    <Figure amount={reconciliation.closing} commodity={props.commodity} />
                  </td>
                  <td className="num">{reconciliation.splits}</td>
                  <td>
                    {reconciliation.statementFile ?? (
                      <span className="muted">{t("reconcile.past.typed")}</span>
                    )}
                  </td>
                  <td>
                    <time dateTime={reconciliation.finishedAt}>
                      {formatMoment(reconciliation.finishedAt, locale)}
                    </time>
                  </td>
                  <td>
                    {reconciliation.changed ? (
                      <span className="status status-warning">
                        <Icon name="warning" size={18} />
                        {t("reconcile.past.changed")}
                      </span>
                    ) : (
                      <span className="status status-positive">
                        <Icon name="checkCircle" size={18} />
                        {t("reconcile.past.ok")}
                      </span>
                    )}
                  </td>
                  <td>
                    {reconciliation.latest && (
                      <div className="row-actions">
                        <button
                          type="button"
                          className="btn"
                          onClick={() => setReopening(reconciliation)}
                        >
                          <Icon name="restore" />
                          {t("reconcile.reopen")}
                        </button>
                      </div>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <ConfirmDialog
        isOpen={reopening !== null}
        title={t("reconcile.reopen.title", {
          date: reopening ? formatDate(reopening.statementDate, locale) : "",
        })}
        body={t("reconcile.reopen.body")}
        confirmLabel={t("reconcile.reopen")}
        cancelLabel={t("reconcile.leave.stay")}
        onConfirm={() => {
          if (reopening) {
            props.onReopen(reopening);
          }
          setReopening(null);
        }}
        onCancel={() => setReopening(null)}
      />
    </section>
  );
}
