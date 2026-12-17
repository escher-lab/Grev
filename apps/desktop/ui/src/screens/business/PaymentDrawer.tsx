// Recording a payment, or changing one: who it is with, what it is, the money and the account
// it went through, and what it settles. The engine proposes what it settles: what the drawer was
// opened from, or what a payment being changed settled, comes first; then an item the money
// matches exactly, then the oldest due as far as the money goes, taking an early-payment discount
// where the date earns one. Each share can be changed, and once any is, the form ticks nothing
// that was not. What is not set against anything waits on account: as a credit, or of a refund as
// money owed. One payment settles items in one currency: where something is open in several, it
// says how much is in each, and which to settle is chosen. Money in another currency counts for
// what it is worth there, at the rate on the form: the one typed, a recorded payment's own, or
// the price list's on the day. What is written off settles with it. Opened from a statement line
// in the inbox, the line's date, amount and account are the payment's, and recording it enters
// the line.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import type {
  AccountRef,
  CommodityView,
  ContactSummary,
  PaymentDraftItem,
  PaymentDraftQuery,
  PaymentDraftView,
  PaymentKind,
  PaymentOwed,
  PaymentShare,
  RecordPayment,
} from "../../engine";
import { readerLocale } from "../../format/amount";
import {
  canonical,
  evaluateFigure,
  formatDate,
  numberMarks,
  toMinor,
  tooLarge,
} from "../../format/entry";
import { type MessageId, useT } from "../../i18n";
import { itemName, itemNameAlone } from "./openItems";
import { DrawerHead, ProblemNote, SideDrawer } from "./parts";

/** How the drawer opens: as much as is known of the payment to be recorded or changed. */
export interface PaymentStart {
  /** The contact, by id. */
  contact?: string;
  kind?: PaymentKind;
  /** Items to settle first, by transaction, such as the document it was opened from. */
  items?: readonly string[];
  /** The receivable or payable account it goes through, by id, where that is known. */
  owedAccount?: string;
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

/** A rate as typed, as decimal text: empty where the field is, and null where it is no rate,
 * which is more than nought. */
function rateFrom(text: string, locale: string): string | null {
  if (text.trim() === "") {
    return "";
  }
  const read = evaluateFigure(text, 10, locale);
  return read === null || !/^[\d.]*[1-9][\d.]*$/.test(read) ? null : trimmed(read);
}

/** An amount that can be left out, as typed: empty where the field is, and null where it cannot
 * be read. */
function amountFrom(text: string, scale: number, locale: string): string | null {
  return text.trim() === "" ? "" : evaluateFigure(text, scale, locale);
}

/** What tells an account from the others a payment could go through: its currency, or its path
 * where another is in the same one. */
function toldApart(account: AccountRef, among: PaymentOwed[]): string {
  const alike = among.filter((one) => one.account.commodity.id === account.commodity.id);
  return alike.length > 1 ? account.path : account.commodity.code;
}

/** A share as the person left it: the figure typed, and whether its discount is taken. */
interface ShareEdit {
  text: string;
  take: boolean;
}

/** Whether a share as typed settles anything: it is neither empty nor nought. */
function settles(share: ShareEdit): boolean {
  return !/^[0\s.,]*$/.test(share.text);
}

/** The items in the places given, with any that have none after them. */
function inPlaces(items: PaymentDraftItem[], places: readonly string[]): PaymentDraftItem[] {
  const placeOf = (item: PaymentDraftItem) => {
    const place = places.indexOf(item.item.transaction);
    return place === -1 ? places.length : place;
  };
  return items.toSorted((a, b) => placeOf(a) - placeOf(b));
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

  // Those no longer active are asked for too: the payment may be with one of them.
  const contacts = useQuery({
    queryKey: keys.contacts("", "", true),
    queryFn: () => engine.contacts({ search: "", inactive: true }),
  });
  const line = useQuery({
    queryKey: keys.inboxLine(start.line ?? ""),
    queryFn: () => engine.inboxLine(start.line ?? ""),
    enabled: start.line !== undefined,
  });

  const [contact, setContact] = useState(start.contact ?? "");
  const [chosenKind, setKind] = useState<PaymentKind>(start.kind ?? "received");
  // The account whose items it settles, once chosen: null leaves it to the engine.
  const [owedAccount, setOwedAccount] = useState(start.owedAccount ?? null);
  // Each detail is the engine's proposal until it is typed: null stands for "as proposed".
  const [date, setDate] = useState<string | null>(null);
  const [account, setAccount] = useState<string | null>(null);
  const [amountText, setAmountText] = useState<string | null>(null);
  // The amount last typed that could be read, which the proposal is made for.
  const [amount, setAmount] = useState<string | null>(null);
  const [shares, setShares] = useState<Record<string, ShareEdit> | null>(null);
  // The items chosen by hand, once another amount or day is given: a proposal is for those
  // alone. The engine lists them first, but each row keeps the place it had.
  const [byHand, setByHand] = useState<{ items: string[]; places: string[] }>();
  // The rate and what is written off are kept as the amount is: as typed, and as last read.
  const [rateText, setRateText] = useState<string | null>(null);
  const [rate, setRate] = useState<string | null>(null);
  const [rateLeft, setRateLeft] = useState(false);
  const [writeOffText, setWriteOffText] = useState<string | null>(null);
  const [writeOff, setWriteOff] = useState<string | null>(null);
  const [number, setNumber] = useState<string | null>(null);
  const [description, setDescription] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  // Whoever it was opened for can be chosen, active or not, and beside them only the active.
  const offered = (contacts.data?.contacts ?? []).filter(
    (candidate) => candidate.active || candidate.id === start.contact,
  );
  const chosen = offered.find((candidate) => candidate.id === contact);
  const kinds = kindsFor(chosen);
  // It stays what it was opened for, though its contact may have lost the role for that: the
  // engine then says so, where another kind would turn the money round.
  if (start.kind !== undefined && contact === start.contact && !kinds.includes(start.kind)) {
    kinds.unshift(start.kind);
  }
  const kind = kinds.includes(chosenKind) ? chosenKind : (kinds[0] ?? "received");

  const request: PaymentDraftQuery = {
    contact,
    kind,
    items: byHand?.items ?? [...(start.items ?? [])],
    ...(date !== null && { date }),
    ...(amount !== null && { amount }),
    ...(account !== null && { account }),
    ...(owedAccount !== null && { owedAccount }),
    ...(rate !== null && { rate }),
    ...(writeOff !== null && { writeOff }),
    ...(start.transaction !== undefined && { transaction: start.transaction }),
    ...(start.line !== undefined && { line: start.line }),
  };
  // What kind of payment it can be is known only once the contacts are.
  const draftQuery = useQuery({
    queryKey: keys.paymentDraft(JSON.stringify(request)),
    queryFn: () => engine.paymentDraft(request),
    enabled: contact !== "" && !contacts.isPending,
  });
  // The last proposal stays while the next is worked out, so the form never empties under the
  // person typing in it. Where there can be no other, it stays if it was for the same contact
  // and kind of payment.
  const [last, setLast] = useState<PaymentDraftView>();
  if (draftQuery.data !== undefined && draftQuery.data !== last) {
    setLast(draftQuery.data);
  }
  const lastForThis = last?.contact.id === contact && last.kind === kind;
  const draft =
    contact === "" || (draftQuery.isError && !lastForThis) ? undefined : (draftQuery.data ?? last);
  const items = inPlaces(draft?.items ?? [], byHand?.places ?? []);

  const accountId = account ?? draft?.account?.id ?? "";
  const moneyCurrency: CommodityView | undefined =
    draft?.accounts.find((candidate) => candidate.id === accountId)?.commodity ??
    draft?.currency ??
    undefined;
  const moneyScale = moneyCurrency?.scale ?? 2;
  const owed = draft?.currency ?? undefined;
  const scale = owed?.scale ?? 2;
  const otherCurrency =
    moneyCurrency !== undefined && owed !== undefined && moneyCurrency.id !== owed.id;
  const through = draft?.owedAccounts ?? [];
  // Where more than one currency is about, a figure names its own.
  const named = otherCurrency || through.length > 1;
  const fromLine = start.line !== undefined;

  /** Starts again on what it settles, in the account chosen or the one the engine starts with:
   * what was typed for the items there were goes with them. */
  function settleAnew(account: string | null) {
    setOwedAccount(account);
    setByHand(undefined);
    setShares(null);
    forgetRate();
    setWriteOffText(null);
    setWriteOff(null);
  }

  /** Proposes again, for another day or other money: where anything was chosen by hand, for that
   * alone. With everything unticked there is nothing to propose for, and it stays so. */
  function proposeAgain() {
    const places = items.map((item) => item.item.transaction);
    const ticked = places.filter((item) => shares?.[item] && settles(shares[item]));
    if (ticked.length > 0) {
      setByHand({ items: ticked, places });
      setShares(null);
    }
  }

  /** Reads an amount typed, at the money account's places, and proposes again for it. */
  function typeAmount(text: string, places = moneyScale) {
    setAmountText(text);
    const read = text.trim() === "" ? null : evaluateFigure(text, places, locale);
    if (read !== null && !read.startsWith("-") && !tooLarge(read, places)) {
      setAmount(read);
      proposeAgain();
    }
  }

  /** Reads a rate typed, and proposes again for what the money is worth at it. */
  function typeRate(text: string) {
    setRateText(text);
    setRateLeft(false);
    const read = rateFrom(text, locale);
    if (read !== null) {
      setRate(read);
      proposeAgain();
    }
  }

  function forgetRate() {
    setRateText(null);
    setRate(null);
  }

  /** Reads what is to be written off, and proposes again with it. What was typed against an item
   * stays: a difference is often the last thing to be put right. */
  function typeWriteOff(text: string) {
    setWriteOffText(text);
    const read = amountFrom(text, scale, locale);
    if (read !== null && !tooLarge(read, scale)) {
      setWriteOff(read);
    }
  }

  // --- what the form now says, in figures ----------------------------------------------

  // Nothing is proposed where that takes a rate and there is none.
  const amountToSave =
    amountText === null ? draft?.amount || null : evaluateFigure(amountText, moneyScale, locale);
  const amountTooLarge = amountToSave !== null && tooLarge(amountToSave, moneyScale);
  const amountInvalid =
    amountText !== null &&
    (amountToSave === null || amountToSave.startsWith("-") || amountTooLarge);
  const proposal: Record<string, ShareEdit> = Object.fromEntries(
    items
      .filter((item) => byHand?.items.includes(item.item.transaction) ?? true)
      .map((item) => [
        item.item.transaction,
        { text: item.share === "" ? "" : entryText(item.share, locale), take: item.takeDiscount },
      ]),
  );
  const current = shares ?? proposal;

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
  for (const item of items) {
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
    writeOffText === null ? (draft?.writeOff ?? "") : amountFrom(writeOffText, scale, locale);
  // The engine refuses less than nought, but for what was recorded so. Its field says as much.
  const belowNought = writeOffRead?.startsWith("-") && writeOffRead !== draft?.writeOff;
  const writeOffTooLarge = writeOffRead !== null && tooLarge(writeOffRead, scale);
  const writeOffInvalid = writeOffRead === null || belowNought || writeOffTooLarge;
  const writeOffMinor = writeOffInvalid ? null : toMinor(writeOffRead || "0", scale);
  const rateUnread = rateText !== null && rateFrom(rateText, locale) === null;
  // Many a rate begins with nought, so one is only said to be wrong once its field is left.
  const rateInvalid = rateUnread && rateLeft;
  // What the money is worth in the currency of what it settles, as the engine works it out.
  const worthMinor =
    amountInvalid || draftQuery.isError || !draft?.worth ? null : toMinor(draft.worth, scale);
  const onAccount =
    worthMinor !== null && sharesValid && writeOffMinor !== null
      ? worthMinor + discountMinor + writeOffMinor - sharedMinor
      : null;
  const over = onAccount !== null && onAccount < 0n;

  const ready =
    draft !== undefined &&
    draftQuery.isSuccess &&
    !draftQuery.isFetching &&
    draft.problem === null &&
    accountId !== "" &&
    amountToSave !== null &&
    !amountInvalid &&
    sharesValid &&
    !writeOffInvalid &&
    !rateUnread &&
    !over;

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!ready || draft === undefined || amountToSave === null) {
      return;
    }
    const paid: PaymentShare[] = [];
    for (const item of items) {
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
      // Left out, a payment being changed keeps its own.
      ...(otherCurrency && rate !== null && { rate }),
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
  // A difference can be written off a payment of what is owed. What one was recorded with is
  // shown whatever it is, and wherever it went.
  const canWriteOff = kind === "received" || kind === "paid";
  const wroteOff = writeOffText !== null || (draft !== undefined && draft.writeOff !== "");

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
                amount: `${entryText(lineView.amount.replace("-", ""), locale)}${
                  named ? `\u00a0${lineView.account.commodity.code}` : ""
                }`,
                date: formatDate(lineView.date, locale),
              })}
            </span>
          </p>
        )}
        {contacts.data && offered.length === 0 ? (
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
                value={chosen?.id ?? ""}
                onChange={(event) => {
                  setContact(event.target.value);
                  settleAnew(null);
                }}
              >
                {/* One who is not there is nobody, where a list left to itself shows its first. */}
                {!chosen && (contact === "" || contacts.data) && (
                  <option value="">{t("paymentDrawer.contact.choose")}</option>
                )}
                {offered.map((candidate) => (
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
                  settleAnew(null);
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

        {contact !== "" && !draft && !draftQuery.isError && (
          <p className="muted" role="status">
            {t("paymentDrawer.working")}
          </p>
        )}
        {!draft && <ProblemNote problem={draftQuery.error} />}

        {draft && (
          <>
            <div className="form-row">
              <div className="field">
                <label htmlFor={ids.date}>{t("paymentDrawer.date")}</label>
                <input
                  id={ids.date}
                  type="date"
                  // Without it, a browser lets a year of six figures be typed.
                  max="9999-12-31"
                  required
                  value={date ?? draft.date}
                  onChange={(event) => {
                    setDate(event.target.value === "" ? null : event.target.value);
                    proposeAgain();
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
                      const there = draft.accounts.find(
                        (candidate) => candidate.id === next,
                      )?.commodity;
                      // A rate typed was for the money of the account before.
                      if (there?.id !== moneyCurrency?.id) {
                        forgetRate();
                      }
                      // The amount typed is read again at the new account's places.
                      if (amountText !== null && there !== undefined) {
                        typeAmount(amountText, there.scale);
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
                      ? t(amountTooLarge ? "error.amount.overflow" : "paymentDrawer.amount.invalid")
                      : t("paymentDrawer.amount.hint", { currency: moneyCurrency?.code ?? "" })}
                  </span>
                </div>
              )}
            </div>

            <section className="payment-items" aria-labelledby={`${formId}-items`}>
              <h3 id={`${formId}-items`}>{t("paymentDrawer.items")}</h3>
              {through.length > 1 && (
                <OwedChoice
                  among={through}
                  chosen={owedAccount ?? draft.owedAccount?.id}
                  onChoose={settleAnew}
                />
              )}
              {/* Under the choice, which stays put while the rate comes and goes with it. */}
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
                    onChange={(event) => typeRate(event.target.value)}
                    onBlur={() => setRateLeft(true)}
                  />
                  <span
                    id={`${ids.rate}-hint`}
                    className={rateInvalid ? "field-error" : "field-hint"}
                  >
                    {rateInvalid
                      ? t("paymentDrawer.rate.invalid")
                      : t("paymentDrawer.rate.hint", { from: moneyCurrency.code, to: owed.code })}
                  </span>
                </div>
              )}
              <ProblemNote problem={draftQuery.error ?? (belowNought ? null : draft.problem)} />
              {items.length === 0 ? (
                draft.owedAccount && (
                  <p className="muted">
                    {through.length > 1
                      ? t("paymentDrawer.items.noneIn", {
                          kind,
                          place: toldApart(draft.owedAccount, through),
                        })
                      : t("paymentDrawer.items.none", { kind })}
                  </p>
                )
              ) : (
                <ItemsTable
                  items={items}
                  current={current}
                  named={named}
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
                <p className="field-hint">{t("paymentDrawer.onAccount.note", { kind })}</p>
              )}
            </section>

            {wroteOff || (canWriteOff && draft.writeOffAccount) ? (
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
                  value={writeOffText ?? entryText(draft.writeOff, locale)}
                  onChange={(event) => typeWriteOff(event.target.value)}
                />
                <span
                  id={`${ids.writeOff}-hint`}
                  className={writeOffInvalid ? "field-error" : "field-hint"}
                >
                  {writeOffInvalid
                    ? t(
                        writeOffTooLarge
                          ? "error.amount.overflow"
                          : belowNought
                            ? "paymentDrawer.writeOff.belowNought"
                            : "paymentDrawer.amount.invalid",
                      )
                    : draft.writeOffAccount
                      ? t("paymentDrawer.writeOff.hint", { account: draft.writeOffAccount.path })
                      : t("paymentDrawer.writeOff.kept")}
                </span>
              </div>
            ) : (
              canWriteOff && <p className="field-hint">{t("paymentDrawer.writeOff.noAccount")}</p>
            )}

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

/** Which account's items a payment settles, where something is open in more than one: how many
 * are in each, told apart by currency. */
function OwedChoice(props: {
  among: PaymentOwed[];
  chosen: string | undefined;
  onChoose: (account: string) => void;
}) {
  const t = useT();
  const hint = useId();
  const { among, chosen } = props;
  return (
    <div className="payment-owed">
      <fieldset className="segmented" aria-describedby={hint}>
        <legend className="sr-only">{t("paymentDrawer.owed")}</legend>
        {among.map(({ account, items }) => (
          <button
            key={account.id}
            type="button"
            aria-pressed={account.id === chosen}
            onClick={() => {
              if (account.id !== chosen) {
                props.onChoose(account.id);
              }
            }}
          >
            {t("paymentDrawer.owed.items", { count: items, place: toldApart(account, among) })}
          </button>
        ))}
      </fieldset>
      <p id={hint} className="field-hint">
        {t("paymentDrawer.owed.hint")}
      </p>
    </div>
  );
}

/** The items a payment can settle, each with how much of it this payment settles. */
function ItemsTable(props: {
  items: PaymentDraftItem[];
  current: Record<string, ShareEdit>;
  /** Whether a figure names its currency. */
  named: boolean;
  locale: string;
  onChange: (transaction: string, edit: ShareEdit) => void;
}) {
  const t = useT();
  const id = useId();
  const { items, current, locale } = props;
  // The discount's column is there only when the date earns one on something.
  const discounts = items.some((item) => item.discount !== "");
  return (
    <div className="table-scroll">
      <table className="table payment-items-table">
        <caption className="sr-only">{t("paymentDrawer.items")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("paymentDrawer.column.item")}</th>
            <th scope="col">{t("paymentDrawer.column.due")}</th>
            <th scope="col" className="num" id={`${id}-open`}>
              {t("paymentDrawer.column.open")}
            </th>
            <th scope="col" className="num">
              {t("paymentDrawer.column.share")}
            </th>
            {discounts && <th scope="col">{t("paymentDrawer.column.discount")}</th>}
          </tr>
        </thead>
        <tbody>
          {items.map((item) => {
            const key = item.item.transaction;
            const edit = current[key] ?? { text: "", take: false };
            const name = itemName(t, item.item);
            // What a screen reader hears of each field: the item, and what is open on it, which
            // tells two apart that have no number and are of one day.
            const label = itemNameAlone(t, item.item, locale);
            const open = `${id}-open ${id}-${key}`;
            const settling = settles(edit);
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
                      aria-label={t("paymentDrawer.settle", { number: label })}
                      aria-describedby={open}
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
                <td className="num" id={`${id}-${key}`}>
                  <Figure
                    amount={item.settleable}
                    commodity={item.item.currency}
                    showCode={props.named}
                  />
                </td>
                <td className="num">
                  <input
                    type="text"
                    inputMode="decimal"
                    autoComplete="off"
                    spellCheck={false}
                    className="num share-input"
                    aria-label={t("paymentDrawer.share", { number: label })}
                    aria-describedby={open}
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
                            number: label,
                          })}
                          aria-describedby={open}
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
