// Issuing an invoice, credit note or quote, or entering a bill or voucher: what it will do,
// shown before it is done. The number it will take, its date and due date, the transaction it
// will post, and anything that would stop it, so that no number goes to a document that cannot
// be posted. A quote posts nothing, so only its number, dates and total are shown. A document in
// another currency than an account it posts to goes at a rate: the price list's on its date, or
// one typed here, with what each figure then comes to in the account's own currency, and its VAT
// in that of the country it is due in, or why the document will not state that.

import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { RateField } from "../../components/RateField";
import { TableScroll } from "../../components/TableScroll";
import { useScrollStop } from "../../components/useScrollStop";
import type { CommodityView, IssuePreview, PostingLine } from "../../engine";
import { readerLocale } from "../../format/amount";
import { entryText, formatDate, rateFrom } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { vatLeftOutWords } from "./countryVat";
import { DrawerHead, NewAccountNote, ProblemNote, SideDrawer } from "./parts";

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

/** Whether all it lacks is a rate for its currency, which can be typed. */
function lacksRate(view: IssuePreview): boolean {
  return view.problem?.code === "invoice.rate" && view.problem.details.from === view.currency.code;
}

/** The currency its figures are turned into, by code, where it posts to an account in another:
 * as what it posts says, or as the rate it lacks does. */
function turnedInto(view: IssuePreview): string | null {
  const turned = view.posting.find((line) => line.quantity !== null);
  if (turned) {
    return turned.account.commodity.code;
  }
  return lacksRate(view) ? (view.problem?.details.to ?? null) : null;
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
  // The rate as typed, null until it is, and as last read, which the preview is made at.
  const [rateText, setRateText] = useState<string | null>(null);
  const [rate, setRate] = useState("");
  const preview = useQuery({
    queryKey: keys.invoicePreview(props.id, rate),
    queryFn: () => engine.invoicePreview({ id: props.id, ...(rate !== "" && { rate }) }),
    gcTime: 0,
    // What it will do stays in sight while that is worked out at another rate.
    placeholderData: keepPreviousData,
  });
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const view = preview.data;
  // Once a rate is known to matter it stays to be typed, whatever else then stops it.
  const [into, setInto] = useState<string | null>(null);
  const turned = view ? turnedInto(view) : null;
  if (turned !== null && turned !== into) {
    setInto(turned);
  }
  const rateUnread = rateText !== null && rateFrom(rateText, locale) === null;
  const quote = view?.kind === "quote";
  const vat = view?.countryVat ?? null;
  const title = t(quote ? "issue.title.quote" : props.sales ? "issue.title" : "issue.title.enter");
  const scrollStop = useScrollStop(title);

  function typeRate(text: string) {
    setRateText(text);
    const read = rateFrom(text, locale);
    if (read !== null) {
      setRate(read);
    }
  }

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
        ...(rate !== "" && { rate }),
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
      <div className="body" {...scrollStop}>
        {preview.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, preview.error)}</span>
          </div>
        ) : !view ? (
          <p role="status">{t("issue.working")}</p>
        ) : (
          <>
            {lacksRate(view) ? (
              <div className="banner banner-warning" role="status">
                <Icon name="warning" />
                <span>
                  {t("issue.needsRate", {
                    from: view.currency.code,
                    to: into ?? "",
                    date: formatDate(view.date, locale),
                  })}
                </span>
              </div>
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
                  {vat?.type === "stated" && (
                    <>
                      <dt>{t("invoice.countryVat", { currency: vat.currency.code })}</dt>
                      <dd>
                        <Figure amount={vat.amount} commodity={vat.currency} withSymbol />
                      </dd>
                    </>
                  )}
                </dl>
              </>
            )}
            {/* In one place whatever is above it, so that it keeps the focus as it is typed. */}
            {into !== null && (
              <RateField
                from={view.currency.code}
                to={into}
                value={rateText ?? (view.rate ? entryText(view.rate, locale) : "")}
                onChange={typeRate}
              />
            )}
            {!view.problem && (
              <>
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
                {vat?.type === "leftOut" && (
                  <div className="banner banner-warning" role="status">
                    <Icon name="warning" />
                    <span>{vatLeftOutWords(t, vat, view.currency.code, true)}</span>
                  </div>
                )}
                {view.makes && <NewAccountNote account={view.makes} />}
                {!quote && <Posting lines={view.posting} currency={view.currency} />}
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
          </>
        )}
        <ProblemNote problem={problem} />
      </div>
      <footer>
        <button
          type="button"
          className="btn btn-primary"
          disabled={
            busy || !view || view.problem !== null || rateUnread || preview.isPlaceholderData
          }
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

/** The transaction it will post: each part on its side, in the document's currency, and beneath
 * that in the account's own where it is another. */
function Posting(props: { lines: PostingLine[]; currency: CommodityView }) {
  const t = useT();
  const { lines, currency } = props;
  // Where more than one currency is about, a figure names its own.
  const named = lines.some((line) => line.quantity !== null);
  const figures = (line: PostingLine) => (
    <>
      <Figure amount={line.value.replace("-", "")} commodity={currency} withSymbol={named} />
      {line.quantity !== null && (
        <span className="posting-own">
          <Figure
            amount={line.quantity.replace("-", "")}
            commodity={line.account.commodity}
            withSymbol
          />
        </span>
      )}
    </>
  );
  return (
    <>
      <h3>{t("issue.posting")}</h3>
      <TableScroll>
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
            {lines.map((line, index) => {
              const credit = line.value.startsWith("-");
              return (
                // biome-ignore lint/suspicious/noArrayIndexKey: the posting's lines keep their order.
                <tr key={index}>
                  <td>{line.account.path}</td>
                  <td className="num">{!credit && figures(line)}</td>
                  <td className="num">{credit && figures(line)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </TableScroll>
    </>
  );
}
