// Issuing an invoice, credit note or quote, or entering a bill or voucher: what it will do,
// shown before it is done. The number it will take, its date and due date, the transaction it
// will post, and anything that would stop it, so that no number goes to a document that cannot
// be posted. A quote posts nothing, so only its number, dates and total are shown.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { DrawerHead, ProblemNote, SideDrawer } from "./parts";

export function IssueDrawer(props: {
  id: string | null;
  sales: boolean;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.id !== null} onClose={props.onClose} wide>
      {props.id && (
        <IssueForm
          id={props.id}
          sales={props.sales}
          onClose={props.onClose}
          onDone={props.onDone}
        />
      )}
    </SideDrawer>
  );
}

function IssueForm(props: {
  id: string;
  sales: boolean;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const preview = useQuery({
    queryKey: keys.invoicePreview(props.id, ""),
    queryFn: () => engine.invoicePreview({ id: props.id }),
    gcTime: 0,
  });
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const view = preview.data;
  const quote = view?.kind === "quote";
  const title = t(quote ? "issue.title.quote" : props.sales ? "issue.title" : "issue.title.enter");

  async function go() {
    if (!view) {
      return;
    }
    setProblem(null);
    setBusy(true);
    try {
      await engine.dispatch({
        type: props.sales ? "issueInvoice" : "postBill",
        id: props.id,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t(props.sales ? "issue.done" : "issue.done.enter", { number: view.number }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <DrawerHead title={title} onClose={props.onClose} />
      <div className="body">
        {preview.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, preview.error)}</span>
          </div>
        ) : !view ? (
          <p role="status">{t("issue.working")}</p>
        ) : view.problem ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{t("issue.cannot", { problem: describeError(t, view.problem) })}</span>
          </div>
        ) : (
          <>
            <p className="issue-number">
              {t(props.sales ? "issue.number" : "issue.number.enter", { number: view.number })}
            </p>
            <dl className="business-facts">
              <dt>{t("invoice.date")}</dt>
              <dd>{formatDate(view.date, locale)}</dd>
              {view.dueDate && (
                <>
                  <dt>{t(quote ? "invoice.validUntil" : "invoice.dueDate")}</dt>
                  <dd>{formatDate(view.dueDate, locale)}</dd>
                </>
              )}
              <dt>{t("invoice.total")}</dt>
              <dd>
                <Figure amount={view.total} commodity={view.currency} withSymbol />
              </dd>
              {view.rate && (
                <>
                  <dt>{t("issue.rate")}</dt>
                  <dd>{view.rate}</dd>
                </>
              )}
            </dl>
            {view.datedBefore && (
              <div className="banner banner-warning" role="status">
                <Icon name="warning" />
                <span>
                  {t("issue.datedBefore", {
                    number: view.datedBefore.number,
                    date: formatDate(view.datedBefore.date, locale),
                  })}
                </span>
              </div>
            )}
            {!quote && <h3>{t("issue.posting")}</h3>}
            {!quote && (
              <div className="table-scroll">
                <table className="table">
                  <caption className="sr-only">{t("issue.posting")}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{t("issue.posting.account")}</th>
                      <th scope="col" className="num">
                        {t("issue.posting.debit")}
                      </th>
                      <th scope="col" className="num">
                        {t("issue.posting.credit")}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {view.posting.map((line, index) => {
                      const credit = line.value.startsWith("-");
                      const amount = credit ? line.value.slice(1) : line.value;
                      return (
                        // biome-ignore lint/suspicious/noArrayIndexKey: the posting's lines keep their order.
                        <tr key={index}>
                          <td>{line.account.path}</td>
                          <td className="num">
                            {!credit && <Figure amount={amount} commodity={view.currency} />}
                          </td>
                          <td className="num">
                            {credit && <Figure amount={amount} commodity={view.currency} />}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
            <p className="field-hint">
              {t(
                !props.sales
                  ? "issue.hint.enter"
                  : quote
                    ? "issue.hint.quote"
                    : view.kind === "credit_note"
                      ? "issue.hint.credit"
                      : "issue.hint",
              )}
            </p>
          </>
        )}
        <ProblemNote problem={problem} />
      </div>
      <footer>
        <button
          type="button"
          className="btn btn-primary"
          disabled={busy || !view || view.problem !== null}
          onClick={() => void go()}
        >
          <Icon name="check" />
          {view && !view.problem
            ? t(props.sales ? "issue.go" : "issue.go.enter", { number: view.number })
            : t(props.sales ? "invoice.issue" : "invoice.enter")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}
