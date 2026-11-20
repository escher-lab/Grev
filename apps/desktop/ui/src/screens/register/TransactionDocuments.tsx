// The documents a transaction keeps: its receipt, its invoice. A file dropped here, or chosen,
// is kept with the book and linked to the transaction in one step; a document already waiting
// for review can be linked too.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type DragEvent, useId, useRef, useState } from "react";
import { keys, useEngine, useProblems } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { DocumentOrigin, TransactionView } from "../../engine";
import { useT } from "../../i18n";
import { addFiles, filesOf } from "../documents/data";
import { addedSentence, DocumentStatus, KIND_NAMES } from "../documents/words";

export function TransactionDocuments({ view }: { view: TransactionView }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const headingId = useId();
  const chooseId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [dragging, setDragging] = useState(false);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState("");
  const [chosen, setChosen] = useState("");
  const target = { type: "transaction" as const, id: view.id };

  // The documents waiting for review, any of which may be this transaction's.
  const waiting = useQuery({
    queryKey: [...keys.documentRows("waiting", "", ""), "attachable"],
    queryFn: () => engine.documents({ filter: "", state: "waiting", offset: 0, limit: 100 }),
  });

  async function act(work: () => Promise<string>) {
    setBusy(true);
    try {
      const sentence = await work();
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setSaid(sentence);
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  function attach(files: File[], origin: DocumentOrigin) {
    if (files.length > 0) {
      void act(async () =>
        addedSentence(t, await addFiles(engine, files, origin, { link: target })),
      );
    }
  }

  function onDrop(event: DragEvent<HTMLDivElement>) {
    event.preventDefault();
    // The register behind the drawer must not take the file too.
    event.stopPropagation();
    setDragging(false);
    attach(filesOf(event.dataTransfer), "dropped");
  }

  return (
    <section className="transaction-documents" aria-labelledby={headingId}>
      <h3 id={headingId}>{t("transactionDocuments.heading")}</h3>
      {view.documents.length === 0 ? (
        <p className="muted">{t("transactionDocuments.none")}</p>
      ) : (
        <ul className="document-link-list">
          {view.documents.map((document) => (
            <li key={document.id}>
              <span className="document-link">
                <span className="document-mark">
                  <Icon name="paperclip" size={18} />
                </span>
                <Link to="/documents/all" search={{ doc: document.id }}>
                  {document.title}
                </Link>
                <span className="muted">{t(KIND_NAMES[document.kind])}</span>
                <DocumentStatus state={document.state} t={t} />
              </span>
              <span className="row-actions">
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => void engine.openOriginal(document.id).catch(problems.report)}
                >
                  {t("document.openOriginal")}
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={busy}
                  onClick={() =>
                    void act(async () => {
                      await engine.dispatch({
                        type: "unlinkDocument",
                        document: document.id,
                        target,
                      });
                      return t("transactionDocuments.unlinked", { title: document.title });
                    })
                  }
                >
                  {t("document.unlink")}
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}

      <input
        ref={inputRef}
        type="file"
        multiple
        className="sr-only"
        tabIndex={-1}
        aria-hidden="true"
        onChange={(event) => {
          const files = [...(event.target.files ?? [])];
          event.target.value = "";
          attach(files, "added");
        }}
      />
      {/* biome-ignore lint/a11y/noStaticElementInteractions: a drop target; the button inside it is the way in by keyboard. */}
      <div
        className={dragging ? "dropzone dropzone-over" : "dropzone"}
        onDragOver={(event) => {
          event.preventDefault();
          event.stopPropagation();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={onDrop}
      >
        <p>{t("transactionDocuments.drop")}</p>
        <button
          type="button"
          className="btn"
          disabled={busy}
          onClick={() => inputRef.current?.click()}
        >
          <Icon name="upload" />
          {t("transactionDocuments.choose")}
        </button>
      </div>

      {(waiting.data?.rows.length ?? 0) > 0 && (
        <div className="transaction-documents-waiting">
          <div className="field">
            <label htmlFor={chooseId}>{t("transactionDocuments.waiting.label")}</label>
            <select
              id={chooseId}
              value={chosen}
              onChange={(event) => setChosen(event.target.value)}
            >
              <option value="">{t("transactionDocuments.waiting.choose")}</option>
              {waiting.data?.rows.map((row) => (
                <option key={row.id} value={row.id}>
                  {row.title}
                </option>
              ))}
            </select>
          </div>
          <button
            type="button"
            className="btn"
            disabled={busy || chosen === ""}
            onClick={() =>
              void act(async () => {
                await engine.dispatch({ type: "linkDocument", document: chosen, target });
                const title = waiting.data?.rows.find((row) => row.id === chosen)?.title ?? "";
                setChosen("");
                return t("transactionDocuments.linked", { title });
              })
            }
          >
            <Icon name="link" />
            {t("transactionDocuments.waiting.link")}
          </button>
        </div>
      )}
      <p className="register-note" role="status">
        {said}
      </p>
    </section>
  );
}
