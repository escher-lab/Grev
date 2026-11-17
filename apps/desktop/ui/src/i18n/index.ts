// Turning message ids into words.

import { type I18n, setupI18n } from "@lingui/core";
import { compileMessage } from "@lingui/message-utils/compileMessage";
import { useLingui } from "@lingui/react";
import { useCallback } from "react";
import type { Reversible } from "../engine";
import { toEngineError } from "../engine";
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
export function describeAction(t: Translate, action: Reversible): string {
  const id = `action.${action.command}`;
  return isMessageId(id)
    ? t(id, { detail: action.detail })
    : t("action.unknown", { command: action.command });
}

/**
 * Words for a failure. The engine sends a code and its particulars; where the catalogue
 * has a sentence for the code, that is used, and otherwise the engine's own English.
 */
export function describeError(t: Translate, error: unknown): string {
  const failure = toEngineError(error);
  const id = `error.${failure.code}`;
  return isMessageId(id)
    ? t(id, { ...failure.details, message: failure.message })
    : failure.message;
}
