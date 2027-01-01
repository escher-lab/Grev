// What is open with a contact, as the Business pages show it: each item by its kind and number,
// its dates, what it put in the account and what is still open on it, and where it stands as an
// icon and a word. Positive figures are owed; a credit waiting to be set against something is
// negative, in red and in brackets.

import { Link } from "@tanstack/react-router";
import { Figure } from "../../components/Figure";
import { Icon, type IconName } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { CommodityView, OpenItemKind, OpenItemView, PaymentKind } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { type MessageId, type Translate, useT } from "../../i18n";

/** A kind of open item, in words. */
export const OPEN_KIND_WORDS: Record<OpenItemKind, MessageId> = {
  invoice: "openItem.kind.invoice",
  credit_note: "openItem.kind.credit_note",
  bill: "openItem.kind.bill",
  supplier_credit: "openItem.kind.supplier_credit",
  voucher: "openItem.kind.voucher",
  payment: "openItem.kind.payment",
  refund: "openItem.kind.refund",
  other: "openItem.kind.other",
};

/** A kind of payment, in words. */
export const PAYMENT_KIND_WORDS: Record<PaymentKind, MessageId> = {
  received: "payment.kind.received",
  paid: "payment.kind.paid",
  refund_to_them: "payment.kind.refund_to_them",
  refund_from_them: "payment.kind.refund_from_them",
};

/** An item's kind and number as one name, such as “Invoice INV-2027-0012”. */
export function itemName(t: Translate, item: { kind: OpenItemKind; number: string }): string {
  const kind = t(OPEN_KIND_WORDS[item.kind]);
  return item.number === "" ? kind : t("openItem.titled", { kind, number: item.number });
}

/**
 * An item's name where it has to tell it from others by itself, as a field's does for a screen
 * reader: what has no number has its day, such as “Payment of 01/11/2027”.
 */
export function itemNameAlone(
  t: Translate,
  item: { kind: OpenItemKind; number: string; date: string },
  locale: string,
): string {
  if (item.number !== "") {
    return itemName(t, item);
  }
  const kind = t(OPEN_KIND_WORDS[item.kind]);
  return t("openItem.dated", { kind, date: formatDate(item.date, locale) });
}

/**
 * What an item goes by in a list that gives no more of it: a document by its number, and
 * anything else by its name alone.
 */
export function itemLabel(
  t: Translate,
  item: { kind: OpenItemKind; number: string; date: string; invoice: string | null },
  locale: string,
): string {
  return item.invoice !== null && item.number !== "" ? item.number : itemNameAlone(t, item, locale);
}

/** Whether decimal text is nought, whatever its sign and places. */
export function isNought(amount: string): boolean {
  return /^-?0*\.?0*$/.test(amount);
}

/**
 * An amount to go in a line of words. It names its currency where that is not the one the
 * page's own figures are in, and the two are kept together on one line.
 */
export function amountWords(
  amount: string,
  currency: CommodityView,
  page: CommodityView,
  locale: string,
): string {
  const { text } = formatAmount(amount, currency, { locale });
  return currency.id === page.id ? text : `${text}\u00a0${currency.code}`;
}

/** Where an item stands: settled, a credit waiting, overdue by so many days, or not yet due. */
export function OpenItemStatus(props: { item: OpenItemView }) {
  const t = useT();
  const { item } = props;
  let look: { icon: IconName; words: string; tone: string };
  if (isNought(item.open)) {
    look = {
      icon: "checkCircle",
      words: t("openItem.status.settled"),
      tone: "status status-positive",
    };
  } else if (item.open.startsWith("-")) {
    look = { icon: "payment", words: t("openItem.status.credit"), tone: "status" };
  } else if (item.overdue) {
    look = {
      icon: "warning",
      words: t("openItem.status.overdue", { days: item.daysOverdue }),
      tone: "status status-warning",
    };
  } else {
    look = { icon: "history", words: t("openItem.status.due"), tone: "status" };
  }
  return (
    <span className={look.tone}>
      <Icon name={look.icon} size={18} />
      {look.words}
    </span>
  );
}

/** An item's name, opening its document's page where it has one. */
export function ItemLink(props: {
  item: { kind: OpenItemKind; number: string; invoice: string | null };
}) {
  const t = useT();
  const { item } = props;
  const name = itemName(t, item);
  if (!item.invoice) {
    return name;
  }
  return (
    <Link to="/business/invoice/$id" params={{ id: item.invoice }}>
      {name}
    </Link>
  );
}

/** A list of open items, in a table. */
export function OpenItemsTable(props: {
  items: readonly OpenItemView[];
  /** What the figures over the table are in: an item in any other currency says which. */
  currency: CommodityView;
  caption: string;
}) {
  const t = useT();
  const locale = readerLocale();
  return (
    <TableScroll>
      <table className="table open-items-table">
        <caption className="sr-only">{props.caption}</caption>
        <thead>
          <tr>
            <th scope="col">{t("openItems.column.number")}</th>
            <th scope="col">{t("openItems.column.date")}</th>
            <th scope="col">{t("openItems.column.due")}</th>
            <th scope="col" className="num">
              {t("openItems.column.amount")}
            </th>
            <th scope="col" className="num">
              {t("openItems.column.open")}
            </th>
            <th scope="col">{t("openItems.column.status")}</th>
          </tr>
        </thead>
        <tbody>
          {props.items.map((item) => (
            <tr key={`${item.transaction}-${item.account.id}`} className="table-row-h">
              <td>
                <span className="item-name">
                  <ItemLink item={item} />
                </span>
                {/* A payment's words, unless they only repeat who it is with. */}
                {item.description !== "" &&
                  item.invoice === null &&
                  item.description !== item.contactName && (
                    <span className="muted"> · {item.description}</span>
                  )}
              </td>
              <td className="invoice-date">{formatDate(item.date, locale)}</td>
              <td className="invoice-date">
                {item.dueDate ? formatDate(item.dueDate, locale) : ""}
              </td>
              <td className="num">
                <Figure
                  amount={item.amount}
                  commodity={item.currency}
                  showCode={item.currency.id !== props.currency.id}
                />
              </td>
              <td className="num">
                <Figure
                  amount={item.open}
                  commodity={item.currency}
                  showCode={item.currency.id !== props.currency.id}
                />
              </td>
              <td>
                <OpenItemStatus item={item} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableScroll>
  );
}
