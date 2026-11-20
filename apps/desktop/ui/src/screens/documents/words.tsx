// How documents are put into words: their kinds, where they stand, what sort of file each
// is, and what came of adding some.

import { Icon, type IconName } from "../../components/Icon";
import type { DocumentKind, DocumentState } from "../../engine";
import type { MessageId, Translate } from "../../i18n";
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
  return t("document.size.megabytes", { size: format(bytes / (1024 * 1024)) });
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
    parts.push(t("document.duplicate", { file: duplicate.fileName, title: duplicate.title }));
  }
  for (const refused of added.refused) {
    parts.push(t("document.refused", { file: refused.fileName, why: refusalOf(t, refused.code) }));
  }
  return parts.length > 0 ? parts.join(" ") : t("document.nothingAdded");
}
