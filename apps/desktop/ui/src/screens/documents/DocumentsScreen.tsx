// The book's documents: receipts, invoices, statements and other papers kept with it. Files
// come in by dropping them anywhere on the screen, pasting them, or choosing them. "To
// review" holds those not yet dealt with; "All documents" holds every one.
//
// The filter, the kind and the document open in the drawer live in the address, so a view
// survives a reload and can be returned to.

import { useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link, useRouterState } from "@tanstack/react-router";
import { type DragEvent, useEffect, useRef, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import type {
  Command,
  DocumentKind,
  DocumentOrigin,
  DocumentRowView,
  DocumentState,
  Outcome,
  ReadingProgress,
} from "../../engine";
import { describeError, useT } from "../../i18n";
import { CountTile, useAnnouncement } from "../inbox/InboxFrame";
import { useDebounced } from "../register/data";
import { DocumentDrawer } from "./DocumentDrawer";
import { DocumentsTable } from "./DocumentsTable";
import { addFiles, filesOf, KINDS, useDocumentsSummary } from "./data";
import { addedSentence, KIND_NAMES } from "./words";

type Tab = "review" | "all";

const reviewRoute = getRouteApi("/documents");
const allRoute = getRouteApi("/documents/all");

export function DocumentsToReview() {
  return <DocumentsScreen tab="review" />;
}

export function AllDocuments() {
  return <DocumentsScreen tab="all" />;
}

function DocumentsScreen({ tab }: { tab: Tab }) {
  const route = tab === "review" ? reviewRoute : allRoute;
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const typed = search.q ?? "";
  const filter = useDebounced(typed.trim(), 250);
  const kind = search.kind;
  const state: DocumentState | undefined = tab === "review" ? "waiting" : undefined;

  const summary = useDocumentsSummary(state, kind, filter);
  const [selected, setSelected] = useState<ReadonlySet<string>>(() => new Set());
  const [announcement, announce] = useAnnouncement();
  // The documents a person has asked to delete, until they confirm.
  const [deleting, setDeleting] = useState<string[] | null>(null);
  const [dragging, setDragging] = useState(false);
  const [adding, setAdding] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  // A new choice of documents starts with nothing selected.
  // biome-ignore lint/correctness/useExhaustiveDependencies: again when the view changes.
  useEffect(() => setSelected(new Set()), [tab, kind, filter]);

  function setSearch(
    change: Partial<{ q: string; kind: DocumentKind | ""; doc: string }>,
    replace = false,
  ) {
    void navigate({
      replace,
      search: (previous) => {
        const next: Record<string, unknown> = { ...previous, ...change };
        for (const key of ["q", "kind", "doc"] as const) {
          if (next[key] === "") {
            delete next[key];
          }
        }
        return next;
      },
    });
  }

  async function take(files: File[], origin: DocumentOrigin) {
    if (files.length === 0) {
      return;
    }
    setAdding(true);
    try {
      const added = await addFiles(engine, files, origin);
      await queryClient.invalidateQueries({ queryKey: keys.book });
      announce(addedSentence(t, added));
    } catch (error) {
      problems.report(error);
    } finally {
      setAdding(false);
    }
  }

  // Pasting a file, or a picture such as a screenshot, anywhere on the screen keeps it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: take reads the latest engine.
  useEffect(() => {
    function onPaste(event: ClipboardEvent) {
      const files = filesOf(event.clipboardData);
      if (files.length > 0) {
        event.preventDefault();
        void take(files, "pasted");
      }
    }
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, []);

  function onDragOver(event: DragEvent<HTMLElement>) {
    if ([...event.dataTransfer.types].includes("Files")) {
      event.preventDefault();
      setDragging(true);
    }
  }

  function onDrop(event: DragEvent<HTMLElement>) {
    event.preventDefault();
    setDragging(false);
    void take(filesOf(event.dataTransfer), "dropped");
  }

  async function run(command: Command, words: (outcome: Outcome) => string) {
    try {
      const outcome = await engine.dispatch(command);
      await queryClient.invalidateQueries({ queryKey: keys.book });
      announce(words(outcome));
      return true;
    } catch (error) {
      problems.report(error);
      return false;
    }
  }

  const counted = (outcome: Outcome) => ("count" in outcome.result ? outcome.result.count : 0);
  const actions = {
    onOpen: (row: DocumentRowView) => setSearch({ doc: row.id }),
    onFile: (ids: string[]) =>
      void run({ type: "fileDocuments", ids }, (outcome) =>
        t("documents.filed", { count: counted(outcome) }),
      ).then((done) => done && clearSelection(ids)),
    onReturn: (ids: string[]) =>
      void run({ type: "returnDocuments", ids }, (outcome) =>
        t("documents.returned", { count: counted(outcome) }),
      ).then((done) => done && clearSelection(ids)),
    onDelete: (rows: DocumentRowView[]) => setDeleting(rows.map((row) => row.id)),
    onToggleSelect: (row: DocumentRowView) =>
      setSelected((current) => {
        const next = new Set(current);
        if (!next.delete(row.id)) {
          next.add(row.id);
        }
        return next;
      }),
  };

  function clearSelection(ids: string[]) {
    setSelected((current) => {
      const next = new Set(current);
      for (const id of ids) {
        next.delete(id);
      }
      return next;
    });
  }

  const data = summary.data;
  const view = data?.view;
  const selectedIds = [...selected];

  return (
    <main
      className="main"
      onDragOver={onDragOver}
      onDragLeave={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
          setDragging(false);
        }
      }}
      onDrop={onDrop}
    >
      <div className="page register-page documents-page">
        <ProblemBanner />
        <DocumentsHead
          tab={tab}
          adding={adding}
          reading={data?.view.reading}
          onAdd={() => inputRef.current?.click()}
        />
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
            void take(files, "added");
          }}
        />

        {summary.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, summary.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <div className="tiles tiles-fit">
              <CountTile
                label={t("documents.tile.waiting")}
                count={view.waiting}
                note={t("documents.tile.waiting.sub")}
              />
              <CountTile
                label={t("documents.tile.filed")}
                count={view.filed}
                note={t("documents.tile.filed.sub")}
              />
              <CountTile
                label={t("documents.tile.all")}
                count={view.totalCount}
                note={t("documents.tile.all.sub")}
              />
            </div>

            <div className="control-strip">
              <input
                type="search"
                className="register-search"
                aria-label={t("documents.search.label")}
                placeholder={t("documents.search.placeholder")}
                value={typed}
                onChange={(event) => setSearch({ q: event.target.value }, true)}
              />
              <select
                aria-label={t("documents.kind.label")}
                value={kind ?? ""}
                onChange={(event) => setSearch({ kind: event.target.value as DocumentKind | "" })}
              >
                <option value="">{t("documents.kind.all")}</option>
                {KINDS.map((choice) => (
                  <option key={choice} value={choice}>
                    {t(KIND_NAMES[choice])}
                  </option>
                ))}
              </select>
              {(data.filter || kind) && (
                <span className="label">
                  {t("documents.showing", { shown: view.matchCount, total: view.totalCount })}
                </span>
              )}
              {view.ignored.length > 0 && (
                <span className="status status-warning">
                  <Icon name="warning" size={18} />
                  {t("documents.ignored", { terms: view.ignored.join(", ") })}
                </span>
              )}
              <span className="grow" />
              <span className="register-note" role="status">
                {adding ? t("documents.adding") : announcement}
              </span>
              {selected.size > 0 && (
                <>
                  <button type="button" className="btn" onClick={() => setDeleting(selectedIds)}>
                    <Icon name="trash" />
                    {t("documents.deleteSelected", { count: selected.size })}
                  </button>
                  {tab === "review" && (
                    <button
                      type="button"
                      className="btn"
                      onClick={() => actions.onFile(selectedIds)}
                    >
                      <Icon name="check" />
                      {t("documents.fileSelected", { count: selected.size })}
                    </button>
                  )}
                </>
              )}
            </div>

            {view.matchCount === 0 ? (
              <Empty
                tab={tab}
                total={view.totalCount}
                filtered={Boolean(data.filter || kind)}
                onAdd={() => inputRef.current?.click()}
                onShowAll={() => setSearch({ q: "", kind: "" })}
              />
            ) : (
              <DocumentsTable
                state={state}
                kind={kind}
                filter={data.filter}
                count={view.matchCount}
                selected={selected}
                {...actions}
              />
            )}
          </>
        )}
      </div>

      {dragging && (
        <div className="documents-drop" aria-hidden="true">
          <div className="dropzone dropzone-over">
            <Icon name="upload" size={28} />
            <p>{t("documents.drop")}</p>
          </div>
        </div>
      )}

      <DocumentDrawer
        id={search.doc ?? null}
        onClose={() => setSearch({ doc: "" })}
        onAnnounce={announce}
      />
      <ConfirmDialog
        isOpen={deleting !== null}
        title={t("documents.confirmDelete.title", { count: deleting?.length ?? 0 })}
        body={t("document.confirmDelete.body")}
        confirmLabel={t("document.confirmDelete.delete")}
        cancelLabel={t("document.confirmDelete.keep")}
        onConfirm={() => {
          const ids = deleting ?? [];
          setDeleting(null);
          void run({ type: "deleteDocuments", ids }, (outcome) =>
            t("documents.deleted", { count: counted(outcome) }),
          ).then((done) => done && clearSelection(ids));
        }}
        onCancel={() => setDeleting(null)}
      />
    </main>
  );
}

function DocumentsHead(props: {
  tab: Tab;
  adding: boolean;
  reading: ReadingProgress | undefined;
  onAdd: () => void;
}) {
  const t = useT();
  const path = useRouterState({ select: (state) => state.location.pathname });
  const waiting = props.reading?.on ? props.reading.waiting : 0;
  return (
    <>
      <div className="page-head">
        <div>
          <h1>{t("documents.title")}</h1>
          <p>{t("documents.subtitle")}</p>
          <p className="status reading-progress" role="status">
            {waiting > 0 && (
              <>
                <Icon name="eye" size={18} />
                {t("documents.reading", { count: waiting })}
              </>
            )}
          </p>
        </div>
        <div className="page-actions">
          <button type="button" className="btn" disabled={props.adding} onClick={props.onAdd}>
            <Icon name="upload" />
            {t("documents.add")}
          </button>
        </div>
      </div>
      <nav className="tabs-line inbox-tabs" aria-label={t("documents.tabs")}>
        <Link
          to="/documents"
          activeOptions={{ exact: true, includeSearch: false }}
          aria-current={path === "/documents" ? "page" : undefined}
        >
          {t("documents.tab.review")}
        </Link>
        <Link to="/documents/all" aria-current={path === "/documents/all" ? "page" : undefined}>
          {t("documents.tab.all")}
        </Link>
      </nav>
    </>
  );
}

function Empty(props: {
  tab: Tab;
  total: number;
  filtered: boolean;
  onAdd: () => void;
  onShowAll: () => void;
}) {
  const t = useT();
  if (props.filtered) {
    return (
      <div className="card">
        <div className="empty">
          <h3>{t("documents.noMatch.title")}</h3>
          <p>{t("documents.noMatch.body")}</p>
          <button type="button" className="btn" onClick={props.onShowAll}>
            {t("documents.noMatch.showAll")}
          </button>
        </div>
      </div>
    );
  }
  if (props.tab === "review" && props.total > 0) {
    return (
      <div className="card">
        <div className="empty">
          <h3>{t("documents.reviewed.title")}</h3>
          <p>{t("documents.reviewed.body")}</p>
        </div>
      </div>
    );
  }
  return (
    <div className="card pattern-blocks">
      <div className="empty">
        <h3>{t("documents.empty.title")}</h3>
        <p>{t("documents.empty.body")}</p>
        <button type="button" className="btn btn-primary" onClick={props.onAdd}>
          <Icon name="upload" />
          {t("documents.add")}
        </button>
      </div>
    </div>
  );
}
