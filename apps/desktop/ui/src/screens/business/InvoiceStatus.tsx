// Where a business document stands, as an icon and a word, never by colour alone: a draft,
// issued or entered, sent, overdue, settled or cancelled; for a quote, accepted, declined or
// expired; and for a template, repeating.

import { Icon, type IconName } from "../../components/Icon";
import type { InvoiceKind, InvoiceState } from "../../engine";
import { type MessageId, useT } from "../../i18n";

export type DocumentStatus =
  | "draft"
  | "issued"
  | "entered"
  | "sent"
  | "overdue"
  | "settled"
  | "cancelled"
  | "accepted"
  | "declined"
  | "expired"
  | "repeating";

/** Whether the business issues a kind of document, rather than enters it. */
export function issuedKind(kind: InvoiceKind): boolean {
  return kind === "invoice" || kind === "credit_note" || kind === "quote" || kind === "template";
}

/** Whether issuing or entering a kind posts to the books: a quote and a template never do. */
export function posts(kind: InvoiceKind): boolean {
  return kind !== "quote" && kind !== "template";
}

/** What a document's state, what is open on it and its due date make it. */
export function statusOf(document: {
  kind: InvoiceKind;
  state: InvoiceState;
  overdue: boolean;
  sent: boolean;
  open: string;
}): DocumentStatus {
  if (document.kind === "template") {
    return "repeating";
  }
  if (document.state === "draft") {
    return "draft";
  }
  if (document.kind === "quote") {
    // A quote asks for nothing: it is answered, or runs out after the date it is good until.
    if (document.state === "accepted" || document.state === "declined") {
      return document.state;
    }
    return document.overdue ? "expired" : document.sent ? "sent" : "issued";
  }
  if (document.state === "cancelled") {
    return "cancelled";
  }
  if (Number(document.open) === 0) {
    return "settled";
  }
  if (document.overdue) {
    return "overdue";
  }
  if (document.sent) {
    return "sent";
  }
  return issuedKind(document.kind) ? "issued" : "entered";
}

const LOOKS: Record<DocumentStatus, { icon: IconName; word: MessageId; tone: string }> = {
  draft: { icon: "edit", word: "invoice.status.draft", tone: "status" },
  issued: { icon: "document", word: "invoice.status.issued", tone: "status" },
  entered: { icon: "document", word: "invoice.status.entered", tone: "status" },
  sent: { icon: "check", word: "invoice.status.sent", tone: "status status-positive" },
  overdue: { icon: "warning", word: "invoice.status.overdue", tone: "status status-warning" },
  settled: { icon: "checkCircle", word: "invoice.status.settled", tone: "status status-positive" },
  cancelled: { icon: "close", word: "invoice.status.cancelled", tone: "status" },
  accepted: {
    icon: "checkCircle",
    word: "invoice.status.accepted",
    tone: "status status-positive",
  },
  declined: { icon: "close", word: "invoice.status.declined", tone: "status" },
  expired: { icon: "warning", word: "invoice.status.expired", tone: "status status-warning" },
  repeating: { icon: "repeat", word: "invoice.status.repeating", tone: "status" },
};

export function InvoiceStatus(props: { status: DocumentStatus }) {
  const t = useT();
  const look = LOOKS[props.status];
  return (
    <span className={look.tone}>
      <Icon name={look.icon} size={18} />
      {t(look.word)}
    </span>
  );
}

/** A kind of document, in words. */
export const KIND_WORDS: Record<InvoiceKind, MessageId> = {
  invoice: "invoice.kind.invoice",
  credit_note: "invoice.kind.credit_note",
  quote: "invoice.kind.quote",
  template: "invoice.kind.template",
  bill: "invoice.kind.bill",
  supplier_credit: "invoice.kind.supplier_credit",
  voucher: "invoice.kind.voucher",
};
