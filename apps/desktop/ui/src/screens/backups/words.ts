// What is said of a book's copies: when and why each was made, and what it holds.

import type { BackupView } from "../../engine";
import { formatMoment } from "../../format/amount";
import type { Translate } from "../../i18n";
import { fileSize } from "../documents/words";

/** Whether a book can be taken back to a copy, or made from it. */
export function canChoose(copy: BackupView): boolean {
  return copy.readable && !copy.asNow;
}

/** A copy by when it was made, which is how it is known. */
export function copyName(copy: BackupView, locale: string): string {
  return formatMoment(copy.madeAt, locale);
}

/** Why a copy was made and what it holds: “Made by itself · 1,204 transactions · 2.4 MB”. */
export function copyLine(t: Translate, copy: BackupView, locale: string): string {
  return [
    t("copy.reason", { reason: copy.reason }),
    ...(copy.transactions === null ? [] : [t("copy.transactions", { count: copy.transactions })]),
    fileSize(t, copy.kilobytes * 1024, locale),
  ].join(" · ");
}

/** What else there is to know of a copy before it is chosen, or why it cannot be. */
export function copyNote(t: Translate, copy: BackupView): string | null {
  if (!copy.readable) {
    return t("copy.unreadable");
  }
  if (copy.asNow) {
    return t("copy.asNow");
  }
  return copy.olderVersion ? t("copy.older") : null;
}
