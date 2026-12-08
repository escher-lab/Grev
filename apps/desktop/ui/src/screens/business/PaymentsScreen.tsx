// What the business has received and paid: payments from customers, to suppliers and
// employees, and refunds either way. Figures first, as tiles: what came in and went out this
// month, and what waits on account. One control strip finds payments by their words and side.
// Each row says what the payment settled and what is left of it, and opens again to be changed.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { Fragment, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { Tile } from "../../components/Tile";
import type { InvoiceSide, PaymentSummary, PaymentsView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { BusinessDrawer } from "./BusinessDrawer";
import { BusinessHead, useBusiness } from "./BusinessHead";
import { isNought, PAYMENT_KIND_WORDS } from "./openItems";
import { PaymentDrawer, type PaymentStart } from "./PaymentDrawer";
import { SetUpCard } from "./parts";

export interface PaymentsSearch {
  q?: string;
  side?: InvoiceSide;
}

export function readPaymentsSearch(search: Record<string, unknown>): PaymentsSearch {
  const read: PaymentsSearch = {};
  if (typeof search.q === "string" && search.q.trim() !== "") {
    read.q = search.q;
  }
  if (search.side === "sales" || search.side === "purchases") {
    read.side = search.side;
  }
  return read;
}

const route = getRouteApi("/business/payments");

export function PaymentsScreen() {
  const engine = useEngine();
  const t = useT();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const business = useBusiness();
  const query = { side: search.side, search: search.q ?? "" };
  const list = useQuery({
    queryKey: keys.payments(search.side ?? "", "", query.search),
    queryFn: () => engine.payments(query),
    // The list stays while another search's answer comes, so the search box is never taken
    // away from under the person typing in it.
    placeholderData: (previous) => previous,
  });
  const [announcement, announce] = useAnnouncement();
  const [paying, setPaying] = useState<PaymentStart | null>(null);
  const [settingUp, setSettingUp] = useState(false);
  const view = list.data;
  const setUp = business.data?.setUp;

  function setSearch(change: Partial<PaymentsSearch>) {
    void navigate({ search: (current) => ({ ...current, ...change }), replace: true });
  }

  return (
    <main className="main">
      <div className="page business-page">
        <ProblemBanner />
        <BusinessHead
          actions={
            setUp ? (
              <button type="button" className="btn btn-primary" onClick={() => setPaying({})}>
                <Icon name="payment" />
                {t("payments.record")}
              </button>
            ) : undefined
          }
        />
        <p className="register-note" role="status">
          {announcement}
        </p>
        {setUp === false ? (
          <SetUpCard onSetUp={() => setSettingUp(true)} />
        ) : list.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, list.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <Tiles view={view} />
            <div className="control-strip">
              <div className="field invoices-search">
                <label htmlFor="payments-search">{t("payments.search")}</label>
                <input
                  id="payments-search"
                  type="search"
                  autoComplete="off"
                  spellCheck={false}
                  value={search.q ?? ""}
                  onChange={(event) =>
                    setSearch({ q: event.target.value === "" ? undefined : event.target.value })
                  }
                />
              </div>
              <fieldset className="segmented">
                <legend className="sr-only">{t("payments.show")}</legend>
                <button
                  type="button"
                  aria-pressed={search.side === undefined}
                  onClick={() => setSearch({ side: undefined })}
                >
                  {t("payments.side.all")}
                </button>
                <button
                  type="button"
                  aria-pressed={search.side === "sales"}
                  onClick={() => setSearch({ side: "sales" })}
                >
                  {t("payments.side.sales")}
                </button>
                <button
                  type="button"
                  aria-pressed={search.side === "purchases"}
                  onClick={() => setSearch({ side: "purchases" })}
                >
                  {t("payments.side.purchases")}
                </button>
              </fieldset>
            </div>
            {view.payments.length === 0 ? (
              search.q || search.side ? (
                <p>{t("payments.none")}</p>
              ) : (
                <div className="card pattern-blocks">
                  <div className="empty">
                    <h3>{t("payments.empty.title")}</h3>
                    <p>{t("payments.empty.body")}</p>
                  </div>
                </div>
              )
            ) : (
              <PaymentsTable
                payments={view.payments}
                onChange={(payment) =>
                  setPaying({
                    contact: payment.contact ?? undefined,
                    kind: payment.kind,
                    transaction: payment.transaction,
                  })
                }
              />
            )}
          </>
        )}
      </div>
      <PaymentDrawer start={paying} onClose={() => setPaying(null)} onDone={announce} />
      <BusinessDrawer
        view={business.data ?? null}
        isOpen={settingUp}
        onClose={() => setSettingUp(false)}
        onDone={announce}
      />
    </main>
  );
}

function Tiles(props: { view: PaymentsView }) {
  const t = useT();
  const { tiles, currency } = props.view;
  return (
    <div className="tiles tiles-fit">
      <Tile
        label={t("payments.tile.received")}
        amount={tiles.receivedThisMonth}
        commodity={currency}
      />
      <Tile label={t("payments.tile.paid")} amount={tiles.paidThisMonth} commodity={currency} />
      <Tile
        label={t("payments.tile.unallocated")}
        amount={tiles.unallocated}
        commodity={currency}
        note={t("payments.tile.unallocated.count", { count: tiles.unallocatedCount })}
      />
    </div>
  );
}

/** Payments, each with what it settled and what is left of it on account. */
export function PaymentsTable(props: {
  payments: readonly PaymentSummary[];
  onChange: (payment: PaymentSummary) => void;
  /** Leave out the column of who each is with, where every one is with the same contact. */
  oneContact?: boolean;
}) {
  const t = useT();
  const locale = readerLocale();
  return (
    <div className="table-scroll">
      <table className="table payments-table">
        <caption className="sr-only">{t("payments.caption")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("payments.column.date")}</th>
            {!props.oneContact && <th scope="col">{t("payments.column.contact")}</th>}
            <th scope="col">{t("payments.column.kind")}</th>
            <th scope="col">{t("payments.column.account")}</th>
            <th scope="col" className="num">
              {t("payments.column.amount")}
            </th>
            <th scope="col">{t("payments.column.settled")}</th>
            <th scope="col" className="num">
              {t("payments.column.onAccount")}
            </th>
            <th scope="col">
              <span className="sr-only">{t("payments.column.actions")}</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {props.payments.map((payment) => (
            <tr key={payment.transaction} className="table-row-h">
              <td className="invoice-date">{formatDate(payment.date, locale)}</td>
              {!props.oneContact && (
                <td className="invoice-contact">
                  {payment.contact ? (
                    <Link to="/business/contact/$id" params={{ id: payment.contact }}>
                      {payment.contactName}
                    </Link>
                  ) : (
                    payment.contactName
                  )}
                </td>
              )}
              <td>
                {t(PAYMENT_KIND_WORDS[payment.kind])}
                {payment.number !== "" && <span className="muted"> · {payment.number}</span>}
              </td>
              <td>{payment.account ? <AccountPath path={payment.account.path} /> : ""}</td>
              <td className="num">
                <Figure amount={payment.amount} commodity={payment.currency} />
              </td>
              <td>
                {payment.settled.length === 0 ? (
                  <span className="muted">{t("payments.settled.none")}</span>
                ) : (
                  payment.settled.map((settled, at) => (
                    <Fragment key={settled.allocation}>
                      {at > 0 && ", "}
                      {settled.invoice ? (
                        <Link to="/business/invoice/$id" params={{ id: settled.invoice }}>
                          <NumberKeptWhole
                            text={t("payments.settled", {
                              number: settled.number,
                              amount: formatAmount(settled.amount, payment.currency, { locale })
                                .text,
                            })}
                            number={settled.number}
                          />
                        </Link>
                      ) : (
                        <NumberKeptWhole
                          text={t("payments.settled", {
                            number: settled.number,
                            amount: formatAmount(settled.amount, payment.currency, { locale }).text,
                          })}
                          number={settled.number}
                        />
                      )}
                    </Fragment>
                  ))
                )}
              </td>
              <td className="num">
                {!isNought(payment.unallocated) && (
                  <Figure amount={payment.unallocated} commodity={payment.currency} />
                )}
              </td>
              <td>
                {payment.contact && (
                  <div className="row-actions">
                    <button
                      type="button"
                      className="btn"
                      aria-label={t("payments.change.label", {
                        name: payment.contactName,
                        date: formatDate(payment.date, locale),
                      })}
                      onClick={() => props.onChange(payment)}
                    >
                      <Icon name="edit" />
                      {t("payments.change")}
                    </button>
                  </div>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** An account's path, free to break after each colon rather than in the middle of a name. */
function AccountPath(props: { path: string }) {
  const parts = props.path.split(":");
  return parts.map((part, at) => (
    // biome-ignore lint/suspicious/noArrayIndexKey: a path's parts keep their order.
    <Fragment key={at}>
      {part}
      {at < parts.length - 1 && (
        <>
          :<wbr />
        </>
      )}
    </Fragment>
  ));
}

/**
 * Words that hold a document's number, with the number kept on one line: broken at its
 * hyphens, INV-2026-0004 would read as three. The words around it may still wrap.
 */
function NumberKeptWhole(props: { text: string; number: string }) {
  const at = props.number === "" ? -1 : props.text.indexOf(props.number);
  if (at < 0) {
    return props.text;
  }
  return (
    <>
      {props.text.slice(0, at)}
      <span className="number-whole">{props.number}</span>
      {props.text.slice(at + props.number.length)}
    </>
  );
}
