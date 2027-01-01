// What the business has received and paid: payments from customers, to suppliers and
// employees, and refunds either way. Figures first, as tiles: what came in and went out this
// month, and what waits on account. One control strip finds payments by their words and side, or
// just those with money left over.
// Each row says what the payment settled and what is left of it, and opens again to be changed.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { Fragment, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { PAGE_SIZE, type Pages, RowsInView } from "../../components/RowsInView";
import { TableScroll } from "../../components/TableScroll";
import { Tile } from "../../components/Tile";
import { WithNumbers, WithPath } from "../../components/Words";
import type {
  CommodityView,
  InvoiceSide,
  PaymentSummary,
  PaymentsQuery,
  PaymentsView,
} from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { BusinessDrawer } from "./BusinessDrawer";
import { BusinessHead, useBusiness } from "./BusinessHead";
import { amountWords, isNought, itemLabel, PAYMENT_KIND_WORDS } from "./openItems";
import { PaymentDrawer, type PaymentStart } from "./PaymentDrawer";
import { SetUpCard } from "./parts";

export interface PaymentsSearch {
  q?: string;
  side?: InvoiceSide;
  /** Only those with money not yet set against anything. */
  state?: "unallocated";
}

export function readPaymentsSearch(search: Record<string, unknown>): PaymentsSearch {
  const read: PaymentsSearch = {};
  if (typeof search.q === "string" && search.q.trim() !== "") {
    read.q = search.q;
  }
  if (search.side === "sales" || search.side === "purchases") {
    read.side = search.side;
  }
  if (search.state === "unallocated") {
    read.state = search.state;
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
  const query: PaymentsQuery = {
    side: search.side,
    search: search.q ?? "",
    unallocated: search.state === "unallocated",
    offset: 0,
    limit: PAGE_SIZE,
  };
  const key = keys.payments(search.side ?? "", "", query.search, query.unallocated);
  const list = useQuery({
    queryKey: key,
    // The figures, how many payments there are, and the first page of them, with what was
    // asked: the other pages are asked for as they near the screen, of the same list.
    queryFn: async () => ({ query, key, view: await engine.payments(query) }),
    // The list stays while another search's answer comes, so the search box is never taken
    // away from under the person typing in it.
    placeholderData: (previous) => previous,
  });
  const [announcement, announce] = useAnnouncement();
  const [paying, setPaying] = useState<PaymentStart | null>(null);
  const [settingUp, setSettingUp] = useState(false);
  const answer = list.data;
  const view = answer?.view;
  const pages: Pages<PaymentSummary> | undefined = answer && {
    key: answer.key,
    count: answer.view.matchCount,
    first: answer.view.payments,
    page: async (offset) => (await engine.payments({ ...answer.query, offset })).payments,
  };
  const setUp = business.data?.setUp;

  function setSearch(change: Partial<PaymentsSearch>) {
    void navigate({ search: (current) => ({ ...current, ...change }), replace: true });
  }

  return (
    <main className="main">
      <div className="page list-page business-page">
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
        ) : !view || !pages ? (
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
              <div className="field">
                <label htmlFor="payments-state">{t("payments.state")}</label>
                <select
                  id="payments-state"
                  value={search.state ?? ""}
                  onChange={(event) =>
                    setSearch({
                      state: event.target.value === "unallocated" ? "unallocated" : undefined,
                    })
                  }
                >
                  <option value="">{t("payments.state.all")}</option>
                  <option value="unallocated">{t("payments.state.unallocated")}</option>
                </select>
              </div>
            </div>
            {view.matchCount === 0 ? (
              search.q || search.side || search.state ? (
                <p>
                  {t(
                    search.state && !search.q && !search.side
                      ? "payments.none.unallocated"
                      : "payments.none",
                  )}
                </p>
              ) : (
                <div className="card pattern-blocks">
                  <div className="empty">
                    <h2>{t("payments.empty.title")}</h2>
                    <p>{t("payments.empty.body")}</p>
                  </div>
                </div>
              )
            ) : (
              <PaymentsTable
                pages={pages}
                currency={view.currency}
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
  // An amount says apart how many payments in other currencies it leaves out.
  const leftOut = (others: number) =>
    others === 0 ? undefined : t("payments.tile.leftOut", { count: others });
  return (
    <div className="tiles tiles-fit">
      <Tile
        label={t("payments.tile.received")}
        amount={tiles.receivedThisMonth}
        commodity={currency}
        leftOut={leftOut(tiles.receivedOtherCurrencies)}
      />
      <Tile
        label={t("payments.tile.paid")}
        amount={tiles.paidThisMonth}
        commodity={currency}
        leftOut={leftOut(tiles.paidOtherCurrencies)}
      />
      <Tile
        label={t("payments.tile.unallocated")}
        amount={tiles.unallocated}
        commodity={currency}
        note={
          tiles.unallocatedOtherCurrencies === 0
            ? t("payments.tile.unallocated.count", { count: tiles.unallocatedCount })
            : t("payments.tile.unallocated.others", {
                count: tiles.unallocatedCount,
                others: tiles.unallocatedOtherCurrencies,
              })
        }
      />
    </div>
  );
}

/** What tells a payment's row apart. */
const paymentKey = (payment: PaymentSummary) => payment.transaction;

/** Payments, each with what it settled and what is left of it on account. */
export function PaymentsTable(
  props: (
    | { payments: readonly PaymentSummary[]; pages?: undefined }
    | {
        payments?: undefined;
        /** A list sent a page at a time, for the Payments tab, which holds every payment there
         * is: the rows scroll in a region of their own, and only those near the screen are
         * drawn. */
        pages: Pages<PaymentSummary>;
      }
  ) & {
    /** What the figures over the table are in: a payment in any other currency says which. */
    currency: CommodityView;
    onChange: (payment: PaymentSummary) => void;
    /** Leave out the column of who each is with, where every one is with the same contact. */
    oneContact?: boolean;
  },
) {
  const t = useT();
  const locale = readerLocale();
  const long = props.pages !== undefined;
  const head = (
    <tr aria-rowindex={long ? 1 : undefined}>
      <th scope="col" className="list-date">
        {t("payments.column.date")}
      </th>
      {!props.oneContact && <th scope="col">{t("payments.column.contact")}</th>}
      <th scope="col" className="list-kind">
        {t("payments.column.kind")}
      </th>
      <th scope="col" className="list-account">
        {t("payments.column.account")}
      </th>
      <th scope="col" className="list-figure num">
        {t("payments.column.amount")}
      </th>
      <th scope="col" className="list-settled">
        {t("payments.column.settled")}
      </th>
      <th scope="col" className="list-figure num">
        {t("payments.column.onAccount")}
      </th>
      <th scope="col" className="list-actions">
        <span className="sr-only">{t("payments.column.actions")}</span>
      </th>
    </tr>
  );
  const row = (payment: PaymentSummary, index: number) => (
    <tr
      key={payment.transaction}
      className="table-row-h"
      aria-rowindex={long ? index + 2 : undefined}
    >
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
      <td>{payment.account ? <WithPath text={payment.account.path} /> : ""}</td>
      <td className="num">
        <Figure
          amount={payment.amount}
          commodity={payment.currency}
          showCode={payment.currency.id !== props.currency.id}
        />
      </td>
      <td>
        {payment.settled.length === 0 ? (
          <span className="muted">{t("payments.settled.none")}</span>
        ) : (
          payment.settled.map((settled, at) => {
            const words = (
              <WithNumbers
                text={t("payments.settled", {
                  item: itemLabel(t, settled, locale),
                  amount: amountWords(settled.amount, payment.currency, props.currency, locale),
                })}
                numbers={[settled.number || formatDate(settled.date, locale)]}
              />
            );
            return (
              <Fragment key={settled.allocation}>
                {at > 0 && ", "}
                {settled.invoice ? (
                  <Link to="/business/invoice/$id" params={{ id: settled.invoice }}>
                    {words}
                  </Link>
                ) : (
                  words
                )}
              </Fragment>
            );
          })
        )}
      </td>
      <td className="num">
        {!isNought(payment.unallocated) && (
          <Figure
            amount={payment.unallocated}
            commodity={payment.currency}
            showCode={payment.currency.id !== props.currency.id}
          />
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
                amount: formatAmount(payment.amount, payment.currency, {
                  locale,
                  withSymbol: true,
                }).text,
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
  );
  if (props.pages !== undefined) {
    return (
      <RowsInView
        pages={props.pages}
        keyOf={paymentKey}
        columns={7 + (props.oneContact ? 0 : 1)}
        className="table payments-table"
        caption={t("payments.caption")}
        head={head}
        row={row}
      />
    );
  }
  return (
    <TableScroll>
      <table className="table payments-table">
        <caption className="sr-only">{t("payments.caption")}</caption>
        <thead>{head}</thead>
        <tbody>{props.payments.map(row)}</tbody>
      </table>
    </TableScroll>
  );
}
