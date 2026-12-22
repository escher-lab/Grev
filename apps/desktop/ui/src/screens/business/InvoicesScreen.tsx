// What the business issues, and what it enters. Sales lists invoices, credit notes and quotes,
// and Purchases bills, suppliers' credits and expense vouchers. Figures first, as tiles: what is
// owed and overdue, and what came this month. One control strip finds documents by their
// words, kind and state; the table lists them, and each opens on its own page.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { PAGE_SIZE, type Pages, RowsInView } from "../../components/RowsInView";
import type {
  CommodityView,
  InvoiceKind,
  InvoiceSide,
  InvoiceState,
  InvoiceSummary,
  InvoicesQuery,
  InvoicesView,
} from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, type MessageId, useT } from "../../i18n";
import { CountTile, useAnnouncement } from "../inbox/InboxFrame";
import { BusinessDrawer } from "./BusinessDrawer";
import { BusinessHead, useBusiness } from "./BusinessHead";
import { InvoiceStatus, KIND_WORDS, posts, statusOf } from "./InvoiceStatus";
import { NewInvoiceDrawer } from "./NewInvoiceDrawer";
import { isNought } from "./openItems";
import { SetUpCard } from "./parts";

export interface InvoicesSearch {
  q?: string;
  kind?: InvoiceKind;
  state?: InvoiceState;
}

const KINDS: InvoiceKind[] = [
  "invoice",
  "credit_note",
  "quote",
  "bill",
  "supplier_credit",
  "voucher",
];
const STATES: InvoiceState[] = ["draft", "issued", "cancelled", "accepted", "declined"];

export function readInvoicesSearch(search: Record<string, unknown>): InvoicesSearch {
  const read: InvoicesSearch = {};
  if (typeof search.q === "string" && search.q.trim() !== "") {
    read.q = search.q;
  }
  if (typeof search.kind === "string" && (KINDS as string[]).includes(search.kind)) {
    read.kind = search.kind as InvoiceKind;
  }
  if (typeof search.state === "string" && (STATES as string[]).includes(search.state)) {
    read.state = search.state as InvoiceState;
  }
  return read;
}

const salesRoute = getRouteApi("/business");
const purchasesRoute = getRouteApi("/business/purchases");

export function SalesScreen() {
  const search = salesRoute.useSearch();
  const navigate = salesRoute.useNavigate();
  return (
    <InvoiceList
      side="sales"
      search={search}
      onSearch={(change) =>
        navigate({ search: (current) => ({ ...current, ...change }), replace: true })
      }
    />
  );
}

export function PurchasesScreen() {
  const search = purchasesRoute.useSearch();
  const navigate = purchasesRoute.useNavigate();
  return (
    <InvoiceList
      side="purchases"
      search={search}
      onSearch={(change) =>
        navigate({ search: (current) => ({ ...current, ...change }), replace: true })
      }
    />
  );
}

const SIDE_KINDS: Record<InvoiceSide, InvoiceKind[]> = {
  sales: ["invoice", "credit_note", "quote"],
  purchases: ["bill", "supplier_credit", "voucher"],
};

const PLURAL_KINDS: Record<InvoiceKind, MessageId> = {
  invoice: "invoices.kind.invoice",
  credit_note: "invoices.kind.credit_note",
  quote: "invoices.kind.quote",
  template: "invoices.kind.template",
  bill: "invoices.kind.bill",
  supplier_credit: "invoices.kind.supplier_credit",
  voucher: "invoices.kind.voucher",
};

function InvoiceList(props: {
  side: InvoiceSide;
  search: InvoicesSearch;
  onSearch: (change: Partial<InvoicesSearch>) => void;
}) {
  const engine = useEngine();
  const t = useT();
  const business = useBusiness();
  const { side, search } = props;
  const query: InvoicesQuery = {
    side,
    kind: search.kind,
    state: search.state,
    search: search.q ?? "",
    offset: 0,
    limit: PAGE_SIZE,
  };
  const key = keys.invoices(side, search.kind ?? "", search.state ?? "", query.search);
  const list = useQuery({
    queryKey: key,
    // The figures, how many documents there are, and the first page of them, with what was
    // asked: the other pages are asked for as they near the screen, of the same list.
    queryFn: async () => ({ query, key, view: await engine.invoices(query) }),
    // The list stays while another search's answer comes, so the search box is never taken
    // away from under the person typing in it.
    placeholderData: (previous) => previous,
  });
  const [announcement, announce] = useAnnouncement();
  const [making, setMaking] = useState<InvoiceKind | null>(null);
  const [settingUp, setSettingUp] = useState(false);
  const answer = list.data;
  const view = answer?.view;
  const pages: Pages<InvoiceSummary> | undefined = answer && {
    key: answer.key,
    count: answer.view.matchCount,
    first: answer.view.invoices,
    page: async (offset) => (await engine.invoices({ ...answer.query, offset })).invoices,
  };
  const setUp = business.data?.setUp;
  const sales = side === "sales";
  // The first is the primary action: a quote's, where only quotes are listed.
  const newKinds: InvoiceKind[] = !sales
    ? ["bill", "voucher"]
    : search.kind === "quote"
      ? ["quote", "invoice"]
      : ["invoice", "quote"];
  return (
    <main className="main">
      <div className="page list-page business-page">
        <ProblemBanner />
        <BusinessHead
          actions={
            setUp
              ? newKinds.map((kind, index) => (
                  <button
                    key={kind}
                    type="button"
                    className={index === 0 ? "btn btn-primary" : "btn"}
                    onClick={() => setMaking(kind)}
                  >
                    <Icon name="plus" />
                    {t(`invoices.new.${kind}` as MessageId)}
                  </button>
                ))
              : undefined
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
            <Tiles view={view} kind={search.kind} />
            <div className="control-strip">
              <div className="field invoices-search">
                <label htmlFor="invoices-search">{t("invoices.search")}</label>
                <input
                  id="invoices-search"
                  type="search"
                  autoComplete="off"
                  spellCheck={false}
                  value={search.q ?? ""}
                  onChange={(event) =>
                    props.onSearch({
                      q: event.target.value === "" ? undefined : event.target.value,
                    })
                  }
                />
              </div>
              <fieldset className="segmented">
                <legend className="sr-only">{t("invoices.show")}</legend>
                <button
                  type="button"
                  aria-pressed={search.kind === undefined}
                  onClick={() => props.onSearch({ kind: undefined })}
                >
                  {t("invoices.kind.all")}
                </button>
                {SIDE_KINDS[side].map((kind) => (
                  <button
                    key={kind}
                    type="button"
                    aria-pressed={search.kind === kind}
                    onClick={() => props.onSearch({ kind })}
                  >
                    {t(PLURAL_KINDS[kind])}
                  </button>
                ))}
              </fieldset>
              <div className="field">
                <label htmlFor="invoices-state">{t("invoices.state")}</label>
                <select
                  id="invoices-state"
                  value={search.state ?? ""}
                  onChange={(event) =>
                    props.onSearch({
                      state:
                        event.target.value === ""
                          ? undefined
                          : (event.target.value as InvoiceState),
                    })
                  }
                >
                  <option value="">{t("invoices.state.all")}</option>
                  <option value="draft">{t("invoices.state.draft")}</option>
                  <option value="issued">
                    {t(sales ? "invoices.state.issued" : "invoices.state.entered")}
                  </option>
                  {sales && <option value="cancelled">{t("invoices.state.cancelled")}</option>}
                  {/* Only a quote is answered. */}
                  {sales && search.kind !== "invoice" && search.kind !== "credit_note" && (
                    <>
                      <option value="accepted">{t("invoices.state.accepted")}</option>
                      <option value="declined">{t("invoices.state.declined")}</option>
                    </>
                  )}
                </select>
              </div>
            </div>
            {view.matchCount === 0 ? (
              search.q || search.kind || search.state ? (
                <p>{t("invoices.none")}</p>
              ) : (
                <div className="card pattern-blocks">
                  <div className="empty">
                    <h3>{t(sales ? "invoices.empty.sales" : "invoices.empty.purchases")}</h3>
                    <p>
                      {t(sales ? "invoices.empty.sales.body" : "invoices.empty.purchases.body")}
                    </p>
                  </div>
                </div>
              )
            ) : (
              <InvoiceTable
                pages={pages}
                currency={view.currency}
                caption={t(sales ? "invoices.caption.sales" : "invoices.caption.purchases")}
                quotes={search.kind === "quote"}
              />
            )}
          </>
        )}
      </div>
      <NewInvoiceDrawer kind={making} onClose={() => setMaking(null)} onDone={announce} />
      <BusinessDrawer
        view={business.data ?? null}
        isOpen={settingUp}
        onClose={() => setSettingUp(false)}
        onDone={announce}
      />
    </main>
  );
}

function MoneyTile(props: {
  label: string;
  amount: string;
  currency: CommodityView;
  note?: string;
  /** What the amount leaves out, on a line of its own. */
  leftOut?: string;
}) {
  return (
    <div className="tile">
      <span className="label">{props.label}</span>
      <span className="value">
        <Figure amount={props.amount} commodity={props.currency} withSymbol />
      </span>
      {props.note && <span className="sub">{props.note}</span>}
      {props.leftOut && <span className="sub">{props.leftOut}</span>}
    </div>
  );
}

function Tiles(props: { view: InvoicesView; kind?: InvoiceKind }) {
  const t = useT();
  const { tiles, currency } = props.view;
  // An amount is in the book's currency alone, so its note says how many more it leaves out.
  const countNote = (tile: "overdue" | "waiting" | "toInvoice", count: number, others: number) =>
    others === 0
      ? t(`invoices.tile.${tile}.count`, { count })
      : t(`invoices.tile.${tile}.others`, { count, others });
  // An amount with no count of its own says apart how many documents it leaves out.
  const leftOut = (others: number) =>
    others === 0 ? undefined : t("invoices.tile.leftOut", { count: others });
  if (props.kind === "quote") {
    // Quotes ask for nothing to be paid: they lead with where they stand.
    return (
      <div className="tiles tiles-fit">
        <MoneyTile
          label={t("invoices.tile.waiting")}
          amount={tiles.waiting}
          currency={currency}
          note={countNote("waiting", tiles.waitingCount, tiles.waitingOtherCurrencies)}
        />
        <MoneyTile
          label={t("invoices.tile.toInvoice")}
          amount={tiles.toInvoice}
          currency={currency}
          note={countNote("toInvoice", tiles.toInvoiceCount, tiles.toInvoiceOtherCurrencies)}
        />
        <CountTile
          label={t("invoices.tile.expired")}
          count={tiles.expiredCount}
          note={t("invoices.tile.expired.note")}
        />
        <CountTile
          label={t("invoices.tile.drafts")}
          count={tiles.drafts}
          note={t("invoices.tile.drafts.note")}
        />
      </div>
    );
  }
  if (props.view.side === "sales") {
    return (
      <div className="tiles tiles-fit">
        <MoneyTile
          label={t("invoices.tile.owed")}
          amount={tiles.open}
          currency={currency}
          leftOut={leftOut(tiles.openOtherCurrencies)}
        />
        <MoneyTile
          label={t("invoices.tile.overdue")}
          amount={tiles.overdue}
          currency={currency}
          note={countNote("overdue", tiles.overdueCount, tiles.overdueOtherCurrencies)}
        />
        <MoneyTile
          label={t("invoices.tile.issued")}
          amount={tiles.thisMonth}
          currency={currency}
          leftOut={leftOut(tiles.thisMonthOtherCurrencies)}
        />
        <CountTile
          label={t("invoices.tile.drafts")}
          count={tiles.drafts}
          note={t("invoices.tile.drafts.note")}
        />
      </div>
    );
  }
  return (
    <div className="tiles tiles-fit">
      <MoneyTile
        label={t("invoices.tile.owe")}
        amount={tiles.open}
        currency={currency}
        note={
          isNought(tiles.overdue)
            ? undefined
            : t("invoices.tile.owe.overdue", {
                amount: formatAmount(tiles.overdue, currency, { locale: readerLocale() }).text,
              })
        }
        leftOut={leftOut(tiles.openOtherCurrencies)}
      />
      <MoneyTile
        label={t("invoices.tile.dueSoon")}
        amount={tiles.dueSoon}
        currency={currency}
        leftOut={leftOut(tiles.dueSoonOtherCurrencies)}
      />
      <MoneyTile
        label={t("invoices.tile.entered")}
        amount={tiles.thisMonth}
        currency={currency}
        leftOut={leftOut(tiles.thisMonthOtherCurrencies)}
      />
      <MoneyTile
        label={t("invoices.tile.reimburse")}
        amount={tiles.toReimburse}
        currency={currency}
        leftOut={leftOut(tiles.toReimburseOtherCurrencies)}
      />
    </div>
  );
}

/** What tells a document's row apart. */
const invoiceKey = (invoice: InvoiceSummary) => invoice.id;

/** Documents, each opening on its own page. */
export function InvoiceTable(
  props: (
    | { invoices: readonly InvoiceSummary[]; pages?: undefined }
    | {
        invoices?: undefined;
        /** A list sent a page at a time, for the Sales and Purchases tabs, which hold every
         * document there is: the rows scroll in a region of their own, and only those near the
         * screen are drawn. */
        pages: Pages<InvoiceSummary>;
      }
  ) & {
    /** What the figures over the table are in: a document in any other currency says which. */
    currency: CommodityView;
    caption: string;
    /** Leave out the column of who each is with, where every one is with the same contact. */
    oneContact?: boolean;
    /** Every one is a quote: its date is the last day it holds, and nothing is open on it. */
    quotes?: boolean;
  },
) {
  const t = useT();
  const locale = readerLocale();
  const long = props.pages !== undefined;
  const head = (
    <tr aria-rowindex={long ? 1 : undefined}>
      <th scope="col">{t("invoices.column.number")}</th>
      <th scope="col">{t("invoices.column.date")}</th>
      {!props.oneContact && <th scope="col">{t("invoices.column.contact")}</th>}
      <th scope="col">{t(props.quotes ? "invoice.validUntil" : "invoices.column.due")}</th>
      <th scope="col" className="num">
        {t("invoices.column.total")}
      </th>
      {!props.quotes && (
        <th scope="col" className="num">
          {t("invoices.column.open")}
        </th>
      )}
      <th scope="col">{t("invoices.column.status")}</th>
    </tr>
  );
  const row = (invoice: InvoiceSummary, index: number) => (
    <tr key={invoice.id} className="table-row-h" aria-rowindex={long ? index + 2 : undefined}>
      <td>
        <Link to="/business/invoice/$id" params={{ id: invoice.id }} className="invoice-number">
          {invoice.number === ""
            ? t("invoices.unnumbered", { kind: t(KIND_WORDS[invoice.kind]) })
            : invoice.number}
        </Link>
        {invoice.kind !== "invoice" && invoice.kind !== "bill" && invoice.number !== "" && (
          <span className="invoice-kind">{t(KIND_WORDS[invoice.kind])}</span>
        )}
      </td>
      <td className="invoice-date">{formatDate(invoice.date, locale)}</td>
      {!props.oneContact && (
        <td className="invoice-contact">
          <Link to="/business/contact/$id" params={{ id: invoice.contact }}>
            {invoice.contactName}
          </Link>
        </td>
      )}
      <td className="invoice-date">{invoice.dueDate ? formatDate(invoice.dueDate, locale) : ""}</td>
      <td className="num">
        <Figure
          amount={invoice.total}
          commodity={invoice.currency}
          showCode={invoice.currency.id !== props.currency.id}
        />
      </td>
      {!props.quotes && (
        <td className="num">
          {/* A draft is owed nothing until it is issued, and a quote never is. */}
          {invoice.state !== "draft" && posts(invoice.kind) && (
            <Figure
              amount={invoice.open}
              commodity={invoice.currency}
              showCode={invoice.currency.id !== props.currency.id}
            />
          )}
        </td>
      )}
      <td>
        <InvoiceStatus status={statusOf(invoice)} />
      </td>
    </tr>
  );
  if (props.pages !== undefined) {
    return (
      <RowsInView
        pages={props.pages}
        keyOf={invoiceKey}
        columns={5 + (props.oneContact ? 0 : 1) + (props.quotes ? 0 : 1)}
        className="table invoices-table"
        caption={props.caption}
        head={head}
        row={row}
      />
    );
  }
  return (
    <div className="table-scroll">
      <table className="table invoices-table">
        <caption className="sr-only">{props.caption}</caption>
        <thead>{head}</thead>
        <tbody>{props.invoices.map(row)}</tbody>
      </table>
    </div>
  );
}
