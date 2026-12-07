// Turning message ids into words.

import { type I18n, setupI18n } from "@lingui/core";
import { compileMessage } from "@lingui/message-utils/compileMessage";
import { useLingui } from "@lingui/react";
import { useCallback } from "react";
import type { Reversible } from "../engine";
import { toEngineError } from "../engine";
import { readerLocale } from "../format/amount";
import { formatDate } from "../format/entry";
import { english, isMessageId, type MessageId } from "./en";

export type { MessageId } from "./en";

/** Fills in a message. Typed so that an id that does not exist will not compile. */
export type Translate = (id: MessageId, values?: Record<string, string | number>) => string;

export function createI18n(): I18n {
  const i18n = setupI18n();
  // The catalogue holds ICU messages as written. Compile them as they are first used.
  i18n.setMessagesCompiler(compileMessage);
  i18n.load("en", english);
  i18n.activate("en");
  return i18n;
}

export function useT(): Translate {
  const { i18n } = useLingui();
  return useCallback((id, values) => i18n._(id, values), [i18n]);
}

/** The message under `id` if the catalogue has one, and `fallback` if not. */
export function translateOr(
  t: Translate,
  id: string,
  fallback: string,
  values?: Record<string, string | number>,
): string {
  return isMessageId(id) ? t(id, values) : fallback;
}

/** Words for a recorded action, such as: Post transaction “Weekly shop”. */
export function describeAction(
  t: Translate,
  action: Pick<Reversible, "command" | "detail">,
): string {
  const id = `action.${action.command}`;
  // A keeping period's detail is the kind of document, as its code.
  const kind = `keeping.kindsLower.${action.detail}`;
  const detail = action.command === "retention.set" && isMessageId(kind) ? t(kind) : action.detail;
  return isMessageId(id) ? t(id, { detail }) : t("action.unknown", { command: action.command });
}

/**
 * Words for a failure. The engine sends a code and its particulars; where the catalogue
 * has a sentence for the code, that is used, and otherwise the engine's own English.
 */
export function describeError(t: Translate, error: unknown): string {
  const failure = toEngineError(error);
  const id = `error.${failure.code}`;
  const details: Record<string, string> = { ...failure.details };
  // A day the engine names is shown the reader's way.
  if (details.date !== undefined && /^\d{4}-\d{2}-\d{2}$/.test(details.date)) {
    details.date = formatDate(details.date, readerLocale());
  }
  return isMessageId(id) ? t(id, { ...details, message: failure.message }) : failure.message;
}
