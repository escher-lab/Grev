// Turning message ids into words.

import { type I18n, setupI18n } from "@lingui/core";
import { compileMessage } from "@lingui/message-utils/compileMessage";
import { useLingui } from "@lingui/react";
import { useCallback } from "react";
import type { AccountUse, Reversible } from "../engine";
import { toEngineError } from "../engine";
import { formatDecimal, readerLocale } from "../format/amount";
import { formatDate, listOf } from "../format/entry";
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

/** Words for something an e-invoice needs, such as `seller_phone` or `line_tax:3`. */
export function einvoiceField(t: Translate, field: string): string {
  const [name, given = ""] = field.trim().split(":", 2);
  const id = `einvoice.field.${name}`;
  if (!isMessageId(id)) {
    return field;
  }
  // Tax codes come separated by spaces, and are listed as a sentence lists them.
  const codes = given.split(" ").filter((code) => code !== "");
  return t(id, { codes: listOf(codes, readerLocale()), count: codes.length, line: given });
}

/**
 * What is open with a contact, as a sentence names it where nothing beside it tells it apart: a
 * document by its number, and anything else by what it is, with its number or, where it has
 * none, its day. “INV-2027-0012”, “payment 1042”, “the payment of 01/11/2027”.
 */
export function describeItem(
  t: Translate,
  item: { kind: string; number: string; date: string },
  locale: string,
): string {
  const { kind, number } = item;
  return number === ""
    ? t("openItem.said.dated", { kind, date: formatDate(item.date, locale) })
    : t("openItem.said", { kind, number });
}

/** What can use an account, in the order a sentence lists it. */
const ACCOUNT_USES: readonly AccountUse[] = [
  "transactions",
  "accounts",
  "statements",
  "lines",
  "reconciliations",
  "rules",
  "schedules",
  "budgets",
  "documents",
  "contacts",
  "tax_rates",
  "business",
  "reports",
];

/** What uses an account, each kind with how many: “38 transactions and 2 rules”. */
export function describeUses(
  t: Translate,
  uses: readonly { kind: AccountUse; count: number }[],
): string {
  return listOf(
    uses.map(({ kind, count }) => t(`accountUse.${kind}` as const, { count })),
    readerLocale(),
  );
}

/** What an id looks like, as the engine writes one. */
const ID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;

/**
 * Words for a failure. The engine sends a code and its particulars; where the catalogue
 * has a sentence for the code, that is used, and otherwise the engine's own English.
 */
export function describeError(t: Translate, error: unknown): string {
  const failure = toEngineError(error);
  const id = `error.${failure.code}`;
  const details: Record<string, string> = { ...failure.details };
  // A day the engine names is shown the reader's way.
  for (const key of ["date", "on"]) {
    const value = details[key];
    if (value !== undefined && /^\d{4}-\d{2}-\d{2}$/.test(value)) {
      details[key] = formatDate(value, readerLocale());
    }
  }
  // What more would be set against than is open, which may have no number to be named by.
  if (failure.code === "payment.exceeds") {
    const { kind = "", number = "", date = "" } = failure.details;
    details.item = describeItem(t, { kind, number, date }, readerLocale());
  }
  // The screens name an account, a security or a currency by its id, which would say nothing to a
  // reader.
  if (failure.code === "account.not_found" || failure.code === "commodity.not_found") {
    details.byId = String(ID.test(details.reference ?? details.code ?? ""));
  }
  // What uses an account comes as each kind's code with how many.
  if (failure.code.startsWith("account.in_use")) {
    details.uses = describeUses(
      t,
      ACCOUNT_USES.map((kind) => ({ kind, count: Number(failure.details[kind] ?? 0) })).filter(
        (use) => use.count > 0,
      ),
    );
  }
  if (failure.code === "account.not_empty" && details.balance !== undefined) {
    details.balance = formatDecimal(details.balance, readerLocale()).text;
  }
  // What an e-invoice still needs, each by its code, put in words and listed as a sentence does.
  // An issued document keeps what it went out without, which only a new one can carry.
  if (failure.code === "einvoice.missing" && details.fields !== undefined) {
    const words = (codes: string) =>
      listOf(
        codes
          .split(",")
          .filter((field) => field.trim() !== "")
          .map((field) => einvoiceField(t, field)),
        readerLocale(),
      );
    details.fields = words(details.fields);
    if (details.kept !== undefined && details.kept.trim() !== "") {
      const kept = t("einvoice.missingKept", { ...details, kept: words(details.kept) });
      return details.fields === ""
        ? kept
        : `${kept} ${t("einvoice.missingAlso", { fields: details.fields })}`;
    }
  }
  return isMessageId(id) ? t(id, { ...details, message: failure.message }) : failure.message;
}
