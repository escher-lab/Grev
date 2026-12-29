// How documents are put into words: their kinds, where they stand, what sort of file each
// is, and what came of adding some.

import { Icon, type IconName } from "../../components/Icon";
import type {
  DocumentKind,
  DocumentReadingView,
  DocumentState,
  FieldName,
  ReadingStatus,
  ReviewStatus,
} from "../../engine";
import { type MessageId, type Translate, translateOr } from "../../i18n";
import type { Added } from "./data";

export const KIND_NAMES: Record<DocumentKind, MessageId> = {
  receipt: "document.kind.receipt",
  invoice: "document.kind.invoice",
  credit_note: "document.kind.credit_note",
  statement: "document.kind.statement",
  contract: "document.kind.contract",
  other: "document.kind.other",
};

const STATES: Record<DocumentState, { icon: IconName; word: MessageId; tone: string }> = {
  waiting: { icon: "inbox", word: "document.state.waiting", tone: "" },
  filed: { icon: "checkCircle", word: "document.state.filed", tone: "status-positive" },
  superseded: { icon: "restore", word: "document.state.superseded", tone: "" },
};

/** Where a document stands, as an icon and a word. */
export function DocumentStatus({ state, t }: { state: DocumentState; t: Translate }) {
  const shown = STATES[state];
  return (
    <span className={`status ${shown.tone}`.trim()}>
      <Icon name={shown.icon} size={18} />
      {t(shown.word)}
    </span>
  );
}

const READING: Partial<Record<ReadingStatus, { icon: IconName; word: MessageId; tone: string }>> = {
  waiting: { icon: "history", word: "documents.reading.waiting", tone: "" },
  reading: { icon: "eye", word: "documents.reading.reading", tone: "" },
  failed: { icon: "warning", word: "documents.reading.failed", tone: "status-warning" },
};

/**
 * How far reading a document has got, as an icon and a word, while it waits, is being read,
 * or could not be read. A document read, or with nothing to read, shows nothing.
 */
export function ReadingMark({ status, t }: { status: ReadingStatus; t: Translate }) {
  const shown = READING[status];
  if (!shown) {
    return null;
  }
  return (
    <span className={`status reading-mark ${shown.tone}`.trim()}>
      <Icon name={shown.icon} size={18} />
      {t(shown.word)}
    </span>
  );
}

export const REVIEW_NAMES: Record<ReviewStatus, MessageId> = {
  matches: "review.status.matches",
  check: "review.status.check",
  ready: "review.status.ready",
  needs_details: "review.status.needs_details",
  reading: "review.status.reading",
  unreadable: "review.status.unreadable",
};

const REVIEW: Record<ReviewStatus, { icon: IconName; tone: string }> = {
  matches: { icon: "link", tone: "status-positive" },
  check: { icon: "question", tone: "" },
  ready: { icon: "plus", tone: "" },
  needs_details: { icon: "edit", tone: "status-warning" },
  reading: { icon: "eye", tone: "" },
  unreadable: { icon: "warning", tone: "status-warning" },
};

/** Where a document waiting to be reviewed stands, as an icon and a word. */
export function ReviewMark({ status, t }: { status: ReviewStatus; t: Translate }) {
  const shown = REVIEW[status];
  return (
    <span className={`status ${shown.tone}`.trim()}>
      <Icon name={shown.icon} size={18} />
      {t(REVIEW_NAMES[status])}
    </span>
  );
}

/** The name of each field a review shows, as its label. */
export const FIELD_LABELS: Record<FieldName, MessageId> = {
  issuedOn: "document.field.issuedOn",
  dueOn: "document.field.dueOn",
  supplier: "document.field.supplier",
  number: "document.field.number",
  total: "document.field.total",
  tax: "document.field.tax",
};

/** Whether a document has not been read because none can be: the reading helper, which strangers'
 * files are kept to, could not be locked in. */
export function readingOff(reading: DocumentReadingView): boolean {
  return reading.status === "not_read" && reading.code === "reader.not_locked";
}

/** Why a document could not be read, in words. */
export function readingReason(t: Translate, code: string | null): string {
  const reason = code ?? "";
  return translateOr(
    t,
    `document.reading.why.${reason}`,
    t("document.reading.why.other", { code: reason }),
  );
}

/** What sort of file a document is, in a word or two. */
export function fileKind(t: Translate, mediaType: string): string {
  if (mediaType === "application/pdf") {
    return t("document.type.pdf");
  }
  if (mediaType.startsWith("image/")) {
    return t("document.type.picture");
  }
  switch (mediaType) {
    case "application/xml":
      return t("document.type.xml");
    case "application/x-ofx":
    case "application/x-qif":
    case "text/csv":
    case "text/x-mt940":
      return t("document.type.bankFile");
    default:
      return t("document.type.text");
  }
}

/** A file's size in the reader's terms: bytes, kilobytes or megabytes. */
export function fileSize(t: Translate, bytes: number, locale: string): string {
  const format = (value: number) =>
    new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(value);
  if (bytes < 1024) {
    return t("document.size.bytes", { size: format(bytes) });
  }
  if (bytes < 1024 * 1024) {
    return t("document.size.kilobytes", { size: format(bytes / 1024) });
  }
  if (bytes < 1024 * 1024 * 1024) {
    return t("document.size.megabytes", { size: format(bytes / (1024 * 1024)) });
  }
  return t("document.size.gigabytes", { size: format(bytes / (1024 * 1024 * 1024)) });
}

/** Why a file was not kept, in words. */
export function refusalOf(t: Translate, code: string): string {
  switch (code) {
    case "document.unsupported":
      return t("document.refused.unsupported");
    case "document.too_large":
      return t("document.refused.tooLarge");
    case "document.empty":
      return t("document.refused.empty");
    default:
      return t("document.refused.unreadable");
  }
}

/** One sentence for what came of adding files, for the status line. */
export function addedSentence(t: Translate, added: Added): string {
  const parts: string[] = [];
  if (added.added.length > 0) {
    parts.push(t("document.added", { count: added.added.length }));
  }
  for (const duplicate of added.duplicates) {
    // One whose own file was missing has it again.
    const words = duplicate.putBack ? "document.putBack" : "document.duplicate";
    parts.push(t(words, { file: duplicate.fileName, title: duplicate.title }));
  }
  for (const refused of added.refused) {
    parts.push(t("document.refused", { file: refused.fileName, why: refusalOf(t, refused.code) }));
  }
  return parts.length > 0 ? parts.join(" ") : t("document.nothingAdded");
}
