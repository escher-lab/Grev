// One business document on its own page. A draft is written in place, line by line from the
// keyboard as the register is: Tab between fields, and Enter saves the draft and, on its last
// line, starts the next. Its totals and its tax by code stand at its foot, as the engine worked
// them out when it was last saved. It can be put into another currency: its prices stay as they
// are typed, and what that takes off it is said before it is saved. An issued document is read
// only, with what can still be done with it: marked as sent, credited, cancelled, repeated, or
// for a bill, taken back to a draft. A quote is answered, accepted or declined, and an accepted
// one made into an invoice. A repeating invoice's template is written as a draft is, with how it
// repeats beside it.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import {
  type KeyboardEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { PageProblem } from "../../components/PageProblem";
import { TableScroll } from "../../components/TableScroll";
import type {
  AccountRef,
  CommodityView,
  CostToCharge,
  InvoiceKind,
  InvoiceLineInput,
  InvoicePage,
  InvoicePageLine,
  InvoiceSentView,
  JobSummary,
  PaymentKind,
  ScheduleView,
  SettledView,
} from "../../engine";
import { EngineError, toEngineError } from "../../engine";
import { formatDecimal, readerLocale, withUnit } from "../../format/amount";
import { currencyName } from "../../format/currency";
import { dayOf, evaluateFigure, formatDate, numberMarks, today } from "../../format/entry";
import { describeError, type MessageId, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";
import { useAnnouncement, useSayOnward } from "../inbox/InboxFrame";
import { describeRepeat } from "../schedules/draft";
import { CostsDrawer } from "./CostsDrawer";
import { countryVatName, vatLeftOutWords } from "./countryVat";
import { InvoiceFileMenu, printable } from "./InvoiceFileMenu";
import { InvoiceStatus, issuedKind, KIND_WORDS, posts, statusOf } from "./InvoiceStatus";
import { IssueDrawer } from "./IssueDrawer";
import { ItemLink, itemName } from "./openItems";
import { PaymentDrawer, type PaymentStart } from "./PaymentDrawer";
import { NewAccountNote } from "./parts";
import { RepeatDrawer } from "./RepeatDrawer";

const route = getRouteApi("/business/invoice/$id");

/** What a draft's page goes on to: the cursor in one of its lines, a drawer opened, or what went
 * wrong with its file said. Saving a draft starts its editor again, so the page keeps this until
 * the editor that is there takes it up. */
type Onward = { line: number } | { drawer: "issue" | "repeat" } | { problem: unknown };

export function InvoiceScreen() {
  const { id } = route.useParams();
  const engine = useEngine();
  const t = useT();
  // It cannot be asked for once it is deleted, and it is here until another page has opened.
  const [going, setGoing] = useState(false);
  const page = useQuery({
    queryKey: keys.invoice(id),
    queryFn: () => engine.invoice(id),
    enabled: !going,
  });
  const [announcement, announce] = useAnnouncement(id);
  const [onward, setOnward] = useState<Onward | null>(null);
  const takenUp = useCallback(() => setOnward(null), []);
  const view = page.data;
  const sales = view ? issuedKind(view.kind) : true;
  return (
    <main className="main">
      <div className="page business-page invoice-page">
        <ProblemBanner />
        {view?.kind === "template" ? (
          // A repeating invoice is listed with its schedule.
          <Link to="/schedules" className="back-link">
            <Icon name="chevronLeft" />
            {t("invoice.back.schedules")}
          </Link>
        ) : (
          <Link to={sales ? "/business" : "/business/purchases"} className="back-link">
            <Icon name="chevronLeft" />
            {t(sales ? "invoice.back.sales" : "invoice.back.purchases")}
          </Link>
        )}
        <p className="register-note" role="status">
          {announcement}
        </p>
        {page.isError && toEngineError(page.error).code === "invoice.not_found" ? (
          // Undo, or deleting a draft, can take away the document this page was showing.
          <PageProblem title={t("invoice.gone.title")} gone>
            {t("invoice.gone")}
          </PageProblem>
        ) : page.isError ? (
          <PageProblem title={t("invoice.gone.title")}>{describeError(t, page.error)}</PageProblem>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : view.state === "draft" ? (
          <DraftDocument
            key={versionOf(view)}
            view={view}
            onward={onward}
            onOnward={setOnward}
            onTakenUp={takenUp}
            onSaved={announce}
            onDeleting={setGoing}
          />
        ) : (
          <IssuedDocument view={view} onDone={announce} />
        )}
      </div>
    </main>
  );
}

/** Jobs grouped by whom they are for, in the order they come. */
function byContact(jobs: readonly JobSummary[]): [string, JobSummary[]][] {
  const groups = new Map<string, JobSummary[]>();
  for (const job of jobs) {
    groups.set(job.contactName, [...(groups.get(job.contactName) ?? []), job]);
  }
  return [...groups.entries()];
}

/** A job as it is named in a list: its number and name, or its name alone. */
function jobLabel(job: { number: string; name: string }): string {
  return job.number === "" ? job.name : `${job.number} ${job.name}`;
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
  // A quote and a template ask for nothing to be paid; these are never offered.
  quote: "received",
  template: "received",
  bill: "paid",
  supplier_credit: "refund_from_them",
  voucher: "paid",
};

/** The payment that settles the same document where it is owed the other way round. */
const OTHER_WAY: Record<PaymentKind, PaymentKind> = {
  received: "refund_to_them",
  refund_to_them: "received",
  paid: "refund_from_them",
  refund_from_them: "paid",
};

/** The payment that settles what is open on a document. What is below nothing, as an invoice
 * that gives back more than it charges is, is money the other way. */
function payingKind(view: InvoicePage): PaymentKind {
  const kind = PAYING_KIND[view.kind];
  return view.open.startsWith("-") ? OTHER_WAY[kind] : kind;
}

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
    view.currency.code,
    view.pricesIncludeTax,
    view.job,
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
  /** The line's own job, by id; empty for the document's. */
  job: string;
  /** For a bill's or voucher's line, the customer it is charged on to, by id. */
  chargeTo: string;
  /** For an invoice's line, the cost it charges on, by its line's id. */
  charges?: string;
  /** The days it was for, as `YYYY-MM-DD`: shown under it, and kept as they are. */
  periodFrom?: string;
  periodTo?: string;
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
  job: "",
  chargeTo: "",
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
    job: line.job?.id ?? "",
    chargeTo: line.chargeTo?.id ?? "",
    ...(line.charges ? { charges: line.charges.line } : {}),
    ...(line.periodFrom ? { periodFrom: line.periodFrom } : {}),
    ...(line.periodTo ? { periodTo: line.periodTo } : {}),
  };
}

/** Which of the days a line was for are given, as the words that say them are chosen. */
function daysOf(from: string, to: string): "none" | "day" | "both" | "from" | "to" {
  if (from === "" && to === "") {
    return "none";
  }
  if (from === to) {
    return "day";
  }
  if (from !== "" && to !== "") {
    return "both";
  }
  return from !== "" ? "from" : "to";
}

function DraftDocument(props: {
  view: InvoicePage;
  onward: Onward | null;
  /** Has the page go on to something once the draft is back. */
  onOnward: (next: Onward) => void;
  /** What the page was to go on to has been taken up. */
  onTakenUp: () => void;
  onSaved: (text: string) => void;
  /** Hears that the draft is being deleted, or is to stay after all. */
  onDeleting: (deleting: boolean) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const sayOnward = useSayOnward();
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
    job: useId(),
    currency: useId(),
  };
  const template = view.kind === "template";
  const quote = view.kind === "quote";
  // A bill's or voucher's line may be charged on to a customer, and for one of their jobs.
  const charging = view.kind === "bill" || view.kind === "voucher";
  // A repeating invoice gives every invoice it makes its lines as they are, days and all, so
  // the same days would come round each time: only other documents' lines are given days to
  // change, and any a template's lines have are only said.
  const days = !template;
  const terms = useQuery({ queryKey: keys.terms, queryFn: () => engine.terms() });
  const contactJobs = useQuery({
    queryKey: keys.jobs(view.contact.id, true, ""),
    queryFn: () => engine.jobs({ contact: view.contact.id, closed: true, search: "" }),
  });
  const openJobs = useQuery({
    queryKey: keys.jobs("", false, ""),
    queryFn: () => engine.jobs({ closed: false, search: "" }),
    enabled: charging,
  });
  const customers = useQuery({
    queryKey: keys.contacts("customer", "", false),
    queryFn: () => engine.contacts({ role: "customer", search: "", inactive: false }),
    enabled: charging,
  });
  const codes = useQuery({ queryKey: keys.taxCodes(""), queryFn: () => engine.taxCodes({}) });
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const currencies = useQuery({ queryKey: keys.currencies, queryFn: () => engine.currencies() });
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
    currency: view.currency.code,
    pricesIncludeTax: view.pricesIncludeTax,
    job: view.job?.id ?? "",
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
  const [repeating, setRepeating] = useState(false);
  const [addingCosts, setAddingCosts] = useState(false);
  const firstCells = useRef<(HTMLInputElement | null)[]>([]);

  // The saved draft may have come back as a new editor, which goes on where the last one was
  // going. The cursor goes to the line after the one saved, and to a new line after the last, so
  // this waits for that line to be drawn. Then it says it is done, so that a later reload leaves
  // the cursor where it is and opens nothing again.
  const { onward, onTakenUp } = props;
  useEffect(() => {
    if (onward === null) {
      return;
    }
    if ("line" in onward) {
      const wanted = onward.line;
      if (wanted >= lines.length) {
        setLines((now) => (wanted >= now.length ? [...now, { ...BLANK_LINE }] : now));
        return;
      }
      firstCells.current[wanted]?.focus();
    } else if ("drawer" in onward) {
      (onward.drawer === "issue" ? setIssuing : setRepeating)(true);
    } else {
      setProblem(onward.problem);
    }
    onTakenUp();
  }, [onward, lines.length, onTakenUp]);

  const offered = offeredAccounts(accounts.data?.accounts ?? [], {
    kinds: sales ? ["income"] : ["expense", "asset"],
  });
  const offeredCodes = (codes.data?.codes ?? []).filter(
    (code) => code.code.active && !code.fixed && (sales ? code.code.sales : code.code.purchases),
  );
  // The currencies to choose from, those the book has first.
  const inBook = [
    ...new Map(
      [
        ...(accounts.data ? [accounts.data.baseCurrency] : []),
        view.currency,
        ...(accounts.data?.accounts ?? []).map((account) => account.commodity),
      ]
        .filter((commodity) => commodity.kind === "currency")
        .map((commodity) => [commodity.code, commodity]),
    ).values(),
  ];
  const otherCurrencies = (currencies.data ?? []).filter(
    (choice) => !inBook.some((commodity) => commodity.code === choice.code),
  );
  // Another currency chosen changes no price. A cost can go only on an invoice in its own, so the
  // lines that charge one on come off when the draft is saved; until then they stay in sight, and
  // choosing the old currency again keeps them.
  const rechosen = fields.currency !== view.currency.code;
  const comesOff = (line: LineDraft) => rechosen && line.charges !== undefined;
  const comingOff = lines.filter(comesOff).length;
  const priced = lines.some((line) => line.price.trim() !== "" && !comesOff(line));
  // The lines that are sent, each with its place on the page: not a blank one, nor one that
  // comes off.
  const sent = [...lines.entries()].filter(
    ([, line]) =>
      !comesOff(line) && (line.description.trim() !== "" || line.price.trim() !== "" || line.id),
  );
  // The contact's jobs, open ones and the one the draft names; a closed one says so.
  const documentJobs = (contactJobs.data?.jobs ?? []).filter(
    (job) => job.open || job.id === fields.job,
  );
  /** The jobs a bill's line may name: the supplier's own and those of the customer it is
   * charged on to, else any open one; with the one it names already. */
  const lineJobs = (line: LineDraft, saved: InvoicePageLine | undefined): JobSummary[] => {
    const offered = (openJobs.data?.jobs ?? []).filter(
      (job) =>
        line.chargeTo === "" || job.contact === line.chargeTo || job.contact === view.contact.id,
    );
    if (saved?.job && saved.job.id === line.job && !offered.some((job) => job.id === line.job)) {
      return [
        ...offered,
        {
          id: saved.job.id,
          number: saved.job.number,
          name: saved.job.name,
          contact: line.chargeTo,
          contactName: saved.chargeTo?.name ?? view.contact.name,
          reference: "",
          rate: "",
          open: false,
          figures: { income: "", costs: "", margin: "", otherCurrencies: 0 },
          costsWaiting: 0,
        },
      ];
    }
    return offered;
  };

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

  /** The lines as the engine takes them, or the first that cannot be read, by its place. */
  function inputs(): InvoiceLineInput[] | { line: number; why: string } {
    const result: InvoiceLineInput[] = [];
    for (const [index, line] of sent) {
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
        job: line.job,
        chargeTo: line.chargeTo,
        ...(line.charges ? { charges: line.charges } : {}),
        ...(line.periodFrom ? { periodFrom: line.periodFrom } : {}),
        ...(line.periodTo ? { periodTo: line.periodTo } : {}),
      });
    }
    return result;
  }

  /** What the engine says of a line, by that line's place on the page: it counts those sent. */
  function placed(error: unknown): unknown {
    const { code, message, details } = toEngineError(error);
    const place = code === "invoice.line" ? sent[Number(details.line) - 1]?.[0] : undefined;
    return place === undefined
      ? error
      : new EngineError({ code, message, details: { ...details, line: String(place + 1) } });
  }

  /** Saves the draft, and goes on to `next` once it is back. */
  async function save(next?: Onward): Promise<boolean> {
    const stopped = await send([]);
    if (stopped !== null) {
      setProblem(stopped);
      return false;
    }
    props.onSaved(t(template ? "template.saved" : "invoice.saved"));
    if (next) {
      props.onOnward(next);
    }
    return true;
  }

  /** Saves the draft with costs to charge on added as lines; gives back what stopped it. */
  async function addCosts(costs: CostToCharge[]): Promise<unknown> {
    const stopped = await send(costs);
    if (stopped === null) {
      props.onSaved(t("costs.added", { count: costs.length }));
    }
    return stopped;
  }

  /** Sends the draft as it stands, with any costs to add; gives back what stopped it, or null. */
  async function send(costs: CostToCharge[]): Promise<unknown> {
    const lineInputs = inputs();
    if (!Array.isArray(lineInputs)) {
      return {
        code: "invoice.line",
        message: "a line cannot be read",
        details: { line: String(lineInputs.line), why: lineInputs.why },
      };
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
        // A credit is always in the currency of what it credits.
        currency: view.credits ? undefined : fields.currency,
        pricesIncludeTax: fields.pricesIncludeTax,
        theirNumber: fields.theirNumber,
        orderRef: fields.orderRef,
        buyerRef: fields.buyerRef,
        notes: fields.notes,
        memo: fields.memo,
        job: fields.job,
        lines: lineInputs,
        costs,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setDirty(false);
      return null;
    } catch (error) {
      return placed(error);
    } finally {
      setBusy(false);
    }
  }

  /** Opens a drawer about the draft as it is typed, so its changes are saved first. */
  function open(drawer: "issue" | "repeat") {
    if (dirty) {
      void save({ drawer });
    } else {
      props.onOnward({ drawer });
    }
  }

  async function remove() {
    setDeleting(false);
    props.onDeleting(true);
    try {
      await engine.dispatch({ type: "deleteInvoice", id: view.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      sayOnward(t(template ? "template.deleted" : "invoice.deleted"));
      await navigate({
        to: template ? "/schedules" : sales ? "/business" : "/business/purchases",
      });
    } catch (error) {
      props.onDeleting(false);
      setProblem(error);
    }
  }

  /** Enter in a line saves the draft, and on the last line starts the next one. */
  const onLineKey = (index: number) => (event: KeyboardEvent<HTMLElement>) => {
    if (event.key !== "Enter" || event.shiftKey || event.altKey) {
      return;
    }
    event.preventDefault();
    // Lines above it that come off are gone once it is saved.
    const above = lines.slice(0, index + 1).filter((line) => !comesOff(line)).length;
    void save({ line: above });
  };

  const scale = view.currency.scale;
  // The row under a line's fields, for the days it was for, spans every column.
  const columns = 9 + (charging ? 2 : 0) + (view.kind === "voucher" ? 1 : 0);
  const cell = (index: number, label: MessageId) =>
    t("invoice.line.cell", { line: index + 1, field: t(label) });
  // A bill taken back to a draft keeps its number, so the number stays in sight.
  const draftTitle = t("invoice.draftTitle", { kind: view.kind });
  const title = view.number
    ? t("invoice.draftNumbered", { title: draftTitle, number: view.number })
    : draftTitle;
  const lack = view.problems[0];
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
          {view.quote && (
            <p>
              {t("invoice.fromQuote")}{" "}
              <Link to="/business/invoice/$id" params={{ id: view.quote.id }}>
                {view.quote.number}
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
          <InvoiceStatus status={template ? "repeating" : "draft"} />
          {printable(view.kind) && (
            <InvoiceFileMenu
              view={view}
              name={t("invoiceFile.draftName", { title, name: view.contact.name })}
              prepare={async () => !dirty || (await save())}
              onSaved={props.onSaved}
              onProblem={(problem) => props.onOnward({ problem })}
            />
          )}
          {template ? (
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy}
              onClick={() => open("repeat")}
            >
              <Icon name="repeat" />
              {t("template.change")}
            </button>
          ) : (
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy}
              onClick={() => open("issue")}
            >
              <Icon name="check" />
              {t(sales ? "invoice.issue" : "invoice.enter")}
            </button>
          )}
        </div>
      </div>

      {template && view.schedule && (
        <TemplateFacts schedule={view.schedule} issues={view.repeatIssues} makes={view.makes} />
      )}

      {lack && !dirty && (
        <div className="banner banner-warning" role="status">
          <Icon name="warning" />
          <span>
            {/* A rate can be typed as it is issued, so its lack stops nothing but a template. */}
            {lack.code === "invoice.rate" && lack.details.from === view.currency.code
              ? t(
                  template
                    ? "invoice.problems.rate.template"
                    : sales
                      ? "invoice.problems.rate"
                      : "invoice.problems.rate.enter",
                  {
                    from: lack.details.from,
                    to: lack.details.to ?? "",
                    date: formatDate(lack.details.date ?? view.date, locale),
                  },
                )
              : t(sales ? "invoice.problems" : "invoice.problems.enter", {
                  problem: describeError(t, lack),
                })}
          </span>
        </div>
      )}

      <form
        className="invoice-form"
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <div className="invoice-fields">
          {/* Each invoice a template makes is dated by its schedule. */}
          {!template && (
            <>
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
                  {view.credits
                    ? t("invoice.supplyDate.hint.credit", { number: view.credits.number })
                    : t("invoice.supplyDate.hint")}
                </span>
              </div>
            </>
          )}
          {/* A credit is never due, so it has no terms. */}
          {!isCredit(view.kind) && (
            <>
              <div className="field">
                <label htmlFor={ids.terms}>{t("invoice.terms")}</label>
                <select
                  id={ids.terms}
                  value={fields.terms}
                  onChange={(event) =>
                    // How long a quote holds is not something its terms decide.
                    change(
                      quote
                        ? { terms: event.target.value }
                        : { terms: event.target.value, dueDate: "" },
                    )
                  }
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
              {quote ? (
                <div className="field">
                  <label htmlFor={ids.due}>{t("invoice.validUntil")}</label>
                  <input
                    id={ids.due}
                    type="date"
                    aria-describedby={`${ids.due}-hint`}
                    value={fields.dueDate}
                    onChange={(event) => change({ dueDate: event.target.value })}
                  />
                  <span id={`${ids.due}-hint`} className="field-hint">
                    {t("invoice.validUntil.hint")}
                  </span>
                </div>
              ) : (
                !template && (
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
                        ? t("invoice.dueDate.byTerms", {
                            date: formatDate(view.dueDate, locale),
                          })
                        : t("invoice.dueDate.hint")}
                    </span>
                  </div>
                )
              )}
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
          {(documentJobs.length > 0 || fields.job !== "") && (
            <div className="field">
              <label htmlFor={ids.job}>{t("invoice.job")}</label>
              <select
                id={ids.job}
                value={fields.job}
                onChange={(event) => change({ job: event.target.value })}
              >
                <option value="">{t("invoice.job.none")}</option>
                {documentJobs.map((job) => (
                  <option key={job.id} value={job.id}>
                    {job.open ? jobLabel(job) : t("invoice.job.closed", { job: jobLabel(job) })}
                  </option>
                ))}
                {view.job &&
                  view.job.id === fields.job &&
                  !documentJobs.some((job) => job.id === fields.job) && (
                    <option value={view.job.id}>{jobLabel(view.job)}</option>
                  )}
              </select>
            </div>
          )}
          {view.credits ? (
            <div className="field">
              <span className="field-label">{t("invoice.currency")}</span>
              <span>
                {view.currency.code} · {currencyName(locale, view.currency)}
              </span>
              <span className="field-hint">
                {t("invoice.currency.credit", { number: view.credits.number })}
              </span>
            </div>
          ) : (
            <div className="field">
              <label htmlFor={ids.currency}>{t("invoice.currency")}</label>
              <select
                id={ids.currency}
                aria-describedby={`${ids.currency}-hint`}
                value={fields.currency}
                onChange={(event) => change({ currency: event.target.value })}
              >
                <optgroup label={t("invoice.currency.book")}>
                  {inBook.map((commodity) => (
                    <option key={commodity.code} value={commodity.code}>
                      {commodity.code} · {currencyName(locale, commodity)}
                    </option>
                  ))}
                </optgroup>
                <optgroup label={t("invoice.currency.others")}>
                  {otherCurrencies.map((choice) => (
                    <option key={choice.code} value={choice.code}>
                      {choice.code} · {currencyName(locale, choice)}
                    </option>
                  ))}
                </optgroup>
              </select>
              {/* There from the start, so that what it comes to say is read out. */}
              <span id={`${ids.currency}-hint`} className="field-hint" role="status">
                {rechosen && priced && t("invoice.currency.asTyped", { currency: fields.currency })}
              </span>
            </div>
          )}
        </div>
        {comingOff > 0 && (
          <div className="banner banner-warning" role="status">
            <Icon name="warning" />
            <span>
              {t("invoice.currency.costs", {
                count: comingOff,
                was: view.currency.code,
                currency: fields.currency,
              })}
            </span>
          </div>
        )}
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
          <TableScroll>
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
                  {charging && (
                    <>
                      <th scope="col">{t("invoice.line.chargeTo")}</th>
                      <th scope="col">{t("invoice.line.job")}</th>
                    </>
                  )}
                  {view.kind === "voucher" && <th scope="col">{t("invoice.line.card")}</th>}
                  <th scope="col" className="num">
                    {t("invoice.line.amount")}
                  </th>
                  <th scope="col">
                    <span className="sr-only">{t("invoice.line.actions")}</span>
                  </th>
                </tr>
              </thead>
              {lines.map((line, index) => {
                const saved = line.id
                  ? view.lines.find((candidate) => candidate.id === line.id)
                  : undefined;
                const off = comesOff(line);
                const unchanged =
                  saved !== undefined &&
                  !off &&
                  JSON.stringify(draftOf(saved, scale, locale)) === JSON.stringify(line);
                return (
                  // A line is a group of rows: its fields, then the days it was for under them.
                  <tbody key={line.id ?? `new-${index}`} className="invoice-line">
                    <tr>
                      <td>
                        <input
                          ref={(element) => {
                            firstCells.current[index] = element;
                          }}
                          type="text"
                          className="invoice-description"
                          aria-label={cell(index, "invoice.line.description")}
                          disabled={off}
                          value={line.description}
                          onChange={(event) =>
                            changeLine(index, { description: event.target.value })
                          }
                          onKeyDown={onLineKey(index)}
                        />
                        {saved && (
                          <LineNotes
                            line={saved}
                            documentJob={fields.job}
                            inFields={charging}
                            daysInFields={days && !off}
                          />
                        )}
                        {off && (
                          <span className="status status-warning">
                            <Icon name="warning" size={18} />
                            {t("invoice.line.comesOff")}
                          </span>
                        )}
                      </td>
                      <td className="num">
                        <input
                          type="text"
                          inputMode="decimal"
                          className="num invoice-figure"
                          aria-label={cell(index, "invoice.line.quantity")}
                          placeholder="1"
                          spellCheck={false}
                          disabled={off}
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
                          disabled={off}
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
                          disabled={off}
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
                          disabled={off}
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
                          disabled={off}
                          value={line.account}
                          onChange={(event) => changeLine(index, { account: event.target.value })}
                          onKeyDown={onLineKey(index)}
                        />
                      </td>
                      <td>
                        <select
                          className="invoice-code"
                          aria-label={cell(index, "invoice.line.taxCode")}
                          disabled={off}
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
                      {charging && (
                        <>
                          <td>
                            <select
                              className="invoice-contact-choice"
                              aria-label={cell(index, "invoice.line.chargeTo")}
                              value={line.chargeTo}
                              onChange={(event) => {
                                const chargeTo = event.target.value;
                                // A line charged on keeps a job only if it is that customer's.
                                const job = (openJobs.data?.jobs ?? []).find(
                                  (one) => one.id === line.job,
                                );
                                const keeps =
                                  !job ||
                                  chargeTo === "" ||
                                  job.contact === chargeTo ||
                                  job.contact === view.contact.id;
                                changeLine(index, { chargeTo, job: keeps ? line.job : "" });
                              }}
                              onKeyDown={onLineKey(index)}
                            >
                              <option value="">{t("invoice.line.chargeTo.none")}</option>
                              {(customers.data?.contacts ?? []).map((customer) => (
                                <option key={customer.id} value={customer.id}>
                                  {customer.name}
                                </option>
                              ))}
                              {saved?.chargeTo &&
                                saved.chargeTo.id === line.chargeTo &&
                                !(customers.data?.contacts ?? []).some(
                                  (customer) => customer.id === line.chargeTo,
                                ) && (
                                  <option value={saved.chargeTo.id}>{saved.chargeTo.name}</option>
                                )}
                            </select>
                          </td>
                          <td>
                            <select
                              className="invoice-job-choice"
                              aria-label={cell(index, "invoice.line.job")}
                              value={line.job}
                              onChange={(event) => changeLine(index, { job: event.target.value })}
                              onKeyDown={onLineKey(index)}
                            >
                              <option value="">{t("invoice.line.job.none")}</option>
                              {byContact(lineJobs(line, saved)).map(([name, jobs]) => (
                                <optgroup key={name} label={name}>
                                  {jobs.map((job) => (
                                    <option key={job.id} value={job.id}>
                                      {jobLabel(job)}
                                    </option>
                                  ))}
                                </optgroup>
                              ))}
                            </select>
                          </td>
                        </>
                      )}
                      {view.kind === "voucher" && (
                        <td>
                          <label className="inbox-check">
                            <input
                              type="checkbox"
                              aria-label={cell(index, "invoice.line.card")}
                              checked={line.card}
                              onChange={(event) =>
                                changeLine(index, { card: event.target.checked })
                              }
                            />
                          </label>
                        </td>
                      )}
                      <td className="num invoice-line-amount">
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
                    {days && !off && (
                      <tr className="invoice-line-days">
                        <td colSpan={columns}>
                          <LineDays
                            line={line}
                            number={index + 1}
                            onChange={(patch) => changeLine(index, patch)}
                            onKeyDown={onLineKey(index)}
                          />
                        </td>
                      </tr>
                    )}
                  </tbody>
                );
              })}
            </table>
          </TableScroll>
          <div className="invoice-line-actions">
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
            {view.kind === "invoice" && view.costsWaiting > 0 && !rechosen && (
              <button type="button" className="btn" onClick={() => setAddingCosts(true)}>
                <Icon name="job" />
                {t("invoice.costs", { count: view.costsWaiting })}
              </button>
            )}
          </div>
          {/* Which costs wait in the currency now chosen is known once the draft is saved in it. */}
          {rechosen
            ? view.costsWaiting + view.costsElsewhere > 0 && (
                <p className="muted">{t("costs.unsaved", { currency: fields.currency })}</p>
              )
            : view.costsElsewhere > 0 && (
                <p className="muted">{t("costs.elsewhere", { count: view.costsElsewhere })}</p>
              )}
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
              {t(template ? "template.delete" : "invoice.delete")}
            </button>
          )}
        </div>
      </form>
      <IssueDrawer
        id={issuing ? view.id : null}
        sales={sales}
        onClose={() => setIssuing(false)}
        onDone={props.onSaved}
      />
      <ConfirmDialog
        isOpen={deleting}
        title={t(template ? "template.delete.title" : "invoice.delete.title")}
        body={t(template ? "template.delete.body" : "invoice.delete.body")}
        confirmLabel={t(template ? "template.delete" : "invoice.delete")}
        cancelLabel={t("business.cancel")}
        onConfirm={() => void remove()}
        onCancel={() => setDeleting(false)}
      />
      <CostsDrawer
        view={addingCosts ? view : null}
        onClose={() => setAddingCosts(false)}
        onAdd={addCosts}
      />
      <RepeatDrawer
        view={repeating ? view : null}
        onClose={() => setRepeating(false)}
        onDone={props.onSaved}
      />
    </>
  );
}

/** How a repeating invoice repeats: the pattern, the next date, and what each invoice is. */
function TemplateFacts(props: {
  schedule: ScheduleView;
  issues: boolean;
  /** The account the first invoice issued would make, if any. */
  makes: AccountRef | null;
}) {
  const t = useT();
  const locale = readerLocale();
  const { schedule } = props;
  return (
    <>
      {!schedule.enabled && (
        <div className="banner banner-warning" role="status">
          <Icon name="pause" />
          <span>{t("template.off")}</span>
        </div>
      )}
      <dl className="business-facts invoice-facts">
        <dt>{t("template.repeats")}</dt>
        <dd>{describeRepeat(t, schedule.repeat, locale)}</dd>
        <dt>{t("template.next")}</dt>
        <dd>{schedule.next ? formatDate(schedule.next, locale) : t("template.next.none")}</dd>
        <dt>{t("template.each")}</dt>
        <dd>{t(props.issues ? "repeatInvoice.issue.yes" : "repeatInvoice.issue.no")}</dd>
        <dt>{t("template.entry")}</dt>
        <dd>
          {t(schedule.entry === "automatic" ? "template.entry.automatic" : "template.entry.ask")}
        </dd>
        <dt>{t("template.made")}</dt>
        <dd>{schedule.done.toLocaleString(locale)}</dd>
      </dl>
      {/* One left as a draft says so when it is issued. */}
      {props.issues && props.makes && <NewAccountNote account={props.makes} byTheFirst />}
      <p className="field-hint">{t("template.hint")}</p>
    </>
  );
}

/**
 * The days a draft's line was for, in the row under its fields: a disclosure that says them as
 * they are typed, and opens a From and a To date to change them. It comes after the line's own
 * fields, so that Tab and Enter write a line as they always have: Tab passes it only on the way
 * to the next line, and Enter in either date saves the draft as it does in any field.
 */
function LineDays(props: {
  line: LineDraft;
  /** Its place among the draft's lines, from 1. */
  number: number;
  onChange: (patch: Partial<LineDraft>) => void;
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => void;
}) {
  const t = useT();
  const locale = readerLocale();
  const id = useId();
  const [open, setOpen] = useState(false);
  const fromField = useRef<HTMLInputElement>(null);
  const from = props.line.periodFrom ?? "";
  const to = props.line.periodTo ?? "";
  const said = t("invoice.line.days.said", {
    dates: daysOf(from, to),
    from: from && formatDate(from, locale),
    to: to && formatDate(to, locale),
  });
  return (
    <div className="line-days">
      <button
        type="button"
        className="line-days-toggle"
        aria-expanded={open}
        aria-controls={id}
        aria-label={t("invoice.line.cell", { line: props.number, field: said })}
        onClick={() => setOpen((showing) => !showing)}
      >
        <span className="line-days-mark">
          <Icon name="chevron" />
        </span>
        {said}
      </button>
      <fieldset id={id} className="line-days-fields" hidden={!open}>
        <legend className="sr-only">
          {t("invoice.line.cell", { line: props.number, field: t("invoice.line.days") })}
        </legend>
        <div className="field">
          <label htmlFor={`${id}-from`}>{t("invoice.line.days.from")}</label>
          <input
            ref={fromField}
            id={`${id}-from`}
            type="date"
            aria-describedby={`${id}-hint`}
            value={from}
            onChange={(event) => props.onChange({ periodFrom: event.target.value || undefined })}
            onKeyDown={props.onKeyDown}
          />
        </div>
        <div className="field">
          <label htmlFor={`${id}-to`}>{t("invoice.line.days.to")}</label>
          <input
            id={`${id}-to`}
            type="date"
            aria-describedby={`${id}-hint`}
            value={to}
            onChange={(event) => props.onChange({ periodTo: event.target.value || undefined })}
            onKeyDown={props.onKeyDown}
          />
        </div>
        {/* A date box is hard to empty from the keyboard, so both go at once. */}
        {(from !== "" || to !== "") && (
          <button
            type="button"
            className="btn"
            onClick={() => {
              props.onChange({ periodFrom: undefined, periodTo: undefined });
              fromField.current?.focus();
            }}
          >
            <Icon name="close" />
            {t("invoice.line.days.clear")}
          </button>
        )}
        <p id={`${id}-hint`} className="field-hint">
          {t("invoice.line.days.hint")}
        </p>
      </fieldset>
    </div>
  );
}

/**
 * What a line says beyond its figures: the days it was for, the cost it charges on, who a
 * bill's line is charged on to and by which invoice, and its own job where that is not the
 * document's. A draft's own fields already show the last two for a bill, and the days for
 * every line but a repeating invoice's.
 */
function LineNotes(props: {
  line: InvoicePageLine;
  documentJob: string;
  /** The line's own fields show who it is charged on to and its job. */
  inFields?: boolean;
  /** The row under the line's fields says the days it was for. */
  daysInFields?: boolean;
}) {
  const t = useT();
  const { line } = props;
  const notes: ReactNode[] = [];
  if ((line.periodFrom || line.periodTo) && !props.daysInFields) {
    const locale = readerLocale();
    const [from, to] = [line.periodFrom ?? "", line.periodTo ?? ""];
    notes.push(
      <span key="period" className="invoice-kind">
        {t("invoice.line.period", {
          dates: daysOf(from, to),
          from: from && formatDate(from, locale),
          to: to && formatDate(to, locale),
        })}
      </span>,
    );
  }
  if (line.charges) {
    notes.push(
      <span key="charges" className="invoice-kind">
        {t("invoice.line.chargesCost", { supplier: line.charges.supplierName })}{" "}
        <Link to="/business/invoice/$id" params={{ id: line.charges.bill.id }}>
          {line.charges.bill.number}
        </Link>
      </span>,
    );
  }
  if (line.chargeTo && !props.inFields) {
    notes.push(
      line.chargedBy ? (
        <span key="charged" className="invoice-kind">
          {t("invoice.line.chargedOnBy", { name: line.chargeTo.name })}{" "}
          <Link to="/business/invoice/$id" params={{ id: line.chargedBy.id }}>
            {line.chargedBy.number === ""
              ? t("invoice.line.chargedOnDraft")
              : line.chargedBy.number}
          </Link>
        </span>
      ) : (
        <span key="charged" className="invoice-kind">
          {t("invoice.line.chargedOn", { name: line.chargeTo.name })}
        </span>
      ),
    );
  }
  if (line.job && line.job.id !== props.documentJob && !props.inFields) {
    notes.push(
      <span key="job" className="invoice-kind">
        {t("invoice.line.ownJob")}{" "}
        <Link to="/business/job/$id" params={{ id: line.job.id }}>
          {jobLabel(line.job)}
        </Link>
      </span>,
    );
  }
  return notes.length === 0 ? null : notes;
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

/** The figures at a document's foot: net, tax by part, rounding, total and what is open; and
 * for one in another currency, its VAT in that of the country it is due in. */
function Totals(props: { view: InvoicePage; stale: boolean; scale: number }) {
  const t = useT();
  const locale = readerLocale();
  const { view } = props;
  const currency: CommodityView = view.currency;
  const vat = view.countryVat;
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
                {tax.rate === ""
                  ? t("invoice.taxFixed", {
                      rate: tax.rateCode,
                      draft: String(view.state === "draft"),
                    })
                  : t("invoice.taxPart", {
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
          {view.state !== "draft" && posts(view.kind) && (
            <tr>
              <th scope="row">{t("invoice.open")}</th>
              <td className="num">
                <Figure amount={view.open} commodity={currency} withSymbol />
              </td>
            </tr>
          )}
          {vat?.type === "stated" && (
            <tr>
              <th scope="row">{countryVatName(t, vat, locale)}</th>
              <td className="num">
                <Figure amount={vat.amount} commodity={vat.currency} withSymbol />
              </td>
            </tr>
          )}
        </tbody>
      </table>
      {vat?.type === "leftOut" && (
        <p className="field-hint invoice-totals-note">
          {vatLeftOutWords(
            t,
            vat,
            currency.code,
            view.state === "draft" && view.kind !== "template",
          )}
        </p>
      )}
    </section>
  );
}

function IssuedDocument(props: {
  view: InvoicePage;
  /** Says what was done, of this document unless it names the one it opens next. */
  onDone: (text: string, of?: string) => void;
}) {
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
  const [repeating, setRepeating] = useState(false);
  const quote = view.kind === "quote";
  // An accepted quote is made into one invoice at a time: another only once that one is gone.
  const invoiced = view.invoicedBy.some(
    (made) => made.state === "draft" || made.state === "issued",
  );
  const status = statusOf({
    kind: view.kind,
    state: view.state,
    overdue: quote
      ? view.expired
      : view.state === "issued" &&
        Number(view.open) > 0 &&
        view.dueDate !== null &&
        view.dueDate < today(),
    sent: view.sends.length > 0,
    open: view.open,
  });
  const untouched = view.open === view.total;
  // A bill whose costs an invoice charges on stays as it was entered.
  const charged = view.lines.some((line) => line.chargedBy !== null);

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
        job: "",
        lines: [],
        costs: [],
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      if (outcome.result.type === "invoiceSaved") {
        await navigate({ to: "/business/invoice/$id", params: { id: outcome.result.id } });
      }
    } catch (error) {
      setProblem(error);
    }
  }

  /** Makes a draft invoice from the accepted quote, and opens it. */
  async function makeInvoice() {
    setProblem(null);
    try {
      const outcome = await engine.dispatch({ type: "quoteToInvoice", id: view.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      if (outcome.result.type === "quoteConverted") {
        props.onDone(t("quote.invoice.done", { number: view.number }), outcome.result.id);
        await navigate({ to: "/business/invoice/$id", params: { id: outcome.result.id } });
      }
    } catch (error) {
      setProblem(error);
    }
  }

  const canCredit = (view.kind === "invoice" || view.kind === "bill") && view.state === "issued";
  // A document with something still open can be paid, or a credit refunded.
  const payable = view.state === "issued" && view.transaction !== null && Number(view.open) !== 0;
  const settling = payingKind(view);
  const refund = settling === "refund_to_them" || settling === "refund_from_them";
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
          {quote && view.state === "issued" && (
            <button
              type="button"
              className="btn btn-primary"
              onClick={() =>
                void act(
                  { type: "acceptQuote", id: view.id },
                  t("quote.accept.done", { number: view.number }),
                )
              }
            >
              <Icon name="checkCircle" />
              {t("quote.accept")}
            </button>
          )}
          {quote && view.state === "accepted" && !invoiced && (
            <button type="button" className="btn btn-primary" onClick={() => void makeInvoice()}>
              <Icon name="document" />
              {t("quote.invoice")}
            </button>
          )}
          {payable && view.transaction !== null && (
            <button
              type="button"
              className="btn btn-primary"
              onClick={() =>
                setPaying({
                  contact: view.contact.id,
                  kind: settling,
                  items: [view.transaction ?? ""],
                })
              }
            >
              <Icon name="payment" />
              {t(refund ? "invoice.recordRefund" : "invoice.recordPayment")}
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
          {quote && view.state === "issued" && (
            <button
              type="button"
              className="btn"
              onClick={() =>
                void act(
                  { type: "declineQuote", id: view.id },
                  t("quote.decline.done", { number: view.number }),
                )
              }
            >
              <Icon name="close" />
              {t("quote.decline")}
            </button>
          )}
          {view.kind === "invoice" && view.state === "issued" && (
            <button type="button" className="btn" onClick={() => setRepeating(true)}>
              <Icon name="repeat" />
              {t("invoice.repeat")}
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
          {!sales && view.state === "issued" && untouched && !charged && (
            <button type="button" className="btn" onClick={() => setAsking("reopen")}>
              <Icon name="edit" />
              {t("invoice.reopen")}
            </button>
          )}
        </div>
      </div>
      <ProblemShown problem={problem} />
      {quote && view.state === "issued" && view.expired && view.dueDate && (
        <div className="banner banner-warning" role="status">
          <Icon name="warning" />
          <span>{t("quote.expired", { date: formatDate(view.dueDate, locale) })}</span>
        </div>
      )}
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
            <dt>{t(quote ? "invoice.validUntil" : "invoice.dueDate")}</dt>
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
        {view.job && (
          <>
            <dt>{t("invoice.job")}</dt>
            <dd>
              <Link to="/business/job/$id" params={{ id: view.job.id }}>
                {jobLabel(view.job)}
              </Link>
            </dd>
          </>
        )}
        {view.quote && (
          <>
            <dt>{t("invoice.fromQuote")}</dt>
            <dd>
              <Link to="/business/invoice/$id" params={{ id: view.quote.id }}>
                {view.quote.number}
              </Link>
            </dd>
          </>
        )}
        {view.invoicedBy.length > 0 && (
          <>
            <dt>{t("invoice.invoicedBy")}</dt>
            <dd>
              {view.invoicedBy.map((made, index) => (
                <span key={made.id}>
                  {index > 0 && ", "}
                  <Link to="/business/invoice/$id" params={{ id: made.id }}>
                    {made.number === "" ? t("invoice.status.draft") : made.number}
                  </Link>
                </span>
              ))}
            </dd>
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
        {view.memo !== "" && (
          <>
            <dt>{t("invoice.memo")}</dt>
            <dd className="invoice-memo">{view.memo}</dd>
          </>
        )}
        {view.sends.map((sent) => (
          <SentFact key={sent.at} sent={sent} />
        ))}
      </dl>

      <TableScroll>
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
                  <LineNotes line={line} documentJob={view.job?.id ?? ""} />
                </td>
                <td className="num">{withUnit(shown(line.quantity, locale), line.unit)}</td>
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
      </TableScroll>
      <Totals view={view} stale={false} scale={view.currency.scale} />
      {view.notes !== "" && <p className="invoice-notes">{view.notes}</p>}

      {view.state !== "draft" && posts(view.kind) && (
        <section className="settled-by" aria-labelledby="invoice-settled-by">
          <h2 id="invoice-settled-by">{t("invoice.settledBy")}</h2>
          {view.settledBy.length === 0 ? (
            <p className="muted">{t("invoice.settledBy.none")}</p>
          ) : (
            <TableScroll>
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
            </TableScroll>
          )}
        </section>
      )}

      <PaymentDrawer start={paying} onClose={() => setPaying(null)} onDone={props.onDone} />
      <RepeatDrawer
        view={repeating ? view : null}
        onClose={() => setRepeating(false)}
        onDone={(text, template) => {
          props.onDone(text, template);
          void navigate({ to: "/business/invoice/$id", params: { id: template } });
        }}
      />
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
        // "Cancel" beside "Cancel the invoice" would not say which is the way out.
        cancelLabel={t("invoice.cancel.keep")}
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
  const date = formatDate(dayOf(sent.at), readerLocale());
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
