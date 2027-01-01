// What a document under review says, and what to do with it. Each field shows what reading
// found, what an e-invoice's own data says, or what the person gave, and where that came from;
// focusing one lights its box on the page. Below come the transactions it may be, the likeliest
// first, a new one to enter between two accounts, and, for a supplier's invoice once the
// business is set up, a bill to enter for it: an e-invoice's lines as they are, each with the tax
// code of its rate, or else one line under the tax code chosen, and at a rate where its cost goes
// to an account in another currency. Nothing is entered or linked until the person says so.

import { useQuery } from "@tanstack/react-query";
import { type MutableRefObject, useEffect, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { RateField } from "../../components/RateField";
import { TableScroll } from "../../components/TableScroll";
import type {
  AccountView,
  BillLineView,
  CommodityView,
  ConfirmAction,
  ConfirmedFields,
  DocumentKind,
  DocumentReviewView,
  DocumentView,
  FieldName,
  ReviewCandidate,
  ReviewField,
} from "../../engine";
import { formatDecimal, formatQuantity, readerLocale, withUnit } from "../../format/amount";
import { evaluateFigure, formatDate, numberMarks, rateFrom } from "../../format/entry";
import { type MessageId, type Translate, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";
import { useBusiness } from "../business/BusinessHead";
import { Combobox, PathChoice } from "../register/Combobox";
import { matchAccounts } from "../register/draft";
import { KINDS } from "./data";
import { FIELD_LABELS, KIND_NAMES, ReviewMark, readingReason } from "./words";

/** The lines a supplier's e-invoice gives the bill, each with the tax code of its rate. */
function BillLines(props: {
  lines: readonly BillLineView[];
  currency: CommodityView;
  locale: string;
  t: Translate;
}) {
  const { lines, currency, locale, t } = props;
  return (
    <div className="review-bill-lines">
      <p className="field-hint">{t("review.bill.lines", { count: lines.length })}</p>
      <TableScroll>
        <table className="table">
          <caption className="sr-only">{t("review.bill.linesCaption")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("review.bill.description")}</th>
              <th scope="col" className="num">
                {t("review.bill.quantity")}
              </th>
              <th scope="col" className="num">
                {t("review.bill.amount")}
              </th>
              <th scope="col">{t("review.bill.lineTax")}</th>
            </tr>
          </thead>
          <tbody>
            {lines.map((line, place) => (
              // Lines have no id of their own until the bill is entered.
              // biome-ignore lint/suspicious/noArrayIndexKey: the e-invoice's order is theirs
              <tr key={place}>
                <td>{line.description}</td>
                <td className="num">{formatQuantity(line.quantity, locale)}</td>
                <td className="num">
                  <Figure amount={line.amount} commodity={currency} />
                </td>
                <td>{line.taxCode ?? t("review.bill.noCode")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </TableScroll>
    </div>
  );
}

/** What the review around the form can ask of it: to confirm it as it stands, or to file. */
export interface ProposalHandle {
  confirm(): void;
  file(): void;
}

/** What the person is about to do with the document. */
export type Choice = "link" | "enter" | "file" | "bill";

/** The choice of a new transaction rather than one in the book. */
const NEW = "new";
/** The choice of a supplier's bill entered for the document. */
const BILL = "bill";

interface Picked {
  text: string;
  id: string | null;
}

interface Form {
  kind: DocumentKind;
  issuedOn: string;
  dueOn: string;
  supplier: string;
  number: string;
  total: string;
  tax: string;
  /** The ISO code of the currency, or empty while one the book keeps is still to be chosen. */
  currency: string;
  /** The transaction chosen, NEW to enter one, or BILL to enter a bill. */
  choice: string;
  paidFrom: Picked;
  other: Picked;
  incoming: boolean;
  /** A bill's tax code, by its code; empty for none. */
  taxCode: string;
  /** What a bill's currency is worth in that of its cost's account, as typed; empty for the
   * price list's rate. */
  rate: string;
}

function fieldValue(review: DocumentReviewView, name: FieldName): string {
  return review.fields.find((field) => field.name === name)?.value ?? "";
}

function initial(review: DocumentReviewView, locale: string): Form {
  const decimal = numberMarks(locale).decimal;
  const shown = (amount: string) => amount.replace(".", decimal);
  const first = review.candidates[0]?.transaction.id;
  const linking = review.status === "matches" || review.status === "check";
  const draft = review.draft;
  return {
    kind: review.kind,
    issuedOn: fieldValue(review, "issuedOn"),
    dueOn: fieldValue(review, "dueOn"),
    supplier: fieldValue(review, "supplier"),
    number: fieldValue(review, "number"),
    total: shown(fieldValue(review, "total")),
    tax: shown(fieldValue(review, "tax")),
    currency: review.currency.id ? review.currency.code : "",
    choice: linking && first ? first : NEW,
    paidFrom: { text: draft?.paidFrom?.path ?? "", id: draft?.paidFrom?.id ?? null },
    other: { text: draft?.other?.path ?? "", id: draft?.other?.id ?? null },
    incoming: draft?.incoming ?? review.kind === "credit_note",
    taxCode: "",
    rate: "",
  };
}

const EXPLAIN: Record<DocumentReviewView["status"], MessageId> = {
  matches: "review.explain.matches",
  check: "review.explain.check",
  ready: "review.explain.ready",
  needs_details: "review.explain.needs_details",
  reading: "review.explain.reading",
  unreadable: "review.explain.unreadable",
};

const MISSING: Record<string, MessageId> = {
  issuedOn: "review.missing.issuedOn",
  total: "review.missing.total",
  currency: "review.missing.currency",
  accounts: "review.missing.accounts",
};

export function ReviewProposal(props: {
  document: DocumentView;
  review: DocumentReviewView;
  title: string;
  accounts: readonly AccountView[];
  currencies: readonly CommodityView[];
  busy: boolean;
  handle: MutableRefObject<ProposalHandle | null>;
  onLit(name: FieldName | null): void;
  onConfirm(fields: ConfirmedFields, action: ConfirmAction, choice: Choice): void;
  onDelete(): void;
}) {
  const t = useT();
  const engine = useEngine();
  const locale = readerLocale();
  const ids = useId();
  const id = (name: string) => `${ids}-${name}`;
  const { review } = props;
  const business = useBusiness();
  const codes = useQuery({
    queryKey: keys.taxCodes(""),
    queryFn: () => engine.taxCodes({}),
    enabled: business.data?.setUp === true,
  });
  const [form, setForm] = useState(() => initial(review, locale));
  const [touched, setTouched] = useState(false);
  // Until the person changes something, the form follows the review as it is worked out again:
  // once the document has been read, say.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the review changes.
  useEffect(() => {
    if (!touched) {
      setForm(initial(review, locale));
    }
  }, [review]);
  const start = initial(review, locale);

  const change = (patch: Partial<Form>) => {
    setTouched(true);
    setForm((current) => ({ ...current, ...patch }));
  };

  const currency =
    props.currencies.find((choice) => choice.code === form.currency) ??
    (review.currency.id ? review.currency : null);
  const scale = currency?.scale ?? review.currency.scale;
  const figure = (text: string) =>
    text.trim() === "" ? null : evaluateFigure(text, scale, locale);
  const total = figure(form.total);
  const tax = figure(form.tax);
  const totalInvalid = form.total.trim() !== "" && total === null;
  const taxInvalid = form.tax.trim() !== "" && tax === null;
  const amountsInvalid = totalInvalid || taxInvalid;
  // Amounts are kept in a currency the book keeps; one it does not is chosen first.
  const currencyChosen = form.currency !== "" || (total === null && tax === null);

  const fields: ConfirmedFields = {
    kind: form.kind,
    issuedOn: form.issuedOn || null,
    dueOn: form.dueOn || null,
    supplier: form.supplier,
    number: form.number.trim() || null,
    ...(form.currency ? { currency: form.currency } : {}),
    total,
    tax,
  };
  // A supplier's invoice or credit note can be entered as a bill, once the business is set up.
  const billable =
    business.data?.setUp === true && (form.kind === "invoice" || form.kind === "credit_note");
  const billing = billable && form.choice === BILL;
  const linking = form.choice !== NEW && form.choice !== BILL;
  const magnitude = total?.replace(/^-/, "") ?? null;
  const accountsChosen =
    form.paidFrom.id !== null && form.other.id !== null && form.paidFrom.id !== form.other.id;
  const canLink = linking && currencyChosen && !amountsInvalid;
  const canEnter =
    !linking &&
    currencyChosen &&
    !amountsInvalid &&
    form.issuedOn !== "" &&
    magnitude !== null &&
    Number(magnitude) !== 0 &&
    accountsChosen;
  const canFile = currencyChosen && !amountsInvalid;
  // A bill is in the document's currency, and its cost is kept in the account's own.
  const costIn = props.accounts.find((account) => account.id === form.other.id)?.commodity;
  const turned = billing && currency && costIn && costIn.id !== currency.id;
  const rate = turned ? rateFrom(form.rate, locale) : "";
  const canBill =
    billing &&
    currencyChosen &&
    !amountsInvalid &&
    magnitude !== null &&
    Number(magnitude) !== 0 &&
    form.other.id !== null &&
    rate !== null &&
    form.supplier.trim() !== "";

  function confirm() {
    if (props.busy) {
      return;
    }
    if (billing) {
      if (canBill && form.other.id) {
        props.onConfirm(
          fields,
          {
            type: "bill",
            supplier: "",
            account: form.other.id,
            taxCode: form.taxCode,
            ...(rate && { rate }),
          },
          "bill",
        );
      }
    } else if (linking && canLink) {
      props.onConfirm(fields, { type: "link", transaction: form.choice }, "link");
    } else if (!linking && canEnter && magnitude && form.paidFrom.id && form.other.id) {
      props.onConfirm(
        fields,
        {
          type: "enter",
          date: form.issuedOn,
          description: form.supplier.trim() || props.title,
          amount: magnitude,
          paidFrom: form.paidFrom.id,
          other: form.other.id,
          incoming: form.incoming,
        },
        "enter",
      );
    }
  }
  function file() {
    if (!props.busy && canFile) {
      props.onConfirm(fields, { type: "file" }, "file");
    }
  }
  props.handle.current = { confirm, file };

  const fieldOf = (name: FieldName) => review.fields.find((field) => field.name === name);
  const lit = {
    onFocus: (name: FieldName) => () => props.onLit(name),
    onBlur: () => props.onLit(null),
  };
  const textField = (
    name: FieldName,
    key: "issuedOn" | "dueOn" | "supplier" | "number" | "total" | "tax",
    type: "text" | "date" | "decimal",
  ) => {
    const invalid = (key === "total" && totalInvalid) || (key === "tax" && taxInvalid);
    const changed = form[key] !== start[key];
    return (
      <div className={name === "supplier" ? "field review-supplier" : "field"} key={name}>
        <label htmlFor={id(name)}>
          {t(FIELD_LABELS[name], { currency: currency?.code ?? review.currency.code })}
        </label>
        <input
          id={id(name)}
          type={type === "date" ? "date" : "text"}
          inputMode={type === "decimal" ? "decimal" : undefined}
          value={form[key]}
          aria-invalid={invalid || undefined}
          aria-describedby={id(`${name}-note`)}
          onChange={(event) => change({ [key]: event.target.value } as Partial<Form>)}
          onFocus={lit.onFocus(name)}
          onBlur={lit.onBlur}
        />
        <SourceNote
          id={id(`${name}-note`)}
          field={fieldOf(name)}
          changed={changed}
          invalid={invalid}
          t={t}
        />
      </div>
    );
  };

  const missing = review.missing
    .map((name) => MISSING[name])
    .filter((word): word is MessageId => word !== undefined)
    .map((word) => t(word));
  const explanation =
    review.status === "needs_details" && missing.length === 0
      ? t("review.explain.nothingToMatch")
      : t(EXPLAIN[review.status], {
          fields: missing.join(", "),
          why: readingReason(t, props.document.reading.code),
        });

  return (
    <form
      className="review-proposal"
      aria-labelledby={id("title")}
      onSubmit={(event) => {
        event.preventDefault();
        confirm();
      }}
    >
      <div className="review-proposal-body" data-scroll-root="">
        <header className="review-proposal-head">
          <h2 id={id("title")}>{props.title}</h2>
          <ReviewMark status={review.status} t={t} />
          <p>{explanation}</p>
        </header>

        <div className="review-fields">
          <div className="field">
            <label htmlFor={id("kind")}>{t("document.field.kind")}</label>
            <select
              id={id("kind")}
              value={form.kind}
              onChange={(event) => change({ kind: event.target.value as DocumentKind })}
            >
              {KINDS.map((choice) => (
                <option key={choice} value={choice}>
                  {t(KIND_NAMES[choice])}
                </option>
              ))}
            </select>
          </div>
          {textField("issuedOn", "issuedOn", "date")}
          {textField("supplier", "supplier", "text")}
          {textField("total", "total", "decimal")}
          {textField("tax", "tax", "decimal")}
          {textField("number", "number", "text")}
          {textField("dueOn", "dueOn", "date")}
          {!review.currency.id && (
            <div className="field review-currency">
              <label htmlFor={id("currency")}>{t("review.currency")}</label>
              <select
                id={id("currency")}
                value={form.currency}
                aria-describedby={id("currency-note")}
                onChange={(event) => change({ currency: event.target.value })}
              >
                <option value="">{t("review.currency.choose")}</option>
                {props.currencies.map((choice) => (
                  <option key={choice.id} value={choice.code}>
                    {choice.code}
                  </option>
                ))}
              </select>
              <span id={id("currency-note")} className="field-hint">
                {t("review.currency.foreign", { code: review.currency.code })}
              </span>
            </div>
          )}
        </div>

        <fieldset className="review-match">
          <legend>{t("review.match.heading")}</legend>
          {review.candidates.length === 0 && <p className="muted">{t("review.match.none")}</p>}
          {review.candidates.map((candidate) => (
            <label key={candidate.transaction.id} className="review-choice">
              <input
                type="radio"
                name={id("match")}
                checked={form.choice === candidate.transaction.id}
                onChange={() => change({ choice: candidate.transaction.id })}
              />
              <Candidate candidate={candidate} locale={locale} t={t} />
            </label>
          ))}
          <label className="review-choice">
            <input
              type="radio"
              name={id("match")}
              checked={form.choice === NEW}
              onChange={() => change({ choice: NEW })}
            />
            <span className="review-choice-text">
              <span className="review-choice-name">
                {review.candidates.length > 0 ? t("review.match.new") : t("review.match.enterNew")}
              </span>
            </span>
          </label>
          {billable && (
            <label className="review-choice">
              <input
                type="radio"
                name={id("match")}
                checked={form.choice === BILL}
                onChange={() => change({ choice: BILL })}
              />
              <span className="review-choice-text">
                <span className="review-choice-name">{t("review.match.bill")}</span>
              </span>
            </label>
          )}
        </fieldset>

        {billing && (
          <div className="review-draft">
            <p className="field-hint">{t("review.bill.hint")}</p>
            <AccountField
              label={t("review.bill.account")}
              listLabel={t("review.draft.accountList")}
              picked={form.other}
              accounts={props.accounts}
              onPick={(other) => change({ other })}
            />
            {turned && (
              <RateField
                from={currency.code}
                to={costIn.code}
                value={form.rate}
                onChange={(text) => change({ rate: text })}
              />
            )}
            {review.billLines.length > 0 ? (
              <BillLines
                lines={review.billLines}
                currency={review.currency}
                locale={locale}
                t={t}
              />
            ) : (
              <div className="field">
                <label htmlFor={id("taxCode")}>{t("review.bill.taxCode")}</label>
                <select
                  id={id("taxCode")}
                  value={form.taxCode}
                  onChange={(event) => change({ taxCode: event.target.value })}
                >
                  <option value="">{t("review.bill.noTax")}</option>
                  {(codes.data?.codes ?? [])
                    .filter((code) => code.code.active && code.code.purchases && !code.fixed)
                    .map((code) => (
                      <option key={code.id} value={code.code.code}>
                        {code.code.code} · {code.code.name}
                      </option>
                    ))}
                </select>
              </div>
            )}
          </div>
        )}

        {!linking && !billing && (
          <div className="review-draft">
            <p className={review.draft?.examples ? "muted" : "status"}>
              {review.draft?.examples ? (
                t("review.draft.learned", { count: review.draft.examples })
              ) : (
                <>
                  <Icon name="question" size={18} />
                  {t("review.draft.choose")}
                </>
              )}
            </p>
            <AccountField
              label={t(form.incoming ? "review.draft.paidInto" : "review.draft.paidFrom")}
              listLabel={t("review.draft.accountList")}
              picked={form.paidFrom}
              accounts={props.accounts}
              onPick={(paidFrom) => change({ paidFrom })}
            />
            <AccountField
              label={t(form.incoming ? "review.draft.refundOf" : "review.draft.spentOn")}
              listLabel={t("review.draft.accountList")}
              picked={form.other}
              accounts={props.accounts}
              onPick={(other) => change({ other })}
            />
            <label className="review-check">
              <input
                type="checkbox"
                checked={form.incoming}
                onChange={(event) => change({ incoming: event.target.checked })}
              />
              {t("review.draft.incoming")}
            </label>
            {form.paidFrom.id !== null && form.paidFrom.id === form.other.id && (
              <p className="field-error">{t("error.document.same_account")}</p>
            )}
          </div>
        )}
      </div>

      <footer className="review-actions">
        <button
          type="submit"
          className="btn btn-primary"
          disabled={props.busy || !(billing ? canBill : linking ? canLink : canEnter)}
        >
          <Icon name={linking ? "link" : "plus"} />
          {billing ? t("review.enterBill") : linking ? t("review.link") : t("review.enter")}
        </button>
        <button type="button" className="btn" disabled={props.busy || !canFile} onClick={file}>
          <Icon name="check" />
          {t("review.file")}
        </button>
        <span className="grow" />
        <button type="button" className="btn" disabled={props.busy} onClick={props.onDelete}>
          <Icon name="trash" />
          {t("review.delete")}
        </button>
      </footer>
    </form>
  );
}

/** Where a field's value came from, and whether it is worth checking. */
function SourceNote(props: {
  id: string;
  field: ReviewField | undefined;
  changed: boolean;
  invalid: boolean;
  t: Translate;
}) {
  const { field, t } = props;
  if (props.invalid) {
    return (
      <span id={props.id} className="field-error">
        {t("document.field.figureInvalid")}
      </span>
    );
  }
  if (props.changed) {
    return (
      <span id={props.id} className="field-hint">
        {t("review.source.changed")}
      </span>
    );
  }
  if (!field || field.source === "missing") {
    return (
      <span id={props.id} className="field-hint">
        {t("review.source.missing")}
      </span>
    );
  }
  if (field.source === "given") {
    return (
      <span id={props.id} className="field-hint">
        {t("review.source.given")}
      </span>
    );
  }
  if (field.source === "invoice") {
    return (
      <span id={props.id} className="field-hint">
        {t("review.source.invoice")}
      </span>
    );
  }
  const where = field.place
    ? t("review.source.read", { page: field.place.page })
    : t("review.source.readNoPlace");
  return field.confidence < 60 ? (
    <span id={props.id} className="field-hint status status-warning">
      <Icon name="warning" size={18} />
      {t("review.source.unsure", { where })}
    </span>
  ) : (
    <span id={props.id} className="field-hint">
      {where}
    </span>
  );
}

/** A transaction the document may be, and why it may. */
function Candidate(props: { candidate: ReviewCandidate; locale: string; t: Translate }) {
  const { candidate, locale, t } = props;
  const { transaction } = candidate;
  const reasons: string[] = [
    t(
      candidate.score >= 75
        ? "review.match.sure"
        : candidate.score >= 50
          ? "review.match.likely"
          : "review.match.possible",
    ),
    candidate.days === 0
      ? t("review.match.sameDay")
      : candidate.days > 0
        ? t("review.match.after", { days: candidate.days })
        : t("review.match.before", { days: -candidate.days }),
  ];
  if (candidate.words) {
    reasons.push(t("review.match.words"));
  }
  if (candidate.number) {
    reasons.push(t("review.match.number"));
  }
  return (
    <span className="review-choice-text">
      <span className="review-choice-name">
        {formatDate(transaction.date, locale)} · {transaction.description}
      </span>
      <span>
        {withUnit(formatDecimal(transaction.amount, locale).text, transaction.currency.code)}
        <span className="muted"> · {transaction.accounts.join(", ")}</span>
      </span>
      <span className="muted">{reasons.join(" · ")}</span>
      {candidate.hasDocument && (
        <span className="status status-warning">
          <Icon name="paperclip" size={18} />
          {t("review.match.hasDocument")}
        </span>
      )}
    </span>
  );
}

/** An account chosen by typing part of its name. */
function AccountField(props: {
  label: string;
  listLabel: string;
  picked: Picked;
  accounts: readonly AccountView[];
  onPick(picked: Picked): void;
}) {
  const fieldId = useId();
  const usable = offeredAccounts(props.accounts);
  return (
    <div className="field">
      <label htmlFor={fieldId}>{props.label}</label>
      <Combobox<AccountView>
        label={props.label}
        listLabel={props.listLabel}
        value={props.picked.text}
        onType={(text) => {
          const exact = usable.find((account) => account.path.toLowerCase() === text.toLowerCase());
          props.onPick({ text, id: exact?.id ?? null });
        }}
        options={matchAccounts(usable, props.picked.text)}
        optionKey={(account) => account.id}
        renderOption={(account) => <PathChoice path={account.path} />}
        onChoose={(account) => props.onPick({ text: account.path, id: account.id })}
        inputRef={(element) => {
          if (element) {
            element.id = fieldId;
          }
        }}
      />
    </div>
  );
}
