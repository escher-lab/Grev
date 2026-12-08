// Recording a payment, or changing one: who it is with, what it is, the money and the account
// it went through, and what it settles. The engine proposes what it settles: an item the money
// matches exactly first, then the oldest due as far as the money goes, taking an early-payment
// discount where the date earns one. Each share can be changed, and what is not set against
// anything waits on account, as a credit. Opened from a statement line in the inbox, the line's
// date, amount and account are the payment's, and recording it enters the line.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import type {
  CommodityView,
  ContactSummary,
  PaymentDraftItem,
  PaymentDraftQuery,
  PaymentDraftView,
  PaymentKind,
  PaymentShare,
  RecordPayment,
} from "../../engine";
import { readerLocale } from "../../format/amount";
import { canonical, evaluateFigure, formatDate, numberMarks, toMinor } from "../../format/entry";
import { type MessageId, useT } from "../../i18n";
import { itemName } from "./openItems";
import { DrawerHead, ProblemNote, SideDrawer } from "./parts";

/** How the drawer opens: as much as is known of the payment to be recorded or changed. */
export interface PaymentStart {
  /** The contact, by id. */
  contact?: string;
  kind?: PaymentKind;
  /** Items to settle first, by transaction, such as the document it was opened from. */
  items?: readonly string[];
  /** A statement line waiting in the inbox that the payment is to be. */
  line?: string;
  /** For a change: the payment's transaction. */
  transaction?: string;
}

export function PaymentDrawer(props: {
  start: PaymentStart | null;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.start !== null} onClose={props.onClose} widest>
      {props.start && (
        <PaymentForm start={props.start} onClose={props.onClose} onDone={props.onDone} />
      )}
    </SideDrawer>
  );
}

/** The kinds of payment a contact can have: a customer pays and is refunded; a supplier or an
 * employee is paid and refunds. */
export function kindsFor(contact: ContactSummary | undefined): PaymentKind[] {
  const kinds: PaymentKind[] = [];
  if (!contact || contact.customer) {
    kinds.push("received", "refund_to_them");
  }
  if (!contact || contact.supplier || contact.employee) {
    kinds.push("paid", "refund_from_them");
  }
  return kinds;
}

/** Whether the money comes in: a customer's payment, or a supplier's refund. */
function comesIn(kind: PaymentKind): boolean {
  return kind === "received" || kind === "refund_from_them";
}

/** Canonical decimal text as a person types it: the reader's decimal mark, no grouping. */
function entryText(amount: string, locale: string): string {
  return amount.replace(".", numberMarks(locale).decimal);
}

/** A rate as decimal text, without the noughts a fixed number of places leaves at its end. */
function trimmed(decimal: string): string {
  return decimal.includes(".") ? decimal.replace(/0+$/, "").replace(/\.$/, "") : decimal;
}

/** `minor` at `from` places, in a currency of `to` places, at `rate`, half away from nought. */
function converted(minor: bigint, from: number, to: number, rate: string): bigint | null {
  const match = /^(\d*)(?:\.(\d*))?$/.exec(rate);
  if (!match) {
    return null;
  }
  const fraction = match[2] ?? "";
  const numerator = BigInt(`${match[1] || "0"}${fraction}`) * 10n ** BigInt(to);
  const denominator = 10n ** BigInt(fraction.length) * 10n ** BigInt(from);
  const scaled = minor * numerator;
  const magnitude = scaled < 0n ? -scaled : scaled;
  const rounded = (magnitude * 2n + denominator) / (2n * denominator);
  return scaled < 0n ? -rounded : rounded;
}

/** A share as the person left it: the figure typed, and whether its discount is taken. */
interface ShareEdit {
  text: string;
  take: boolean;
}

function PaymentForm(props: {
  start: PaymentStart;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const ids = {
    contact: useId(),
    kind: useId(),
    date: useId(),
    account: useId(),
    amount: useId(),
    writeOff: useId(),
    rate: useId(),
    number: useId(),
    description: useId(),
  };
  const { start } = props;
  const editing = start.transaction !== undefined;

  const contacts = useQuery({
    queryKey: keys.contacts("", "", false),
    queryFn: () => engine.contacts({ search: "", inactive: false }),
  });
  const line = useQuery({
    queryKey: keys.inboxLine(start.line ?? ""),
    queryFn: () => engine.inboxLine(start.line ?? ""),
    enabled: start.line !== undefined,
  });

  const [contact, setContact] = useState(start.contact ?? "");
  const [chosenKind, setKind] = useState<PaymentKind>(start.kind ?? "received");
  // Each detail is the engine's proposal until it is typed: null stands for "as proposed".
  const [date, setDate] = useState<string | null>(null);
  const [account, setAccount] = useState<string | null>(null);
  const [amountText, setAmountText] = useState<string | null>(null);
  // The amount last typed that could be read, which the proposal is made for.
  const [amount, setAmount] = useState<string | null>(null);
  const [shares, setShares] = useState<Record<string, ShareEdit> | null>(null);
  const [writeOffText, setWriteOffText] = useState("");
  const [rateText, setRateText] = useState<string | null>(null);
  const [number, setNumber] = useState<string | null>(null);
  const [description, setDescription] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  const listed = contacts.data?.contacts ?? [];
  const chosen = listed.find((candidate) => candidate.id === contact);
  const kinds = kindsFor(chosen);
  const kind = kinds.includes(chosenKind) ? chosenKind : (kinds[0] ?? "received");

  const request: PaymentDraftQuery = {
    contact,
    kind,
    items: [...(start.items ?? [])],
    ...(date !== null && { date }),
    ...(amount !== null && { amount }),
    ...(account !== null && { account }),
    ...(start.transaction !== undefined && { transaction: start.transaction }),
    ...(start.line !== undefined && { line: start.line }),
  };
  const draftQuery = useQuery({
    queryKey: keys.paymentDraft(JSON.stringify(request)),
    queryFn: () => engine.paymentDraft(request),
    enabled: contact !== "",
    // The last proposal stays while the next is worked out, so the form never empties under
    // the person typing in it.
    placeholderData: (previous) => previous,
  });
  const draft = contact === "" ? undefined : draftQuery.data;

  const accountId = account ?? draft?.account?.id ?? "";
  const moneyCurrency: CommodityView | undefined =
    draft?.accounts.find((candidate) => candidate.id === accountId)?.commodity ??
    draft?.currency ??
    undefined;
  const owed = draft?.currency ?? undefined;
  const fromLine = start.line !== undefined;

  /** Reads an amount typed, at the money account's places, and proposes again for it. */
  function typeAmount(text: string, scale = moneyCurrency?.scale ?? 2) {
    setAmountText(text);
    const read = text.trim() === "" ? null : evaluateFigure(text, scale, locale);
    if (read !== null && !read.startsWith("-")) {
      setAmount(read);
      setShares(null);
    }
  }

  // --- what the form now says, in figures ----------------------------------------------

  const amountToSave =
    amountText === null
      ? (draft?.amount ?? null)
      : evaluateFigure(amountText, moneyCurrency?.scale ?? 2, locale);
  const amountInvalid =
    amountText !== null && (amountToSave === null || amountToSave.startsWith("-"));
  const proposal: Record<string, ShareEdit> = Object.fromEntries(
    (draft?.items ?? []).map((item) => [
      item.item.transaction,
      { text: item.share === "" ? "" : entryText(item.share, locale), take: item.takeDiscount },
    ]),
  );
  const current = shares ?? proposal;
  const scale = owed?.scale ?? 2;

  function shareOf(item: PaymentDraftItem): { minor: bigint | null; take: boolean } {
    const edit = current[item.item.transaction] ?? { text: "", take: false };
    if (edit.text.trim() === "") {
      return { minor: 0n, take: false };
    }
    const read = evaluateFigure(edit.text, scale, locale);
    const minor = read === null ? null : toMinor(read, scale);
    return { minor: minor !== null && minor < 0n ? null : minor, take: edit.take };
  }

  let sharedMinor = 0n;
  let discountMinor = 0n;
  let sharesValid = true;
  for (const item of draft?.items ?? []) {
    const share = shareOf(item);
    if (share.minor === null) {
      sharesValid = false;
      continue;
    }
    sharedMinor += share.minor;
    if (share.take && share.minor > 0n && item.discount !== "") {
      discountMinor += toMinor(item.discount, scale) ?? 0n;
    }
  }
  const writeOffRead =
    writeOffText.trim() === "" ? "" : evaluateFigure(writeOffText, scale, locale);
  const writeOffMinor =
    writeOffRead === null || writeOffRead === "" ? 0n : toMinor(writeOffRead, scale);
  const writeOffInvalid = writeOffRead === null || (writeOffMinor !== null && writeOffMinor < 0n);
  const otherCurrency =
    moneyCurrency !== undefined && owed !== undefined && moneyCurrency.id !== owed.id;
  const rateTyped =
    rateText === null || rateText.trim() === "" ? null : evaluateFigure(rateText, 10, locale);
  const rateInvalid = rateText !== null && rateText.trim() !== "" && rateTyped === null;
  const rate = rateTyped !== null ? trimmed(rateTyped) : (draft?.rate ?? null);
  let paidOwed: bigint | null = null;
  if (amountToSave !== null && moneyCurrency !== undefined) {
    const paidMinor = toMinor(amountToSave, moneyCurrency.scale);
    if (paidMinor !== null) {
      paidOwed = !otherCurrency
        ? paidMinor
        : rate === null
          ? null
          : converted(paidMinor, moneyCurrency.scale, scale, rate);
    }
  }
  const onAccount =
    paidOwed !== null && sharesValid && writeOffMinor !== null
      ? paidOwed + discountMinor + writeOffMinor - sharedMinor
      : null;
  const over = onAccount !== null && onAccount < 0n;

  const ready =
    draft !== undefined &&
    !draftQuery.isPlaceholderData &&
    !draftQuery.isFetching &&
    draft.problem === null &&
    accountId !== "" &&
    amountToSave !== null &&
    !amountInvalid &&
    sharesValid &&
    !writeOffInvalid &&
    !rateInvalid &&
    !over;

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!ready || draft === undefined || amountToSave === null) {
      return;
    }
    const paid: PaymentShare[] = [];
    for (const item of draft.items) {
      const share = shareOf(item);
      if (share.minor === null || share.minor === 0n) {
        continue;
      }
      paid.push({
        item: item.item.transaction,
        amount: canonical(share.minor, scale),
        discount: share.take && item.discount !== "" ? item.discount : "",
      });
    }
    const payment: RecordPayment = {
      contact,
      kind,
      date: date ?? draft.date,
      account: accountId,
      amount: amountToSave,
      ...(draft.owedAccount !== null && { owedAccount: draft.owedAccount.id }),
      shares: paid,
      writeOff: writeOffRead ?? "",
      ...(otherCurrency && rateTyped !== null && { rate: trimmed(rateTyped) }),
      number: number ?? draft.number,
      description: description ?? draft.description,
      ...(start.line !== undefined && { line: start.line }),
    };
    setProblem(null);
    setBusy(true);
    try {
      if (start.transaction !== undefined) {
        await engine.dispatch({ type: "editPayment", transaction: start.transaction, payment });
      } else {
        await engine.dispatch({ type: "recordPayment", ...payment });
      }
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(
        t(editing ? "paymentDrawer.edited" : "paymentDrawer.recorded", {
          name: draft.contact.name,
        }),
      );
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const money = (minor: bigint) =>
    owed ? <Figure amount={canonical(minor, scale)} commodity={owed} withSymbol /> : null;
  const lineView = line.data?.row;

  return (
    <>
      <DrawerHead
        title={t(editing ? "paymentDrawer.title.edit" : "paymentDrawer.title.new")}
        onClose={props.onClose}
      />
      <form id={formId} className="body payment-form" onSubmit={save}>
        {fromLine && lineView && (
          <p className="banner" role="note">
            <Icon name="inbox" />
            <span>
              {t("paymentDrawer.line", {
                payee: lineView.payee || lineView.memo,
                amount: entryText(lineView.amount.replace("-", ""), locale),
                date: formatDate(lineView.date, locale),
              })}
            </span>
          </p>
        )}
        {contacts.data && listed.length === 0 ? (
          <div className="banner banner-warning" role="status">
            <Icon name="warning" />
            <span>{t("paymentDrawer.contact.none")}</span>
          </div>
        ) : (
          <div className="form-row">
            <div className="field">
              <label htmlFor={ids.contact}>{t("paymentDrawer.contact")}</label>
              <select
                id={ids.contact}
                // biome-ignore lint/a11y/noAutofocus: the drawer was opened to fill this in.
                autoFocus={!editing}
                disabled={editing}
                value={contact}
                onChange={(event) => {
                  setContact(event.target.value);
                  setShares(null);
                }}
              >
                {contact === "" && <option value="">{t("paymentDrawer.contact.choose")}</option>}
                {listed.map((candidate) => (
                  <option key={candidate.id} value={candidate.id}>
                    {candidate.name}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label htmlFor={ids.kind}>{t("paymentDrawer.kind")}</label>
              <select
                id={ids.kind}
                value={kind}
                onChange={(event) => {
                  setKind(event.target.value as PaymentKind);
                  setShares(null);
                }}
              >
                {kinds.map((each) => (
                  <option key={each} value={each}>
                    {t(`paymentDrawer.kind.${each}` as MessageId)}
                  </option>
                ))}
              </select>
            </div>
          </div>
        )}

        {contact !== "" && !draft && (
          <p className="muted" role="status">
            {t("paymentDrawer.working")}
          </p>
        )}

        {draft && (
          <>
            <div className="form-row">
              <div className="field">
                <label htmlFor={ids.date}>{t("paymentDrawer.date")}</label>
                <input
                  id={ids.date}
                  type="date"
                  required
                  value={date ?? draft.date}
                  onChange={(event) => {
                    setDate(event.target.value === "" ? null : event.target.value);
                    setShares(null);
                  }}
                />
              </div>
              {!fromLine && (
                <div className="field">
                  <label htmlFor={ids.account}>
                    {t(comesIn(kind) ? "paymentDrawer.account.in" : "paymentDrawer.account.out")}
                  </label>
                  <select
                    id={ids.account}
                    value={accountId}
                    onChange={(event) => {
                      const next = event.target.value;
                      setAccount(next);
                      // The amount typed is read again at the new account's places.
                      const scaleThere = draft.accounts.find((candidate) => candidate.id === next)
                        ?.commodity.scale;
                      if (amountText !== null && scaleThere !== undefined) {
                        typeAmount(amountText, scaleThere);
                      }
                    }}
                  >
                    {accountId === "" && (
                      <option value="">{t("paymentDrawer.account.choose")}</option>
                    )}
                    {draft.accounts.map((candidate) => (
                      <option key={candidate.id} value={candidate.id}>
                        {candidate.path}
                      </option>
                    ))}
                  </select>
                </div>
              )}
              {!fromLine && (
                <div className="field payment-amount">
                  <label htmlFor={ids.amount}>{t("paymentDrawer.amount")}</label>
                  <input
                    id={ids.amount}
                    type="text"
                    inputMode="decimal"
                    autoComplete="off"
                    spellCheck={false}
                    className="num"
                    aria-invalid={amountInvalid || undefined}
                    aria-describedby={`${ids.amount}-hint`}
                    value={amountText ?? entryText(draft.amount, locale)}
                    onChange={(event) => typeAmount(event.target.value)}
                  />
                  <span
                    id={`${ids.amount}-hint`}
                    className={amountInvalid ? "field-error" : "field-hint"}
                  >
                    {amountInvalid
                      ? t("paymentDrawer.amount.invalid")
                      : t("paymentDrawer.amount.hint", { currency: moneyCurrency?.code ?? "" })}
                  </span>
                </div>
              )}
            </div>

            {otherCurrency && moneyCurrency && owed && (
              <div className="field">
                <label htmlFor={ids.rate}>{t("paymentDrawer.rate")}</label>
                <input
                  id={ids.rate}
                  type="text"
                  inputMode="decimal"
                  autoComplete="off"
                  spellCheck={false}
                  aria-invalid={rateInvalid || undefined}
                  aria-describedby={`${ids.rate}-hint`}
                  value={rateText ?? (draft.rate ? entryText(draft.rate, locale) : "")}
                  onChange={(event) => setRateText(event.target.value)}
                />
                <span id={`${ids.rate}-hint`} className="field-hint">
                  {t("paymentDrawer.rate.hint", { from: moneyCurrency.code, to: owed.code })}
                </span>
              </div>
            )}

            <ProblemNote problem={draft.problem} />

            <section className="payment-items" aria-labelledby={`${formId}-items`}>
              <h3 id={`${formId}-items`}>{t("paymentDrawer.items")}</h3>
              {draft.items.length === 0 ? (
                <p className="muted">{t("paymentDrawer.items.none")}</p>
              ) : (
                <ItemsTable
                  draft={draft}
                  current={current}
                  locale={locale}
                  onChange={(transaction, edit) => setShares({ ...current, [transaction]: edit })}
                />
              )}
              {owed && (
                <dl className="payment-summary">
                  <dt>{t("paymentDrawer.settledTotal")}</dt>
                  <dd className="num">{money(sharedMinor)}</dd>
                  {discountMinor > 0n && (
                    <>
                      <dt>{t("paymentDrawer.discountTotal")}</dt>
                      <dd className="num">{money(discountMinor)}</dd>
                    </>
                  )}
                  {onAccount !== null && !over && (
                    <>
                      <dt className="total">{t("paymentDrawer.onAccount")}</dt>
                      <dd className="num total">{money(onAccount)}</dd>
                    </>
                  )}
                </dl>
              )}
              {over && onAccount !== null && (
                <div className="banner banner-warning" role="status">
                  <Icon name="warning" />
                  <span>
                    {t("paymentDrawer.over", {
                      amount: entryText(canonical(-onAccount, scale), locale),
                    })}
                  </span>
                </div>
              )}
              {onAccount !== null && onAccount > 0n && (
                <p className="field-hint">{t("paymentDrawer.onAccount.note")}</p>
              )}
            </section>

            {(kind === "received" || kind === "paid") &&
              (draft.writeOffAccount ? (
                <div className="field">
                  <label htmlFor={ids.writeOff}>{t("paymentDrawer.writeOff")}</label>
                  <input
                    id={ids.writeOff}
                    type="text"
                    inputMode="decimal"
                    autoComplete="off"
                    spellCheck={false}
                    className="num"
                    aria-invalid={writeOffInvalid || undefined}
                    aria-describedby={`${ids.writeOff}-hint`}
                    value={writeOffText}
                    onChange={(event) => setWriteOffText(event.target.value)}
                  />
                  <span id={`${ids.writeOff}-hint`} className="field-hint">
                    {t("paymentDrawer.writeOff.hint", { account: draft.writeOffAccount.path })}
                  </span>
                </div>
              ) : (
                <p className="field-hint">{t("paymentDrawer.writeOff.noAccount")}</p>
              ))}

            <div className="form-row">
              <div className="field">
                <label htmlFor={ids.number}>{t("paymentDrawer.number")}</label>
                <input
                  id={ids.number}
                  type="text"
                  autoComplete="off"
                  aria-describedby={`${ids.number}-hint`}
                  value={number ?? draft.number}
                  onChange={(event) => setNumber(event.target.value)}
                />
                <span id={`${ids.number}-hint`} className="field-hint">
                  {t("paymentDrawer.number.hint")}
                </span>
              </div>
              <div className="field">
                <label htmlFor={ids.description}>{t("paymentDrawer.description")}</label>
                <input
                  id={ids.description}
                  type="text"
                  autoComplete="off"
                  aria-describedby={`${ids.description}-hint`}
                  value={description ?? draft.description}
                  onChange={(event) => setDescription(event.target.value)}
                />
                <span id={`${ids.description}-hint`} className="field-hint">
                  {t("paymentDrawer.description.hint")}
                </span>
              </div>
            </div>
          </>
        )}
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button type="submit" form={formId} className="btn btn-primary" disabled={busy || !ready}>
          <Icon name="payment" />
          {t(editing ? "paymentDrawer.save.edit" : "paymentDrawer.save.new")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}

/** The items a payment can settle, each with how much of it this payment settles. */
function ItemsTable(props: {
  draft: PaymentDraftView;
  current: Record<string, ShareEdit>;
  locale: string;
  onChange: (transaction: string, edit: ShareEdit) => void;
}) {
  const t = useT();
  const { draft, current, locale } = props;
  // The discount's column is there only when the date earns one on something.
  const discounts = draft.items.some((item) => item.discount !== "");
  return (
    <div className="table-scroll">
      <table className="table payment-items-table">
        <caption className="sr-only">{t("paymentDrawer.items")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("paymentDrawer.column.item")}</th>
            <th scope="col">{t("paymentDrawer.column.due")}</th>
            <th scope="col" className="num">
              {t("paymentDrawer.column.open")}
            </th>
            <th scope="col" className="num">
              {t("paymentDrawer.column.share")}
            </th>
            {discounts && <th scope="col">{t("paymentDrawer.column.discount")}</th>}
          </tr>
        </thead>
        <tbody>
          {draft.items.map((item) => {
            const key = item.item.transaction;
            const edit = current[key] ?? { text: "", take: false };
            const name = itemName(t, item.item);
            const settling = edit.text.trim() !== "" && !/^[0\s.,]*$/.test(edit.text);
            const invalid =
              edit.text.trim() !== "" &&
              evaluateFigure(edit.text, item.item.currency.scale, locale) === null;
            return (
              <tr key={key}>
                <td>
                  <label className="check">
                    <input
                      type="checkbox"
                      checked={settling}
                      aria-label={t("paymentDrawer.settle", { number: name })}
                      onChange={(event) =>
                        props.onChange(
                          key,
                          event.target.checked
                            ? {
                                text: entryText(item.settleable, locale),
                                take: item.discount !== "",
                              }
                            : { text: "", take: false },
                        )
                      }
                    />
                    <span>
                      <span className="item-name">{name}</span>
                      <span className="muted"> · {formatDate(item.item.date, locale)}</span>
                    </span>
                  </label>
                </td>
                <td className="invoice-date">
                  {item.item.dueDate ? formatDate(item.item.dueDate, locale) : ""}
                </td>
                <td className="num">
                  <Figure amount={item.settleable} commodity={item.item.currency} />
                </td>
                <td className="num">
                  <input
                    type="text"
                    inputMode="decimal"
                    autoComplete="off"
                    spellCheck={false}
                    className="num share-input"
                    aria-label={t("paymentDrawer.share", { number: name })}
                    aria-invalid={invalid || undefined}
                    value={edit.text}
                    onChange={(event) => props.onChange(key, { ...edit, text: event.target.value })}
                  />
                </td>
                {discounts && (
                  <td>
                    {item.discount !== "" && (
                      <label className="check">
                        <input
                          type="checkbox"
                          checked={edit.take}
                          disabled={!settling}
                          aria-label={t("paymentDrawer.takeDiscount.label", {
                            amount: entryText(item.discount, locale),
                            number: name,
                          })}
                          onChange={(event) =>
                            props.onChange(key, { ...edit, take: event.target.checked })
                          }
                        />
                        <span aria-hidden="true">
                          {t("paymentDrawer.takeDiscount", {
                            amount: entryText(item.discount, locale),
                            date: item.discountUntil ? formatDate(item.discountUntil, locale) : "",
                          })}
                        </span>
                      </label>
                    )}
                  </td>
                )}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
