// One business document on its own page. A draft is written in place, line by line from the
// keyboard as the register is: Tab between fields, and Enter saves the draft and, on its last
// line, starts the next. Its totals and its tax by code stand at its foot, as the engine worked
// them out when it was last saved. An issued document is read only, with what can still be
// done with it: marked as sent, credited, cancelled, or for a bill, taken back to a draft.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { type KeyboardEvent, useCallback, useEffect, useId, useRef, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { useFocusKeeper } from "../../components/useFocusKeeper";
import type {
  AccountKind,
  CommodityView,
  InvoiceKind,
  InvoiceLineInput,
  InvoicePage,
  InvoicePageLine,
  InvoiceSentView,
  PaymentKind,
  SettledView,
} from "../../engine";
import { toEngineError } from "../../engine";
import { formatDecimal, readerLocale } from "../../format/amount";
import { evaluateFigure, formatDate, numberMarks, today } from "../../format/entry";
import { describeError, type MessageId, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { InvoiceFileMenu, printable } from "./InvoiceFileMenu";
import { InvoiceStatus, issuedKind, KIND_WORDS, statusOf } from "./InvoiceStatus";
import { IssueDrawer } from "./IssueDrawer";
import { ItemLink, itemName } from "./openItems";
import { PaymentDrawer, type PaymentStart } from "./PaymentDrawer";

const route = getRouteApi("/business/invoice/$id");

export function InvoiceScreen() {
  const { id } = route.useParams();
  const engine = useEngine();
  const t = useT();
  const page = useQuery({ queryKey: keys.invoice(id), queryFn: () => engine.invoice(id) });
  const [announcement, announce] = useAnnouncement();
  // Where to put the cursor once a saved draft comes back: the line after the one saved.
  const [focusLine, setFocusLine] = useState<number | null>(null);
  const focused = useCallback(() => setFocusLine(null), []);
  const view = page.data;
  const sales = view ? issuedKind(view.kind) : true;
  const pageRef = useRef<HTMLDivElement>(null);
  useFocusKeeper(pageRef);
  return (
    <main className="main">
      <div ref={pageRef} className="page business-page invoice-page">
        <ProblemBanner />
        <Link to={sales ? "/business" : "/business/purchases"} className="back-link">
          <Icon name="chevronLeft" />
          {t(sales ? "invoice.back.sales" : "invoice.back.purchases")}
        </Link>
        <p className="register-note" role="status">
          {announcement}
        </p>
        {page.isError && toEngineError(page.error).code === "invoice.not_found" ? (
          // Undo, or deleting a draft, can take away the document this page was showing.
          <div className="banner banner-warning" role="status">
            <Icon name="warning" />
            <span>{t("invoice.gone")}</span>
          </div>
        ) : page.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, page.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : view.state === "draft" ? (
          <DraftDocument
            key={versionOf(view)}
            view={view}
            focusLine={focusLine}
            onSaved={(text, next) => {
              setFocusLine(next);
              announce(text);
            }}
            onFocused={focused}
          />
        ) : (
          <IssuedDocument view={view} onDone={announce} />
        )}
      </div>
    </main>
  );
}

/** A credit note or a supplier's credit: never due, only set against what it credits. */
function isCredit(kind: InvoiceKind): boolean {
  return kind === "credit_note" || kind === "supplier_credit";
}

/** The payment that settles a kind of document: money in for an invoice, a refund for a
 * credit, and money out for a bill or a voucher. */
const PAYING_KIND: Record<InvoiceKind, PaymentKind> = {
  invoice: "received",
  credit_note: "refund_to_them",
  bill: "paid",
  supplier_credit: "refund_from_them",
  voucher: "paid",
};

/** What a draft said when it was last saved: the editor starts again from each new version. */
function versionOf(view: InvoicePage): string {
  return JSON.stringify([
    view.date,
    view.supplyDate,
    view.dueTyped,
    view.terms,
    view.theirNumber,
    view.orderRef,
    view.buyerRef,
    view.notes,
    view.memo,
    view.pricesIncludeTax,
    view.lines,
    view.total,
  ]);
}

interface LineDraft {
  /** The saved line it is, or none for a new line. */
  id?: string;
  description: string;
  quantity: string;
  unit: string;
  price: string;
  discount: string;
  account: string;
  taxCode: string;
  card: boolean;
}

const BLANK_LINE: LineDraft = {
  description: "",
  quantity: "",
  unit: "",
  price: "",
  discount: "",
  account: "",
  taxCode: "",
  card: false,
};

/** Canonical decimal text written the reader's way, without grouping. */
function shown(canonical: string, locale: string): string {
  if (canonical === "") {
    return "";
  }
  return canonical.replace(".", numberMarks(locale).decimal);
}

/** Canonical decimal text with at least the currency's places: 12.5 is 12.50. */
function padded(canonical: string, scale: number): string {
  if (canonical === "") {
    return "";
  }
  const [whole = "", fraction = ""] = canonical.split(".");
  const places = Math.max(fraction.length, scale);
  return places === 0 ? whole : `${whole}.${fraction.padEnd(places, "0")}`;
}

/** A price as money reads, grouped, with at least the currency's places. */
function shownPrice(canonical: string, scale: number, locale: string): string {
  return canonical === "" ? "" : formatDecimal(padded(canonical, scale), locale).text;
}

/** What the reader typed, as canonical decimal text with no needless noughts; null if unread. */
function canonicalOf(text: string, locale: string): string | null {
  if (text.trim() === "") {
    return "";
  }
  const evaluated = evaluateFigure(text, 10, locale);
  if (evaluated === null) {
    return null;
  }
  return evaluated.includes(".") ? evaluated.replace(/\.?0+$/, "") : evaluated;
}

function draftOf(line: InvoicePageLine, scale: number, locale: string): LineDraft {
  return {
    id: line.id,
    description: line.description,
    quantity: line.quantity === "1" ? "" : shown(line.quantity, locale),
    unit: line.unit,
    // A price reads as money does, 12.50 rather than 12.5, though it may take more places.
    price: shown(padded(line.price, scale), locale),
    discount: shown(line.discount, locale),
    account: line.account?.path ?? "",
    taxCode: line.taxCode?.code ?? "",
    card: line.card,
  };
}

function DraftDocument(props: {
  view: InvoicePage;
  focusLine: number | null;
  onSaved: (text: string, nextLine: number | null) => void;
  /** The cursor is on the line asked for. */
  onFocused: () => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const t = useT();
  const locale = readerLocale();
  const { view } = props;
  const sales = issuedKind(view.kind);
  const ids = {
    date: useId(),
    supply: useId(),
    due: useId(),
    terms: useId(),
    theirs: useId(),
    order: useId(),
    buyer: useId(),
    notes: useId(),
    memo: useId(),
    accounts: useId(),
  };
  const terms = useQuery({ queryKey: keys.terms, queryFn: () => engine.terms() });
  const codes = useQuery({ queryKey: keys.taxCodes(""), queryFn: () => engine.taxCodes({}) });
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const [fields, setFields] = useState({
    date: view.date,
    supplyDate: view.supplyDate ?? "",
    // Only a date typed on the draft: the one its terms work out is said beside the field, so
    // that saving never fixes it.
    dueDate: view.dueTyped ?? "",
    terms: view.terms ?? "",
    theirNumber: view.theirNumber,
    orderRef: view.orderRef,
    buyerRef: view.buyerRef,
    notes: view.notes,
    memo: view.memo,
    pricesIncludeTax: view.pricesIncludeTax,
  });
  const startingLines = view.lines.map((line) => draftOf(line, view.currency.scale, locale));
  if (startingLines.length === 0) {
    startingLines.push({ ...BLANK_LINE });
  }
  const [lines, setLines] = useState<LineDraft[]>(startingLines);
  const [dirty, setDirty] = useState(false);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [issuing, setIssuing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const firstCells = useRef<(HTMLInputElement | null)[]>([]);

  // The cursor goes where the person was going: the line after the one they saved, and a new
  // line after the last. The saved draft may come back as a new editor first, so this waits
  // for the line to be drawn, then says it is done, so that a later reload leaves the cursor.
  const wanted = props.focusLine;
  const { onFocused } = props;
  useEffect(() => {
    if (wanted === null) {
      return;
    }
    if (wanted >= lines.length) {
      setLines((current) => (wanted >= current.length ? [...current, { ...BLANK_LINE }] : current));
      return;
    }
    firstCells.current[wanted]?.focus();
    onFocused();
  }, [wanted, lines.length, onFocused]);

  const accountKinds: AccountKind[] = sales ? ["income"] : ["expense", "asset"];
  const offered = (accounts.data?.accounts ?? []).filter(
    (account) => accountKinds.includes(account.kind) && !account.placeholder,
  );
  const offeredCodes = (codes.data?.codes ?? []).filter(
    (code) => code.code.active && (sales ? code.code.sales : code.code.purchases),
  );

  const change = (patch: Partial<typeof fields>) => {
    setFields((current) => ({ ...current, ...patch }));
    setDirty(true);
  };
  const changeLine = (index: number, patch: Partial<LineDraft>) => {
    setLines((current) => current.map((line, at) => (at === index ? { ...line, ...patch } : line)));
    setDirty(true);
  };
  const removeLine = (index: number) => {
    setLines((current) => current.filter((_, at) => at !== index));
    setDirty(true);
  };

  /** The lines as the engine takes them, or the first that cannot be read. */
  function inputs(): InvoiceLineInput[] | { line: number; why: string } {
    const written = lines.filter(
      (line) => line.description.trim() !== "" || line.price.trim() !== "" || line.id,
    );
    const result: InvoiceLineInput[] = [];
    for (const [index, line] of written.entries()) {
      const quantity = canonicalOf(line.quantity, locale);
      const price = canonicalOf(line.price, locale);
      const discount = canonicalOf(line.discount, locale);
      if (quantity === null) {
        return { line: index + 1, why: "quantity" };
      }
      if (price === null) {
        return { line: index + 1, why: "price" };
      }
      if (discount === null) {
        return { line: index + 1, why: "discount" };
      }
      result.push({
        id: line.id,
        description: line.description,
        quantity,
        price,
        unit: line.unit,
        discount,
        account: line.account,
        taxCode: line.taxCode,
        card: line.card,
      });
    }
    return result;
  }

  /** Saves the draft; `next` is the line to put the cursor on once it is back. */
  async function save(next: number | null): Promise<boolean> {
    const lineInputs = inputs();
    if (!Array.isArray(lineInputs)) {
      setProblem({
        code: "invoice.line",
        message: "a line cannot be read",
        details: { line: String(lineInputs.line), why: lineInputs.why },
      });
      return false;
    }
    setProblem(null);
    setBusy(true);
    try {
      await engine.dispatch({
        type: "saveInvoice",
        id: view.id,
        kind: view.kind,
        contact: view.contact.id,
        credits: view.credits?.id,
        date: fields.date,
        supplyDate: fields.supplyDate === "" ? undefined : fields.supplyDate,
        dueDate: fields.dueDate === "" ? undefined : fields.dueDate,
        terms: fields.terms,
        pricesIncludeTax: fields.pricesIncludeTax,
        theirNumber: fields.theirNumber,
        orderRef: fields.orderRef,
        buyerRef: fields.buyerRef,
        notes: fields.notes,
        memo: fields.memo,
        lines: lineInputs,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setDirty(false);
      props.onSaved(t("invoice.saved"), next);
      return true;
    } catch (error) {
      setProblem(error);
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function startIssue() {
    if (dirty && !(await save(null))) {
      return;
    }
    setIssuing(true);
  }

  async function remove() {
    setDeleting(false);
    try {
      await engine.dispatch({ type: "deleteInvoice", id: view.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      await navigate({ to: sales ? "/business" : "/business/purchases" });
    } catch (error) {
      setProblem(error);
    }
  }

  /** Enter in a line saves the draft, and on the last line starts the next one. */
  const onLineKey = (index: number) => (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "Enter" || event.shiftKey || event.altKey) {
      return;
    }
    event.preventDefault();
    void save(index + 1);
  };

  const scale = view.currency.scale;
  const cell = (index: number, label: MessageId) =>
    t("invoice.line.cell", { line: index + 1, field: t(label) });
  // A bill taken back to a draft keeps its number, so the number stays in sight.
  const draftTitle = t("invoice.draftTitle", { kind: view.kind });
  const title = view.number
    ? t("invoice.draftNumbered", { title: draftTitle, number: view.number })
    : draftTitle;
  return (
    <>
      <div className="page-head">
        <div>
          <h1>{title}</h1>
          <p>{view.contact.name}</p>
          {view.credits && (
            <p>
              {t("invoice.credits")}{" "}
              <Link to="/business/invoice/$id" params={{ id: view.credits.id }}>
                {view.credits.number}
              </Link>
            </p>
          )}
          {view.document && (
            <p>
              {t("invoice.enteredFrom")}{" "}
              <Link to="/documents/all" search={{ doc: view.document.id }}>
                {view.document.title}
              </Link>
            </p>
          )}
        </div>
        <div className="page-actions">
          <InvoiceStatus status="draft" />
          {printable(view.kind) && (
            <InvoiceFileMenu
              view={view}
              name={t("invoiceFile.draftName", { title, name: view.contact.name })}
              prepare={async () => !dirty || (await save(null))}
              onSaved={(text) => props.onSaved(text, null)}
              onProblem={setProblem}
            />
          )}
          <button
            type="button"
            className="btn btn-primary"
            disabled={busy}
            onClick={() => void startIssue()}
          >
            <Icon name="check" />
            {t(sales ? "invoice.issue" : "invoice.enter")}
          </button>
        </div>
      </div>

      {view.problems.length > 0 && !dirty && (
        <div className="banner banner-warning" role="status">
          <Icon name="warning" />
          <span>
            {t(sales ? "invoice.problems" : "invoice.problems.enter", {
              problem: describeError(t, view.problems[0]),
            })}
          </span>
        </div>
      )}

      <form
        className="invoice-form"
        onSubmit={(event) => {
          event.preventDefault();
          void save(null);
        }}
      >
        <div className="invoice-fields">
          <div className="field">
            <label htmlFor={ids.date}>{t("invoice.date")}</label>
            <input
              id={ids.date}
              type="date"
              required
              value={fields.date}
              onChange={(event) => change({ date: event.target.value })}
            />
          </div>
          <div className="field">
            <label htmlFor={ids.supply}>{t("invoice.supplyDate")}</label>
            <input
              id={ids.supply}
              type="date"
              aria-describedby={`${ids.supply}-hint`}
              value={fields.supplyDate}
              onChange={(event) => change({ supplyDate: event.target.value })}
            />
            <span id={`${ids.supply}-hint`} className="field-hint">
              {t("invoice.supplyDate.hint")}
            </span>
          </div>
          {/* A credit is never due, so it has no terms. */}
          {!isCredit(view.kind) && (
            <>
              <div className="field">
                <label htmlFor={ids.terms}>{t("invoice.terms")}</label>
                <select
                  id={ids.terms}
                  value={fields.terms}
                  onChange={(event) => change({ terms: event.target.value, dueDate: "" })}
                >
                  <option value="">{t("invoice.terms.none")}</option>
                  {(terms.data?.terms ?? [])
                    .filter((one) => one.terms.active || one.id === fields.terms)
                    .map((one) => (
                      <option key={one.id} value={one.id}>
                        {one.terms.name}
                      </option>
                    ))}
                </select>
              </div>
              <div className="field">
                <label htmlFor={ids.due}>{t("invoice.dueDate")}</label>
                <input
                  id={ids.due}
                  type="date"
                  aria-describedby={`${ids.due}-hint`}
                  value={fields.dueDate}
                  onChange={(event) => change({ dueDate: event.target.value })}
                />
                <span id={`${ids.due}-hint`} className="field-hint">
                  {!dirty && fields.dueDate === "" && view.dueDate
                    ? t("invoice.dueDate.byTerms", { date: formatDate(view.dueDate, locale) })
                    : t("invoice.dueDate.hint")}
                </span>
              </div>
            </>
          )}
          {sales ? (
            <>
              <div className="field">
                <label htmlFor={ids.order}>{t("invoice.orderRef")}</label>
                <input
                  id={ids.order}
                  type="text"
                  autoComplete="off"
                  spellCheck={false}
                  value={fields.orderRef}
                  onChange={(event) => change({ orderRef: event.target.value })}
                />
              </div>
              <div className="field">
                <label htmlFor={ids.buyer}>{t("invoice.buyerRef")}</label>
                <input
                  id={ids.buyer}
                  type="text"
                  autoComplete="off"
                  spellCheck={false}
                  value={fields.buyerRef}
                  onChange={(event) => change({ buyerRef: event.target.value })}
                />
              </div>
            </>
          ) : (
            view.kind !== "voucher" && (
              <div className="field">
                <label htmlFor={ids.theirs}>{t("invoice.theirNumber")}</label>
                <input
                  id={ids.theirs}
                  type="text"
                  autoComplete="off"
                  spellCheck={false}
                  value={fields.theirNumber}
                  onChange={(event) => change({ theirNumber: event.target.value })}
                />
              </div>
            )
          )}
        </div>
        <label className="check">
          <input
            type="checkbox"
            checked={fields.pricesIncludeTax}
            onChange={(event) => change({ pricesIncludeTax: event.target.checked })}
          />
          <span>{t("invoice.pricesIncludeTax")}</span>
        </label>

        <section className="invoice-lines" aria-labelledby={`${ids.date}-lines`}>
          <h2 id={`${ids.date}-lines`}>{t("invoice.lines")}</h2>
          <p className="field-hint">{t("invoice.lines.hint")}</p>
          <datalist id={ids.accounts}>
            {offered.map((account) => (
              <option key={account.id} value={account.path} />
            ))}
          </datalist>
          <div className="table-scroll">
            <table className="table invoice-lines-table">
              <caption className="sr-only">{t("invoice.lines")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("invoice.line.description")}</th>
                  <th scope="col" className="num">
                    {t("invoice.line.quantity")}
                  </th>
                  <th scope="col">{t("invoice.line.unit")}</th>
                  <th scope="col" className="num">
                    {t("invoice.line.price")}
                  </th>
                  <th scope="col" className="num">
                    {t("invoice.line.discount")}
                  </th>
                  <th scope="col">{t("invoice.line.account")}</th>
                  <th scope="col">{t("invoice.line.taxCode")}</th>
                  {view.kind === "voucher" && <th scope="col">{t("invoice.line.card")}</th>}
                  <th scope="col" className="num">
                    {t("invoice.line.amount")}
                  </th>
                  <th scope="col">
                    <span className="sr-only">{t("invoice.line.actions")}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {lines.map((line, index) => {
                  const saved = line.id
                    ? view.lines.find((candidate) => candidate.id === line.id)
                    : undefined;
                  const unchanged =
                    saved !== undefined &&
                    JSON.stringify(draftOf(saved, scale, locale)) === JSON.stringify(line);
                  return (
                    <tr key={line.id ?? `new-${index}`}>
                      <td>
                        <input
                          ref={(element) => {
                            firstCells.current[index] = element;
                          }}
                          type="text"
                          className="invoice-description"
                          aria-label={cell(index, "invoice.line.description")}
                          value={line.description}
                          onChange={(event) =>
                            changeLine(index, { description: event.target.value })
                          }
                          onKeyDown={onLineKey(index)}
                        />
                      </td>
                      <td className="num">
                        <input
                          type="text"
                          inputMode="decimal"
                          className="num invoice-figure"
                          aria-label={cell(index, "invoice.line.quantity")}
                          placeholder="1"
                          spellCheck={false}
                          value={line.quantity}
                          onChange={(event) => changeLine(index, { quantity: event.target.value })}
                          onKeyDown={onLineKey(index)}
                        />
                      </td>
                      <td>
                        <input
                          type="text"
                          className="invoice-unit"
                          aria-label={cell(index, "invoice.line.unit")}
                          spellCheck={false}
                          value={line.unit}
                          onChange={(event) => changeLine(index, { unit: event.target.value })}
                          onKeyDown={onLineKey(index)}
                        />
                      </td>
                      <td className="num">
                        <input
                          type="text"
                          inputMode="decimal"
                          className="num invoice-figure"
                          aria-label={cell(index, "invoice.line.price")}
                          spellCheck={false}
                          value={line.price}
                          onChange={(event) => changeLine(index, { price: event.target.value })}
                          onKeyDown={onLineKey(index)}
                        />
                      </td>
                      <td className="num">
                        <input
                          type="text"
                          inputMode="decimal"
                          className="num invoice-percent"
                          aria-label={cell(index, "invoice.line.discount")}
                          spellCheck={false}
                          value={line.discount}
                          onChange={(event) => changeLine(index, { discount: event.target.value })}
                          onKeyDown={onLineKey(index)}
                        />
                      </td>
                      <td>
                        <input
                          type="text"
                          list={ids.accounts}
                          className="invoice-account"
                          aria-label={cell(index, "invoice.line.account")}
                          autoComplete="off"
                          spellCheck={false}
                          value={line.account}
                          onChange={(event) => changeLine(index, { account: event.target.value })}
                          onKeyDown={onLineKey(index)}
                        />
                      </td>
                      <td>
                        <select
                          aria-label={cell(index, "invoice.line.taxCode")}
                          value={line.taxCode}
                          onChange={(event) => changeLine(index, { taxCode: event.target.value })}
                          onKeyDown={onLineKey(index)}
                        >
                          <option value="">{t("invoice.line.noTax")}</option>
                          {offeredCodes.map((code) => (
                            <option key={code.id} value={code.code.code}>
                              {code.code.code}
                            </option>
                          ))}
                          {line.taxCode !== "" &&
                            !offeredCodes.some((code) => code.code.code === line.taxCode) && (
                              <option value={line.taxCode}>{line.taxCode}</option>
                            )}
                        </select>
                      </td>
                      {view.kind === "voucher" && (
                        <td>
                          <input
                            type="checkbox"
                            className="invoice-card"
                            aria-label={cell(index, "invoice.line.card")}
                            checked={line.card}
                            onChange={(event) => changeLine(index, { card: event.target.checked })}
                          />
                        </td>
                      )}
                      <td className="num">
                        {unchanged && saved ? (
                          <Figure amount={saved.amount} commodity={view.currency} />
                        ) : (
                          <span className="muted" title={t("invoice.line.unsaved")}>
                            <span aria-hidden="true">—</span>
                            <span className="sr-only">{t("invoice.line.unsaved")}</span>
                          </span>
                        )}
                      </td>
                      <td>
                        <button
                          type="button"
                          className="btn btn-icon"
                          aria-label={t("invoice.line.remove", { line: index + 1 })}
                          title={t("invoice.line.remove", { line: index + 1 })}
                          onClick={() => removeLine(index)}
                        >
                          <Icon name="close" />
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <button
            type="button"
            className="btn"
            onClick={() => {
              setLines((current) => [...current, { ...BLANK_LINE }]);
              setTimeout(() => firstCells.current[lines.length]?.focus(), 0);
            }}
          >
            <Icon name="plus" />
            {t("invoice.line.add")}
          </button>
        </section>

        <Totals view={view} stale={dirty} scale={scale} />

        <div className="invoice-words">
          <div className="field">
            <label htmlFor={ids.notes}>{t("invoice.notes")}</label>
            <textarea
              id={ids.notes}
              rows={3}
              aria-describedby={`${ids.notes}-hint`}
              value={fields.notes}
              onChange={(event) => change({ notes: event.target.value })}
            />
            <span id={`${ids.notes}-hint`} className="field-hint">
              {t("invoice.notes.hint")}
            </span>
          </div>
          <div className="field">
            <label htmlFor={ids.memo}>{t("invoice.memo")}</label>
            <textarea
              id={ids.memo}
              rows={3}
              aria-describedby={`${ids.memo}-hint`}
              value={fields.memo}
              onChange={(event) => change({ memo: event.target.value })}
            />
            <span id={`${ids.memo}-hint`} className="field-hint">
              {t("invoice.memo.hint")}
            </span>
          </div>
        </div>

        <ProblemShown problem={problem} />

        <div className="invoice-actions">
          <button type="submit" className="btn btn-primary" disabled={busy || !dirty}>
            <Icon name="save" />
            {t("invoice.save")}
          </button>
          {dirty && (
            <span className="status status-warning">
              <Icon name="warning" size={18} />
              {t("invoice.unsaved")}
            </span>
          )}
          <span className="grow" />
          {view.number ? (
            <span className="muted">{t("invoice.numberKept", { number: view.number })}</span>
          ) : (
            <button type="button" className="btn btn-danger" onClick={() => setDeleting(true)}>
              <Icon name="trash" />
              {t("invoice.delete")}
            </button>
          )}
        </div>
      </form>
      <IssueDrawer
        id={issuing ? view.id : null}
        sales={sales}
        onClose={() => setIssuing(false)}
        onDone={(text) => props.onSaved(text, null)}
      />
      <ConfirmDialog
        isOpen={deleting}
        title={t("invoice.delete.title")}
        body={t("invoice.delete.body")}
        confirmLabel={t("invoice.delete")}
        cancelLabel={t("business.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setDeleting(false)}
      />
    </>
  );
}

/** A problem with what was typed, in words, brought into view. */
function ProblemShown(props: { problem: unknown }) {
  const t = useT();
  const note = useRef<HTMLDivElement>(null);
  const { problem } = props;
  useEffect(() => {
    if (problem !== null && problem !== undefined) {
      note.current?.scrollIntoView?.({ block: "nearest" });
    }
  }, [problem]);
  if (problem === null || problem === undefined) {
    return null;
  }
  return (
    <div ref={note} className="banner banner-negative" role="alert">
      <Icon name="error" />
      <span>{describeError(t, problem)}</span>
    </div>
  );
}

/** The figures at a document's foot: net, tax by part, rounding, total and what is open. */
function Totals(props: { view: InvoicePage; stale: boolean; scale: number }) {
  const t = useT();
  const locale = readerLocale();
  const { view } = props;
  const currency: CommodityView = view.currency;
  const rounding = Number(view.rounding) !== 0;
  return (
    <section className="invoice-totals" aria-label={t("invoice.totals")}>
      {props.stale && <p className="field-hint">{t("invoice.totals.stale")}</p>}
      <table className="table invoice-totals-table">
        <caption className="sr-only">{t("invoice.totals")}</caption>
        <tbody>
          <tr>
            <th scope="row">{t("invoice.net")}</th>
            <td className="num">
              <Figure amount={view.net} commodity={currency} />
            </td>
          </tr>
          {view.taxes.map((tax, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: a document's tax parts keep their order.
            <tr key={index}>
              <th scope="row">
                {t("invoice.taxPart", {
                  rate: tax.rateCode,
                  percent: tax.rate,
                  base: formatDecimal(tax.base, locale).text,
                })}
              </th>
              <td className="num">
                <Figure amount={tax.amount} commodity={currency} />
              </td>
            </tr>
          ))}
          {rounding && (
            <tr>
              <th scope="row">{t("invoice.rounding")}</th>
              <td className="num">
                <Figure amount={view.rounding} commodity={currency} />
              </td>
            </tr>
          )}
          <tr className="total">
            <th scope="row">{t("invoice.total")}</th>
            <td className="num">
              <Figure amount={view.total} commodity={currency} withSymbol />
            </td>
          </tr>
          {view.state !== "draft" && (
            <tr>
              <th scope="row">{t("invoice.open")}</th>
              <td className="num">
                <Figure amount={view.open} commodity={currency} withSymbol />
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </section>
  );
}

function IssuedDocument(props: { view: InvoicePage; onDone: (text: string) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const t = useT();
  const locale = readerLocale();
  const { view } = props;
  const sales = issuedKind(view.kind);
  // Columns no line uses are left out: they would only be empty.
  const discounted = view.lines.some((line) => line.discount !== "");
  const taxed = view.lines.some((line) => line.taxCode !== null);
  const [asking, setAsking] = useState<"send" | "cancel" | "reopen" | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const [paying, setPaying] = useState<PaymentStart | null>(null);
  const [takingApart, setTakingApart] = useState<SettledView | null>(null);
  const status = statusOf({
    kind: view.kind,
    state: view.state,
    overdue:
      view.state === "issued" &&
      Number(view.open) > 0 &&
      view.dueDate !== null &&
      view.dueDate < today(),
    sent: view.sends.length > 0,
    open: view.open,
  });
  const untouched = view.open === view.total.replace("-", "");

  async function act(command: Parameters<typeof engine.dispatch>[0], done: string) {
    setAsking(null);
    setProblem(null);
    try {
      await engine.dispatch(command);
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(done);
    } catch (error) {
      setProblem(error);
    }
  }

  async function credit() {
    setProblem(null);
    try {
      const outcome = await engine.dispatch({
        type: "saveInvoice",
        kind: view.kind === "invoice" ? "credit_note" : "supplier_credit",
        contact: view.contact.id,
        credits: view.id,
        theirNumber: "",
        orderRef: view.orderRef,
        buyerRef: view.buyerRef,
        notes: "",
        memo: "",
        lines: [],
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      if (outcome.result.type === "invoiceSaved") {
        await navigate({ to: "/business/invoice/$id", params: { id: outcome.result.id } });
      }
    } catch (error) {
      setProblem(error);
    }
  }

  const canCredit = (view.kind === "invoice" || view.kind === "bill") && view.state === "issued";
  // A document with something still open can be paid, or a credit refunded.
  const payable = view.state === "issued" && view.transaction !== null && Number(view.open) !== 0;
  // A credit note and the document it credits stay set against each other.
  const kept = new Set<string>([
    ...(view.credits ? [view.credits.id] : []),
    ...view.creditedBy.map((linked) => linked.id),
  ]);
  return (
    <>
      <div className="page-head">
        <div>
          <h1>
            {t("invoice.issuedTitle", { kind: t(KIND_WORDS[view.kind]), number: view.number })}
          </h1>
          <p>{view.contact.name}</p>
        </div>
        <div className="page-actions">
          <InvoiceStatus status={status} />
          {payable && view.transaction !== null && (
            <button
              type="button"
              className="btn btn-primary"
              onClick={() =>
                setPaying({
                  contact: view.contact.id,
                  kind: PAYING_KIND[view.kind],
                  items: [view.transaction ?? ""],
                })
              }
            >
              <Icon name="payment" />
              {t(isCredit(view.kind) ? "invoice.recordRefund" : "invoice.recordPayment")}
            </button>
          )}
          {printable(view.kind) && (
            <InvoiceFileMenu
              view={view}
              name={view.number}
              onSaved={props.onDone}
              onProblem={setProblem}
            />
          )}
          {sales && view.state === "issued" && (
            <button type="button" className="btn" onClick={() => setAsking("send")}>
              <Icon name="check" />
              {t("invoice.markSent")}
            </button>
          )}
          {canCredit && (
            <button type="button" className="btn" onClick={() => void credit()}>
              <Icon name="undo" />
              {t(sales ? "invoice.credit" : "invoice.creditBill")}
            </button>
          )}
          {view.kind === "invoice" && view.state === "issued" && untouched && (
            <button type="button" className="btn btn-danger" onClick={() => setAsking("cancel")}>
              <Icon name="close" />
              {t("invoice.cancel")}
            </button>
          )}
          {!sales && view.state === "issued" && untouched && (
            <button type="button" className="btn" onClick={() => setAsking("reopen")}>
              <Icon name="edit" />
              {t("invoice.reopen")}
            </button>
          )}
        </div>
      </div>
      <ProblemShown problem={problem} />
      <dl className="business-facts invoice-facts">
        <dt>{t("invoice.date")}</dt>
        <dd>{formatDate(view.date, locale)}</dd>
        {view.supplyDate && (
          <>
            <dt>{t("invoice.supplyDate")}</dt>
            <dd>{formatDate(view.supplyDate, locale)}</dd>
          </>
        )}
        {view.dueDate && (
          <>
            <dt>{t("invoice.dueDate")}</dt>
            <dd>{formatDate(view.dueDate, locale)}</dd>
          </>
        )}
        {view.termsName !== "" && !isCredit(view.kind) && (
          <>
            <dt>{t("invoice.terms")}</dt>
            <dd>{view.termsName}</dd>
          </>
        )}
        {view.theirNumber !== "" && (
          <>
            <dt>{t("invoice.theirNumber")}</dt>
            <dd>{view.theirNumber}</dd>
          </>
        )}
        {view.orderRef !== "" && (
          <>
            <dt>{t("invoice.orderRef")}</dt>
            <dd>{view.orderRef}</dd>
          </>
        )}
        {view.buyerRef !== "" && (
          <>
            <dt>{t("invoice.buyerRef")}</dt>
            <dd>{view.buyerRef}</dd>
          </>
        )}
        {view.credits && (
          <>
            <dt>{t("invoice.credits")}</dt>
            <dd>
              <Link to="/business/invoice/$id" params={{ id: view.credits.id }}>
                {view.credits.number}
              </Link>
            </dd>
          </>
        )}
        {view.creditedBy.length > 0 && (
          <>
            <dt>{t("invoice.creditedBy")}</dt>
            <dd>
              {view.creditedBy.map((linked, index) => (
                <span key={linked.id}>
                  {index > 0 && ", "}
                  <Link to="/business/invoice/$id" params={{ id: linked.id }}>
                    {linked.number === "" ? t("invoice.status.draft") : linked.number}
                  </Link>
                </span>
              ))}
            </dd>
          </>
        )}
        {view.document && (
          <>
            <dt>{t("invoice.enteredFrom")}</dt>
            <dd>
              <Link to="/documents/all" search={{ doc: view.document.id }}>
                {view.document.title}
              </Link>
            </dd>
          </>
        )}
        {view.account && view.transaction && (
          <>
            <dt>{t("invoice.posted")}</dt>
            <dd>
              <Link
                to="/account/$accountId"
                params={{ accountId: view.account.id }}
                search={{ q: view.number }}
              >
                {t("invoice.posted.link", { account: view.account.path })}
              </Link>
            </dd>
          </>
        )}
        {view.sends.map((sent) => (
          <SentFact key={sent.at} sent={sent} />
        ))}
      </dl>

      <div className="table-scroll">
        <table className="table">
          <caption className="sr-only">{t("invoice.lines")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("invoice.line.description")}</th>
              <th scope="col" className="num">
                {t("invoice.line.quantity")}
              </th>
              <th scope="col" className="num">
                {t("invoice.line.price")}
              </th>
              {discounted && (
                <th scope="col" className="num">
                  {t("invoice.line.discount")}
                </th>
              )}
              {taxed && <th scope="col">{t("invoice.line.taxCode")}</th>}
              <th scope="col" className="num">
                {t("invoice.line.amount")}
              </th>
            </tr>
          </thead>
          <tbody>
            {view.lines.map((line) => (
              <tr key={line.id}>
                <td>
                  {line.description}
                  {line.card && <span className="invoice-kind">{t("invoice.line.card")}</span>}
                </td>
                <td className="num">
                  {shown(line.quantity, locale)} {line.unit}
                </td>
                <td className="num">{shownPrice(line.price, view.currency.scale, locale)}</td>
                {discounted && (
                  <td className="num">
                    {line.discount === "" ? "" : `${shown(line.discount, locale)}%`}
                  </td>
                )}
                {taxed && <td>{line.taxCode?.code ?? ""}</td>}
                <td className="num">
                  <Figure amount={line.amount} commodity={view.currency} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <Totals view={view} stale={false} scale={view.currency.scale} />
      {view.notes !== "" && <p className="invoice-notes">{view.notes}</p>}

      {view.state !== "draft" && (
        <section className="settled-by" aria-labelledby="invoice-settled-by">
          <h2 id="invoice-settled-by">{t("invoice.settledBy")}</h2>
          {view.settledBy.length === 0 ? (
            <p className="muted">{t("invoice.settledBy.none")}</p>
          ) : (
            <div className="table-scroll">
              <table className="table">
                <caption className="sr-only">{t("invoice.settledBy")}</caption>
                <thead>
                  <tr>
                    <th scope="col">{t("invoice.settledBy.item")}</th>
                    <th scope="col">{t("invoice.settledBy.date")}</th>
                    <th scope="col" className="num">
                      {t("invoice.settledBy.amount")}
                    </th>
                    <th scope="col">
                      <span className="sr-only">{t("invoice.settledBy.actions")}</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {view.settledBy.map((settled) => (
                    <tr key={settled.allocation}>
                      <td>
                        <ItemLink item={settled} />
                      </td>
                      <td className="invoice-date">{formatDate(settled.date, locale)}</td>
                      <td className="num">
                        <Figure amount={settled.amount} commodity={view.currency} />
                      </td>
                      <td>
                        {(settled.invoice === null || !kept.has(settled.invoice)) && (
                          <div className="row-actions">
                            <button
                              type="button"
                              className="btn"
                              aria-label={t("invoice.takeApart.label", {
                                number: itemName(t, settled),
                              })}
                              onClick={() => setTakingApart(settled)}
                            >
                              <Icon name="close" />
                              {t("invoice.takeApart")}
                            </button>
                          </div>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
      )}

      <PaymentDrawer start={paying} onClose={() => setPaying(null)} onDone={props.onDone} />
      <ConfirmDialog
        isOpen={takingApart !== null}
        title={t("invoice.takeApart.title", {
          number: takingApart ? itemName(t, takingApart) : "",
          document: view.number,
        })}
        body={t("invoice.takeApart.body")}
        confirmLabel={t("invoice.takeApart")}
        cancelLabel={t("business.cancel")}
        onConfirm={() => {
          if (takingApart) {
            void act(
              { type: "unallocate", ids: [takingApart.allocation] },
              t("invoice.takeApart.done", {
                number: itemName(t, takingApart),
                document: view.number,
              }),
            );
            setTakingApart(null);
          }
        }}
        onCancel={() => setTakingApart(null)}
      />

      <ConfirmDialog
        isOpen={asking === "send"}
        tone="commit"
        title={t("invoice.markSent.title", { number: view.number })}
        body={t("invoice.markSent.body")}
        confirmLabel={t("invoice.markSent")}
        cancelLabel={t("business.cancel")}
        onConfirm={() =>
          void act(
            { type: "markSent", id: view.id, note: "" },
            t("invoice.markSent.done", { number: view.number }),
          )
        }
        onCancel={() => setAsking(null)}
      />
      <ConfirmDialog
        isOpen={asking === "cancel"}
        title={t("invoice.cancel.title", { number: view.number })}
        body={t("invoice.cancel.body")}
        confirmLabel={t("invoice.cancel")}
        cancelLabel={t("business.cancel")}
        onConfirm={() =>
          void act(
            { type: "cancelInvoice", id: view.id },
            t("invoice.cancel.done", { number: view.number }),
          )
        }
        onCancel={() => setAsking(null)}
      />
      <ConfirmDialog
        isOpen={asking === "reopen"}
        title={t("invoice.reopen.title", { number: view.number })}
        body={t("invoice.reopen.body")}
        confirmLabel={t("invoice.reopen")}
        cancelLabel={t("business.cancel")}
        onConfirm={() =>
          void act(
            { type: "reopenBill", id: view.id },
            t("invoice.reopen.done", { number: view.number }),
          )
        }
        onCancel={() => setAsking(null)}
      />
    </>
  );
}

/** The words for each kind of file a document goes out as. */
const FORMAT_WORDS: Record<string, MessageId> = {
  pdf: "invoice.sent.format.pdf",
  factur_x: "invoice.sent.format.factur_x",
  xrechnung: "invoice.sent.format.xrechnung",
};

/** One time the document went out: marked as sent, or saved as a file with the copy kept. */
function SentFact(props: { sent: InvoiceSentView }) {
  const t = useT();
  const { sent } = props;
  const date = formatDate(sent.at.slice(0, 10), readerLocale());
  const format = FORMAT_WORDS[sent.format];
  return (
    <>
      <dt>{t("invoice.sent")}</dt>
      <dd>
        {sent.how === "saved"
          ? t("invoice.sent.saved", { date, format: format ? t(format) : sent.format })
          : t("invoice.sent.on", { date })}
        {sent.note !== "" && `: ${sent.note}`}
        {sent.copy && (
          <>
            {" · "}
            <Link to="/documents/all" search={{ doc: sent.copy.id }}>
              {t("invoice.sent.copy")}
            </Link>
          </>
        )}
      </dd>
    </>
  );
}
