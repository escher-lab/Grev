// What the documents screens ask the engine for, and how files reach it.
//
// The list is fetched a page at a time, only for the part on screen, as the register and the
// inbox are. Files are read in the browser and sent as base64, as statements are, in as few
// commands as their size allows: each command is one step to undo.

import { useQueries, useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { keys, useEngine } from "../../app/context";
import type {
  AddedDocuments,
  DocumentFile,
  DocumentKind,
  DocumentOrigin,
  DocumentRowView,
  DocumentState,
  DocumentTargetRef,
  Engine,
  ReviewStatus,
} from "../../engine";
import { readerLocale } from "../../format/amount";
import { toBase64 } from "../inbox/layout";

/** Documents per request. */
export const PAGE_SIZE = 200;

/** The kinds of document, in the order a person chooses among them. */
export const KINDS: readonly DocumentKind[] = [
  "receipt",
  "invoice",
  "credit_note",
  "statement",
  "contract",
  "other",
];

/** The largest file the engine keeps. */
export const LARGEST_FILE = 32 * 1024 * 1024;

/**
 * The most file content sent in one command. As base64 it grows by a third, and the
 * development server takes 48 MB a request, so this leaves room for the rest of the command.
 */
const BATCH_BYTES = 30 * 1024 * 1024;

/** Where a document waiting to be reviewed can stand, in the order the review lists them. */
export const REVIEW_STATUSES: readonly ReviewStatus[] = [
  "matches",
  "check",
  "ready",
  "needs_details",
  "reading",
  "unreadable",
];

/**
 * What a documents address can say: a filter, a kind, where in review, and the document open:
 * in the drawer, or under review.
 */
export interface DocumentsSearch {
  q?: string;
  kind?: DocumentKind;
  status?: ReviewStatus;
  doc?: string;
}

export function readDocumentsSearch(search: Record<string, unknown>): DocumentsSearch {
  const found: DocumentsSearch = {};
  if (typeof search.q === "string" && search.q !== "") {
    found.q = search.q;
  }
  if (typeof search.kind === "string" && (KINDS as readonly string[]).includes(search.kind)) {
    found.kind = search.kind as DocumentKind;
  }
  if (
    typeof search.status === "string" &&
    (REVIEW_STATUSES as readonly string[]).includes(search.status)
  ) {
    found.status = search.status as ReviewStatus;
  }
  if (typeof search.doc === "string" && search.doc !== "") {
    found.doc = search.doc;
  }
  return found;
}

/** The documents' figures and how many the choice and filter keep, without rows. */
export function useDocumentsSummary(
  state: DocumentState | undefined,
  kind: DocumentKind | undefined,
  filter: string,
  review?: ReviewStatus,
) {
  const engine = useEngine();
  return useQuery({
    queryKey: [...keys.documentRows(state ?? "", kind ?? "", filter, review ?? ""), "summary"],
    queryFn: async () => ({
      filter,
      view: await engine.documents({
        filter,
        ...(state ? { state } : {}),
        ...(kind ? { kind } : {}),
        ...(review ? { review } : {}),
        offset: 0,
        limit: 0,
        locale: readerLocale(),
      }),
    }),
    // While a new filter is worked out, keep showing the last answer.
    placeholderData: (previous) => previous,
  });
}

/**
 * The documents at `indexes`, fetched by the page, of `count` in all, with the page either
 * side fetched too. Gives undefined for a row whose page has not arrived yet.
 */
export function useDocumentRows(
  state: DocumentState | undefined,
  kind: DocumentKind | undefined,
  filter: string,
  indexes: readonly number[],
  count: number,
  review?: ReviewStatus,
): (index: number) => DocumentRowView | undefined {
  const engine = useEngine();
  const wanted = new Set(indexes.map((index) => Math.floor(index / PAGE_SIZE)));
  if (wanted.size > 0) {
    const first = Math.min(...wanted);
    const last = Math.max(...wanted);
    if (first > 0) {
      wanted.add(first - 1);
    }
    if ((last + 1) * PAGE_SIZE < count) {
      wanted.add(last + 1);
    }
  }
  const signature = [...wanted].sort((a, b) => a - b).join(",");
  const pages = useMemo(
    () => (signature === "" ? [] : signature.split(",").map(Number)),
    [signature],
  );
  const results = useQueries({
    queries: pages.map((page) => ({
      queryKey: [...keys.documentRows(state ?? "", kind ?? "", filter, review ?? ""), "page", page],
      queryFn: () =>
        engine.documents({
          filter,
          ...(state ? { state } : {}),
          ...(kind ? { kind } : {}),
          ...(review ? { review } : {}),
          offset: page * PAGE_SIZE,
          limit: PAGE_SIZE,
          locale: readerLocale(),
        }),
      gcTime: 60_000,
    })),
  });
  return (index) => {
    const page = Math.floor(index / PAGE_SIZE);
    const found = results[pages.indexOf(page)];
    return found?.data?.rows[index - page * PAGE_SIZE];
  };
}

/** What a document waiting to be reviewed says, and what to do with it. */
export function useDocumentReview(id: string | null) {
  const engine = useEngine();
  return useQuery({
    queryKey: keys.documentReview(id ?? ""),
    queryFn: () => engine.documentReview(id ?? "", readerLocale()),
    enabled: id !== null,
  });
}

/** What became of files offered to the book. */
export type Added = AddedDocuments;

/**
 * Reads files and keeps them with the book. A file larger than the engine keeps is refused
 * here, before it is read.
 */
export async function addFiles(
  engine: Engine,
  files: readonly File[],
  origin: DocumentOrigin,
  options: { link?: DocumentTargetRef; kind?: DocumentKind } = {},
): Promise<Added> {
  const result: Added = { added: [], duplicates: [], refused: [] };
  let batch: DocumentFile[] = [];
  let size = 0;

  async function send() {
    const outcome = await engine.dispatch({
      type: "addDocuments",
      files: batch,
      origin,
      ...(options.link ? { link: options.link } : {}),
      ...(options.kind ? { kind: options.kind } : {}),
    });
    if (outcome.result.type === "documentsAdded") {
      result.added.push(...outcome.result.added);
      result.duplicates.push(...outcome.result.duplicates);
      result.refused.push(...outcome.result.refused);
    }
    batch = [];
    size = 0;
  }

  for (const file of files) {
    if (file.size > LARGEST_FILE) {
      result.refused.push({ fileName: file.name, code: "document.too_large" });
      continue;
    }
    if (batch.length > 0 && size + file.size > BATCH_BYTES) {
      await send();
    }
    const bytes = new Uint8Array(await file.arrayBuffer());
    batch.push({ fileName: file.name, content: toBase64(bytes) });
    size += file.size;
  }
  if (batch.length > 0) {
    await send();
  }
  return result;
}

/** The files a drop or a paste carries, if it carries any. */
export function filesOf(transfer: DataTransfer | null): File[] {
  return transfer ? [...transfer.files] : [];
}
