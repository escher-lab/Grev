// One document in full: the file it holds, what reading found in it, what it says as the
// person has typed or confirmed it, what it is linked to, and everything done to it. The
// original is never changed; only what the record says about it.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type FormEvent, useId, useRef, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine, useProblems } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import {
  type Command,
  type DocumentChange,
  type DocumentHistoryEntry,
  type DocumentKind,
  type DocumentLinkView,
  type DocumentSummary,
  type DocumentView,
  EngineError,
} from "../../engine";
import { formatDecimal, formatMoment, readerLocale, withUnit } from "../../format/amount";
import { evaluateFigure, formatDate, numberMarks } from "../../format/entry";
import { describeAction, describeError, type Translate, translateOr, useT } from "../../i18n";
import { toBase64 } from "../inbox/layout";
import { KINDS, LARGEST_FILE } from "./data";
import { DocumentReading } from "./Reading";
import { DocumentStatus, fileKind, fileSize, KIND_NAMES } from "./words";

export function DocumentDrawer(props: {
  id: string | null;
  onClose: () => void;
  /** Shows another document in the drawer: a newer or older version of this one. */
  onOpen: (id: string) => void;
  onAnnounce: (text: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.id !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide document-drawer">
          {props.id !== null && (
            <DocumentDetails
              id={props.id}
              onClose={props.onClose}
              onOpen={props.onOpen}
              onAnnounce={props.onAnnounce}
            />
          )}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function DocumentDetails(props: {
  id: string;
  onClose: () => void;
  onOpen: (id: string) => void;
  onAnnounce: (text: string) => void;
}) {
  const engine = useEngine();
  const t = useT();
  // It cannot be asked for once it is deleted, and it is here until the drawer has closed.
  const [going, setGoing] = useState(false);
  const document = useQuery({
    queryKey: keys.document(props.id),
    queryFn: () => engine.document(props.id),
    enabled: !going,
  });

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {document.data ? displayTitle(document.data) : t("document.title.loading")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("document.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      {document.isError ? (
        <div className="body">
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, document.error)}</span>
          </div>
        </div>
      ) : document.data ? (
        // Keyed by the record, so a change made elsewhere starts the form afresh. A document
        // being read changes only its reading, which must not undo what is being typed.
        <DocumentForm
          key={JSON.stringify({ ...document.data, reading: null })}
          view={document.data}
          onClose={props.onClose}
          onOpen={props.onOpen}
          onAnnounce={props.onAnnounce}
          onDeleting={setGoing}
        />
      ) : (
        <div className="body">
          <p role="status">{t("document.title.loading")}</p>
        </div>
      )}
    </>
  );
}

function displayTitle(view: DocumentView): string {
  return view.title.trim() === "" ? view.fileName : view.title;
}

/** Decimal text as a person edits it: their own decimal mark, no grouping, a plain minus. */
function editable(amount: string | null, locale: string): string {
  return amount === null ? "" : amount.replace(".", numberMarks(locale).decimal);
}

function DocumentForm(props: {
  view: DocumentView;
  onClose: () => void;
  onOpen: (id: string) => void;
  onAnnounce: (text: string) => void;
  /** Hears whether the document is being deleted. */
  onDeleting: (deleting: boolean) => void;
}) {
  const { view } = props;
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  const ids = useId();
  const book = useQuery({ queryKey: keys.bookInfo, queryFn: () => engine.book() });
  const currency = view.currency ?? book.data?.baseCurrency ?? null;
  const scale = currency?.scale ?? 2;

  const [kind, setKind] = useState<DocumentKind>(view.kind);
  const [title, setTitle] = useState(view.title);
  const [issuedOn, setIssuedOn] = useState(view.issuedOn ?? "");
  const [dueOn, setDueOn] = useState(view.dueOn ?? "");
  const [supplier, setSupplier] = useState(view.supplier);
  const [number, setNumber] = useState(view.number ?? "");
  const [totalText, setTotalText] = useState(() => editable(view.total, locale));
  const [taxText, setTaxText] = useState(() => editable(view.tax, locale));
  const [notes, setNotes] = useState(view.notes);
  const [busy, setBusy] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const replaceRef = useRef<HTMLInputElement>(null);

  const figure = (text: string) =>
    text.trim() === "" ? null : evaluateFigure(text, scale, locale);
  const total = figure(totalText);
  const tax = figure(taxText);
  const totalInvalid = totalText.trim() !== "" && total === null;
  const taxInvalid = taxText.trim() !== "" && tax === null;
  const changed =
    kind !== view.kind ||
    title !== view.title ||
    issuedOn !== (view.issuedOn ?? "") ||
    dueOn !== (view.dueOn ?? "") ||
    supplier !== view.supplier ||
    number !== (view.number ?? "") ||
    total !== view.total ||
    tax !== view.tax ||
    notes !== view.notes;

  /** Does something to the document, and says so. Its drawer goes with one that is deleted. */
  async function run(command: Command, done: string, deletes = false) {
    setBusy(true);
    props.onDeleting(deletes);
    try {
      await engine.dispatch(command);
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onAnnounce(done);
      if (deletes) {
        props.onClose();
      }
    } catch (error) {
      props.onDeleting(false);
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  /** Keeps a newer version of this document in its place, and shows it. */
  async function replace(file: File) {
    if (file.size > LARGEST_FILE) {
      problems.report(
        new EngineError({
          code: "document.too_large",
          message: `${file.name} is larger than the book keeps.`,
          details: { file: file.name },
        }),
      );
      return;
    }
    setBusy(true);
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const outcome = await engine.dispatch({
        type: "supersedeDocument",
        id: view.id,
        file: { fileName: file.name, content: toBase64(bytes) },
        origin: "added",
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onAnnounce(t("document.replaced", { title: displayTitle(view) }));
      if (outcome.result.type === "documentSuperseded") {
        props.onOpen(outcome.result.id);
      }
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  function save(event: FormEvent) {
    event.preventDefault();
    if (totalInvalid || taxInvalid || !changed) {
      return;
    }
    void run(
      {
        type: "editDocument",
        id: view.id,
        kind,
        title,
        issuedOn: issuedOn || null,
        dueOn: dueOn || null,
        supplier,
        number: number.trim() || null,
        currency: view.currency?.code ?? null,
        total,
        tax,
        notes,
      },
      t("document.saved", { title: title.trim() || view.fileName }),
    );
  }

  const id = (name: string) => `${ids}-${name}`;
  // A keeping period, or a bill entered from it, holds the document where it is.
  const held = view.keptUntil !== null || view.bill !== null;
  const heldBy = view.bill !== null ? id("bill") : view.keptUntil !== null ? id("kept") : undefined;
  return (
    <>
      <form className="body" id={id("form")} onSubmit={save}>
        {!view.originalPresent && (
          <div className="banner banner-warning" role="alert">
            <Icon name="warning" />
            <span>{t("document.originalMissing")}</span>
          </div>
        )}
        <div className="document-file">
          <Icon name="document" size={28} />
          <div>
            <p className="document-file-name">{view.fileName}</p>
            <p className="muted">
              {t("document.fileLine", {
                type: fileKind(t, view.mediaType),
                size: fileSize(t, view.size, locale),
                added: formatMoment(view.addedAt, locale),
                origin: t(`document.origin.${view.origin}` as const),
              })}
            </p>
          </div>
          <DocumentStatus state={view.state} t={t} />
          <div className="document-file-actions">
            <button
              type="button"
              className="btn"
              disabled={!view.originalPresent}
              onClick={() => void engine.openOriginal(view.id).catch(problems.report)}
            >
              <Icon name="openOutside" />
              {t("document.openOriginal")}
            </button>
            {view.state !== "superseded" && (
              <>
                <button
                  type="button"
                  className="btn"
                  disabled={busy || view.bill !== null}
                  aria-describedby={view.bill !== null ? id("bill") : undefined}
                  onClick={() => replaceRef.current?.click()}
                >
                  <Icon name="upload" />
                  {t("document.replace")}
                </button>
                <input
                  ref={replaceRef}
                  type="file"
                  className="sr-only"
                  tabIndex={-1}
                  aria-hidden="true"
                  onChange={(event) => {
                    const chosen = event.target.files?.[0];
                    event.target.value = "";
                    if (chosen) {
                      void replace(chosen);
                    }
                  }}
                />
              </>
            )}
          </div>
        </div>

        {view.keptUntil !== null && (
          <p className="status document-kept" id={id("kept")}>
            <Icon name="history" size={18} />
            {t("document.keptUntil", { date: formatDate(view.keptUntil, locale) })}
          </p>
        )}
        {view.bill !== null && (
          <p className="status document-kept" id={id("bill")}>
            <Icon name="document" size={18} />
            <span>
              {t("document.bill", { number: view.bill.number })}{" "}
              <Link
                to="/business/invoice/$id"
                params={{ id: view.bill.id }}
                onClick={props.onClose}
              >
                {t("document.bill.open", { number: view.bill.number })}
              </Link>
            </span>
          </p>
        )}

        <DocumentReading view={view} title={displayTitle(view)} onAnnounce={props.onAnnounce} />

        <div className="document-fields">
          <div className="field">
            <label htmlFor={id("kind")}>{t("document.field.kind")}</label>
            <select
              id={id("kind")}
              value={kind}
              onChange={(event) => setKind(event.target.value as DocumentKind)}
            >
              {KINDS.map((choice) => (
                <option key={choice} value={choice}>
                  {t(KIND_NAMES[choice])}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label htmlFor={id("title")}>{t("document.field.title")}</label>
            <input
              id={id("title")}
              type="text"
              value={title}
              placeholder={view.fileName}
              onChange={(event) => setTitle(event.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor={id("issued")}>{t("document.field.issuedOn")}</label>
            <input
              id={id("issued")}
              type="date"
              value={issuedOn}
              onChange={(event) => setIssuedOn(event.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor={id("supplier")}>{t("document.field.supplier")}</label>
            <input
              id={id("supplier")}
              type="text"
              value={supplier}
              onChange={(event) => setSupplier(event.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor={id("total")}>
              {t("document.field.total", { currency: currency?.code ?? "" })}
            </label>
            <input
              id={id("total")}
              type="text"
              inputMode="decimal"
              value={totalText}
              aria-invalid={totalInvalid || undefined}
              aria-describedby={totalInvalid ? id("total-error") : undefined}
              onChange={(event) => setTotalText(event.target.value)}
            />
            {totalInvalid && (
              <span id={id("total-error")} className="field-error">
                {t("document.field.figureInvalid")}
              </span>
            )}
          </div>
          <div className="field">
            <label htmlFor={id("tax")}>
              {t("document.field.tax", { currency: currency?.code ?? "" })}
            </label>
            <input
              id={id("tax")}
              type="text"
              inputMode="decimal"
              value={taxText}
              aria-invalid={taxInvalid || undefined}
              aria-describedby={taxInvalid ? id("tax-error") : undefined}
              onChange={(event) => setTaxText(event.target.value)}
            />
            {taxInvalid && (
              <span id={id("tax-error")} className="field-error">
                {t("document.field.figureInvalid")}
              </span>
            )}
          </div>
          <div className="field">
            <label htmlFor={id("number")}>{t("document.field.number")}</label>
            <input
              id={id("number")}
              type="text"
              value={number}
              onChange={(event) => setNumber(event.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor={id("due")}>{t("document.field.dueOn")}</label>
            <input
              id={id("due")}
              type="date"
              value={dueOn}
              onChange={(event) => setDueOn(event.target.value)}
            />
          </div>
          <div className="field document-notes">
            <label htmlFor={id("notes")}>{t("document.field.notes")}</label>
            <textarea
              id={id("notes")}
              rows={3}
              value={notes}
              onChange={(event) => setNotes(event.target.value)}
            />
          </div>
        </div>

        <Links view={view} onAnnounce={props.onAnnounce} />
        <Versions view={view} onOpen={props.onOpen} />
        <History id={view.id} />
      </form>
      <footer>
        <button
          type="submit"
          form={id("form")}
          className="btn btn-primary"
          disabled={busy || !changed || totalInvalid || taxInvalid}
        >
          {t("document.save")}
        </button>
        {view.state === "waiting" && (
          <button
            type="button"
            className="btn"
            disabled={busy}
            onClick={() =>
              void run(
                { type: "fileDocuments", ids: [view.id] },
                t("documents.filed", { count: 1 }),
              )
            }
          >
            <Icon name="check" />
            {t("document.file")}
          </button>
        )}
        {view.state === "filed" && (
          <button
            type="button"
            className="btn"
            disabled={busy || held}
            aria-describedby={heldBy}
            onClick={() =>
              void run(
                { type: "returnDocuments", ids: [view.id] },
                t("documents.returned", { count: 1 }),
              )
            }
          >
            <Icon name="restore" />
            {t("document.return")}
          </button>
        )}
        <span className="grow" />
        <button
          type="button"
          className="btn"
          disabled={busy || held}
          aria-describedby={heldBy}
          onClick={() => setDeleting(true)}
        >
          <Icon name="trash" />
          {t("document.delete")}
        </button>
      </footer>
      <ConfirmDialog
        isOpen={deleting}
        title={t("document.confirmDelete.title", { title: displayTitle(view) })}
        body={t("document.confirmDelete.body")}
        confirmLabel={t("document.confirmDelete.delete")}
        cancelLabel={t("document.confirmDelete.keep")}
        onConfirm={() => {
          setDeleting(false);
          void run(
            { type: "deleteDocuments", ids: [view.id] },
            t("documents.deleted", { count: 1 }),
            true,
          );
        }}
        onCancel={() => setDeleting(false)}
      />
    </>
  );
}

/** The newer version that replaced this document, and the older ones it replaced. */
function Versions(props: { view: DocumentView; onOpen: (id: string) => void }) {
  const t = useT();
  const headingId = useId();
  const { supersededBy, supersedes } = props.view;
  if (supersededBy === null && supersedes.length === 0) {
    return null;
  }
  const line = (version: DocumentSummary, words: string) => (
    <li key={version.id}>
      <span className="document-link">
        <span className="document-mark">
          <Icon name="history" size={18} />
        </span>
        <span>{words}</span>
      </span>
      <button type="button" className="btn btn-sm" onClick={() => props.onOpen(version.id)}>
        {t("document.openVersion")}
      </button>
    </li>
  );
  return (
    <section className="document-links" aria-labelledby={headingId}>
      <h3 id={headingId}>{t("document.versions")}</h3>
      <ul className="document-link-list">
        {supersededBy !== null &&
          line(supersededBy, t("document.supersededBy", { title: supersededBy.title }))}
        {supersedes.map((older) => line(older, t("document.supersedes", { title: older.title })))}
      </ul>
    </section>
  );
}

/** What the document is linked to, each with a way to take it off. */
function Links(props: { view: DocumentView; onAnnounce: (text: string) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  const headingId = useId();

  async function unlink(link: DocumentLinkView) {
    if (link.type === "statement") {
      return;
    }
    try {
      await engine.dispatch({
        type: "unlinkDocument",
        document: props.view.id,
        target:
          link.type === "transaction"
            ? { type: "transaction", id: link.id }
            : { type: "reconciliation", id: link.id },
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onAnnounce(t("document.unlinked"));
    } catch (error) {
      problems.report(error);
    }
  }

  return (
    <section className="document-links" aria-labelledby={headingId}>
      <h3 id={headingId}>{t("document.links")}</h3>
      {props.view.links.length === 0 ? (
        <p className="muted">{t("document.links.none")}</p>
      ) : (
        <ul className="document-link-list">
          {props.view.links.map((link) => (
            <li key={`${link.type}-${link.id}`}>
              <LinkLine link={link} t={t} locale={locale} />
              {link.type !== "statement" && (
                <button type="button" className="btn btn-sm" onClick={() => void unlink(link)}>
                  {t("document.unlink")}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function LinkLine(props: { link: DocumentLinkView; t: Translate; locale: string }) {
  const { link, t, locale } = props;
  switch (link.type) {
    case "transaction": {
      const account = link.accounts[0];
      return (
        <span className="document-link">
          <span className="document-mark">
            <Icon name="link" size={18} />
          </span>
          <span>
            {t("document.link.transaction", {
              date: formatDate(link.date, locale),
              description: link.description,
              amount: withUnit(formatDecimal(link.amount, locale).text, link.currency.code),
            })}
          </span>
          {account && <span className="muted">{link.accounts.join(", ")}</span>}
        </span>
      );
    }
    case "statement":
      return (
        <span className="document-link">
          <span className="document-mark">
            <Icon name="file" size={18} />
          </span>
          <Link to="/inbox/statements">
            {t("document.link.statement", {
              file: link.fileName,
              account: link.account.path,
            })}
          </Link>
        </span>
      );
    case "reconciliation":
      return (
        <span className="document-link">
          <span className="document-mark">
            <Icon name="checkCircle" size={18} />
          </span>
          <Link to="/account/$accountId/reconcile" params={{ accountId: link.account.id }}>
            {t("document.link.reconciliation", {
              account: link.account.path,
              date: formatDate(link.statementDate, locale),
            })}
          </Link>
        </span>
      );
  }
}

/** Everything done to the document's record, newest last, as a transaction's history is. */
function History({ id }: { id: string }) {
  const engine = useEngine();
  const t = useT();
  const headingId = useId();
  const history = useQuery({
    queryKey: keys.documentHistory(id),
    queryFn: () => engine.documentHistory(id),
  });
  return (
    <section className="history-section" aria-labelledby={headingId}>
      <h3 id={headingId}>{t("history.heading")}</h3>
      {history.isError ? (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, history.error)}</span>
        </div>
      ) : (
        <ol className="history-list">
          {(history.data?.entries ?? []).map((entry) => (
            <HistoryEntry key={entry.changeSet.id} entry={entry} />
          ))}
        </ol>
      )}
    </section>
  );
}

function HistoryEntry({ entry }: { entry: DocumentHistoryEntry }) {
  const t = useT();
  const locale = readerLocale();
  const { changeSet } = entry;
  return (
    <li className="history-entry">
      <strong className="history-action">
        {changeSet.kind !== "do" && (
          <span className="pill">
            {t(changeSet.kind === "undo" ? "history.undo" : "history.redo")}
          </span>
        )}
        {describeAction(t, changeSet)}
      </strong>
      <div className="history-meta">
        <time dateTime={changeSet.at}>{formatMoment(changeSet.at, locale)}</time>
        <span className="muted">{t("history.by", { actor: entry.actor })}</span>
      </div>
      <ul className="history-changes">
        {entry.changes.map((change, index) => (
          // A recorded change set never changes order, so its position is its identity.
          // biome-ignore lint/suspicious/noArrayIndexKey: the list is fixed once recorded.
          <li key={index}>{describeDocumentChange(t, change, locale)}</li>
        ))}
      </ul>
    </li>
  );
}

function describeDocumentChange(t: Translate, change: DocumentChange, locale: string): string {
  switch (change.type) {
    case "added":
      return t("document.history.added");
    case "deleted":
      return t("document.history.deleted");
    case "field":
      return t("history.field", {
        field: translateOr(t, `document.field.name.${change.field}`, change.field),
        before: documentValue(t, change.field, change.before, locale),
        after: documentValue(t, change.field, change.after, locale),
      });
  }
}

function documentValue(t: Translate, field: string, value: string, locale: string): string {
  if (value === "") {
    return t("history.blank");
  }
  switch (field) {
    case "issuedOn":
    case "dueOn":
      return formatDate(value, locale);
    case "total":
    case "tax":
      return formatDecimal(value, locale).text;
    case "kind":
      return translateOr(t, `document.kind.${value}`, value);
    case "state":
      return translateOr(t, `document.state.${value}`, value);
    default:
      return value;
  }
}
