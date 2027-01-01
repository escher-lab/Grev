// Reviewing documents: the queue of those waiting, the page of the one under review with where
// each field was found, and what it says with what to do with it, side by side. In a window
// narrower than 90rem the queue folds into a stepper in the control strip.
//
// The keyboard does everything: up and down move through the queue, Enter confirms what the
// proposal says, F files without linking, Delete deletes, plus and minus zoom the page, and
// Page Up and Page Down turn it.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type KeyboardEvent, type ReactNode, useEffect, useId, useRef, useState } from "react";
import { keys, useEngine, useProblems } from "../../app/context";
import { takeFocus } from "../../components/focus";
import { Icon } from "../../components/Icon";
import { untilTheEnd } from "../../components/untilTheEnd";
import { useNewListFromTop } from "../../components/useNewListFromTop";
import { useNextPlace } from "../../components/useNextPlace";
import type {
  CommodityView,
  ConfirmAction,
  ConfirmedFields,
  DocumentKind,
  FieldName,
  FieldPlace,
  ReviewStatus,
} from "../../engine";
import { readerLocale } from "../../format/amount";
import { describeError, useT } from "../../i18n";
import { CountTile } from "../inbox/InboxFrame";
import {
  KINDS,
  REVIEW_STATUSES,
  useDocumentReview,
  useDocumentRows,
  useDocumentsSummary,
} from "./data";
import { DocumentsEmpty } from "./Empty";
import { ReviewPage, ZOOMS } from "./ReviewPage";
import { type Choice, type ProposalHandle, ReviewProposal } from "./ReviewProposal";
import { ReviewQueue } from "./ReviewQueue";
import { KIND_NAMES, REVIEW_NAMES } from "./words";

/** What the review can change in the address. */
export interface ReviewSearchChange {
  q?: string;
  kind?: DocumentKind | "";
  status?: ReviewStatus | "";
  doc?: string;
}

/** The zoom a step away from `zoom`, within those the page offers. */
function zoomStep(zoom: number, by: number): number {
  const at = ZOOMS.findIndex((each) => each >= zoom);
  return ZOOMS[Math.min(Math.max((at < 0 ? 2 : at) + by, 0), ZOOMS.length - 1)] ?? 1;
}

export function ReviewWorkspace(props: {
  typed: string;
  filter: string;
  kind: DocumentKind | undefined;
  status: ReviewStatus | undefined;
  /** A document asked for by the address, reviewed first. */
  doc: string | undefined;
  setSearch(change: ReviewSearchChange, replace?: boolean): void;
  adding: boolean;
  announcement: ReactNode;
  announce(text: string): void;
  onAdd(): void;
  onDelete(ids: string[]): void;
}) {
  const t = useT();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const keysId = useId();
  const summary = useDocumentsSummary("waiting", props.kind, props.filter, props.status);
  const view = summary.data?.view;
  const count = view?.matchCount ?? 0;

  const [index, setIndex] = useState(0);
  // Another search, kind or status is another queue, gone through from its first document.
  useNewListFromTop([props.filter, props.kind, props.status], () => setIndex(0));
  const current = count === 0 ? 0 : Math.min(index, count - 1);
  const near = [current - 1, current, current + 1].filter((at) => at >= 0 && at < count);
  const rowAt = useDocumentRows("waiting", props.kind, props.filter, near, count, props.status);
  const id = props.doc ?? rowAt(current)?.id ?? null;

  const document = useQuery({
    queryKey: keys.document(id ?? ""),
    queryFn: () => engine.document(id ?? ""),
    enabled: id !== null,
  });
  const review = useDocumentReview(id);
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const currencies: CommodityView[] = [];
  for (const commodity of [
    accounts.data?.baseCurrency,
    ...(accounts.data?.accounts ?? []).map((account) => account.commodity),
  ]) {
    if (
      commodity?.kind === "currency" &&
      !currencies.some((known) => known.code === commodity.code)
    ) {
      currencies.push(commodity);
    }
  }

  // The next document is asked for ahead, so that it is on screen at once.
  const next = rowAt(current + 1)?.id;
  useEffect(() => {
    if (next) {
      void queryClient.prefetchQuery({
        queryKey: keys.documentReview(next),
        queryFn: () => engine.documentReview(next, readerLocale()),
      });
      void queryClient.prefetchQuery({
        queryKey: keys.document(next),
        queryFn: () => engine.document(next),
      });
    }
  }, [next, engine, queryClient]);

  const [page, setPage] = useState(1);
  const [zoom, setZoom] = useState(1);
  const [lit, setLit] = useState<FieldName | null>(null);
  const [busy, setBusy] = useState(false);
  const handle = useRef<ProposalHandle | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new document starts at its first page.
  useEffect(() => {
    setPage(1);
    setLit(null);
  }, [id]);

  const boxes: { name: FieldName; place: FieldPlace }[] = [];
  for (const field of review.data?.fields ?? []) {
    if (field.place) {
      boxes.push({ name: field.name, place: field.place });
    }
  }
  // Lighting a field found on another page turns to that page.
  const litPage = boxes.find((box) => box.name === lit)?.place.page;
  useEffect(() => {
    if (litPage !== undefined) {
      setPage(litPage);
    }
  }, [litPage]);

  const pages = document.data?.reading.pages.length ?? 0;
  // A document is called by who it is from, as given or as read; else its title or file name.
  const supplier = review.data?.fields.find((field) => field.name === "supplier")?.value;
  const title = document.data ? supplier || document.data.title || document.data.fileName : "";

  function move(by: number) {
    if (count === 0) {
      return;
    }
    setIndex(Math.min(Math.max(current + by, 0), count - 1));
    if (props.doc) {
      props.setSearch({ doc: "" }, true);
    }
  }

  async function confirm(fields: ConfirmedFields, action: ConfirmAction, choice: Choice) {
    if (id === null) {
      return;
    }
    setBusy(true);
    try {
      await engine.dispatch({ type: "confirmDocument", id, fields, action });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const words = {
        link: "review.linked",
        enter: "review.entered",
        file: "review.filedOne",
        bill: "review.billed",
      } as const;
      props.announce(t(words[choice], { title }));
      // The document leaves the queue, and the one after it takes its place.
      if (props.doc) {
        props.setSearch({ doc: "" }, true);
      }
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  async function linkSure() {
    setBusy(true);
    try {
      const outcome = await engine.dispatch({ type: "linkSureMatches", locale: readerLocale() });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const linked = outcome.result.type === "sureMatchesLinked" ? outcome.result.count : 0;
      props.announce(t("review.linkedSure", { count: linked }));
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.altKey || event.ctrlKey || event.metaKey || !(event.target instanceof Element)) {
      return;
    }
    // Keys typed into a field, or that move among its choices, are the field's own.
    if (event.target.closest("input, select, textarea, [role='combobox']")) {
      return;
    }
    switch (event.key) {
      case "ArrowDown":
        move(1);
        break;
      case "ArrowUp":
        move(-1);
        break;
      case "PageDown":
        setPage((at) => Math.min(at + 1, Math.max(pages, 1)));
        break;
      case "PageUp":
        setPage((at) => Math.max(at - 1, 1));
        break;
      case "+":
      case "=":
        setZoom((at) => zoomStep(at, 1));
        break;
      case "-":
        setZoom((at) => zoomStep(at, -1));
        break;
      case "Enter":
        if (event.target.closest("button, a")) {
          return;
        }
        handle.current?.confirm();
        break;
      case "f":
      case "F":
        handle.current?.file();
        break;
      case "Delete":
        if (id !== null) {
          props.onDelete([id]);
        }
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  // A document reviewed takes the button that was pressed with it. The keyboard goes on from the name of
  // the next one, as soon as that is there: the keys that go through the review work there too.
  const side = useRef<HTMLDivElement>(null);
  const nextPlace = useNextPlace(() => {
    takeFocus(side.current?.querySelector("h2") ?? null);
    return !review.isError;
  });

  if (summary.isError) {
    return (
      <div className="banner banner-negative" role="alert">
        <Icon name="error" />
        <span>{describeError(t, summary.error)}</span>
      </div>
    );
  }
  if (!view) {
    return (
      <p className="sr-only" role="status">
        {t("app.loading")}
      </p>
    );
  }
  const filtered = Boolean(props.filter || props.kind || props.status);
  return (
    <>
      <div className="tiles tiles-fit">
        <CountTile
          label={t("review.tile.waiting")}
          count={view.waiting}
          note={t("review.tile.waiting.sub")}
        />
        <CountTile
          label={t("review.tile.matches")}
          count={view.review.matches}
          note={t("review.tile.matches.sub")}
        />
        <CountTile
          label={t("review.tile.ready")}
          count={view.review.ready}
          note={t("review.tile.ready.sub")}
        />
        <CountTile
          label={t("review.tile.needsDetails")}
          count={view.review.needsDetails}
          note={t("review.tile.needsDetails.sub")}
        />
      </div>

      <div className="control-strip">
        <input
          type="search"
          className="register-search"
          aria-label={t("documents.search.label")}
          placeholder={t("documents.search.placeholder")}
          value={props.typed}
          onChange={(event) => props.setSearch({ q: event.target.value }, true)}
        />
        <select
          aria-label={t("documents.kind.label")}
          value={props.kind ?? ""}
          onChange={(event) => props.setSearch({ kind: event.target.value as DocumentKind | "" })}
        >
          <option value="">{t("documents.kind.all")}</option>
          {KINDS.map((choice) => (
            <option key={choice} value={choice}>
              {t(KIND_NAMES[choice])}
            </option>
          ))}
        </select>
        <select
          aria-label={t("review.status.label")}
          value={props.status ?? ""}
          onChange={(event) =>
            props.setSearch({ status: event.target.value as ReviewStatus | "", doc: "" })
          }
        >
          <option value="">{t("review.status.all")}</option>
          {REVIEW_STATUSES.map((choice) => (
            <option key={choice} value={choice}>
              {t(REVIEW_NAMES[choice])}
            </option>
          ))}
        </select>
        {count > 0 && (
          <div className="review-stepper">
            <button
              type="button"
              className="btn btn-icon"
              aria-label={t("review.previous")}
              {...untilTheEnd(current === 0, () => move(-1))}
            >
              <Icon name="chevronLeft" />
            </button>
            <span>{t("review.stepper", { number: current + 1, count })}</span>
            <button
              type="button"
              className="btn btn-icon"
              aria-label={t("review.next")}
              {...untilTheEnd(current >= count - 1, () => move(1))}
            >
              <Icon name="chevron" />
            </button>
          </div>
        )}
        <span className="grow" />
        <span className="register-note" role="status">
          {props.adding ? t("documents.adding") : props.announcement}
        </span>
        {view.review.matches > 0 && (
          <button type="button" className="btn" disabled={busy} onClick={() => void linkSure()}>
            <Icon name="link" />
            {t("review.linkSure", { count: view.review.matches })}
          </button>
        )}
      </div>

      {count === 0 ? (
        <DocumentsEmpty
          review
          total={view.totalCount}
          filtered={filtered}
          onAdd={props.onAdd}
          onShowAll={() => props.setSearch({ q: "", kind: "", status: "" })}
        />
      ) : (
        // The keys that move through the review work wherever the focus is within it.
        // biome-ignore lint/a11y/noStaticElementInteractions: see above
        <div className="review-workspace" ref={nextPlace} onKeyDown={onKeyDown}>
          <ReviewQueue
            kind={props.kind}
            filter={props.filter}
            review={props.status}
            count={count}
            current={current}
            currentId={id}
            describedBy={keysId}
            onChoose={(at) => {
              setIndex(at);
              if (props.doc) {
                props.setSearch({ doc: "" }, true);
              }
            }}
          />
          {id !== null && (
            <ReviewPage
              id={id}
              title={title}
              reading={document.data?.reading}
              page={Math.min(page, Math.max(pages, 1))}
              onPage={setPage}
              zoom={zoom}
              onZoom={setZoom}
              boxes={boxes}
              lit={lit}
            />
          )}
          <div className="review-side" ref={side}>
            {document.data && review.data && review.data.id === id ? (
              <ReviewProposal
                key={id}
                document={document.data}
                review={review.data}
                title={title}
                accounts={accounts.data?.accounts ?? []}
                currencies={currencies}
                busy={busy}
                handle={handle}
                onLit={setLit}
                onConfirm={(fields, action, choice) => void confirm(fields, action, choice)}
                onDelete={() => id !== null && props.onDelete([id])}
              />
            ) : review.isError ? (
              <div className="banner banner-negative" role="alert">
                <Icon name="error" />
                <span>{describeError(t, review.error)}</span>
              </div>
            ) : (
              <p className="muted review-loading" role="status">
                {t("review.loading")}
              </p>
            )}
          </div>
        </div>
      )}
      <p id={keysId} className="sr-only">
        {t("review.keys")}
      </p>
    </>
  );
}
