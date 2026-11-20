// The stand-in engine's documents: two waiting to be reviewed and one filed with a transaction,
// enough for the documents screens and the register's paperclip.

import type {
  Answer,
  Command,
  CommandResult,
  CommodityView,
  DocumentKind,
  DocumentRowView,
  DocumentState,
  DocumentSummary,
  DocumentView,
  Query,
} from "../engine";

interface FakeDocument {
  id: string;
  kind: DocumentKind;
  state: DocumentState;
  title: string;
  fileName: string;
  mediaType: string;
  size: number;
  issuedOn: string | null;
  supplier: string;
  total: string | null;
  notes: string;
  addedAt: string;
  transactions: string[];
}

function seed(): FakeDocument[] {
  return [
    {
      id: "d1",
      kind: "receipt",
      state: "waiting",
      title: "",
      fileName: "corner-grocer.pdf",
      mediaType: "application/pdf",
      size: 24_576,
      issuedOn: "2026-11-14",
      supplier: "Corner Grocer",
      total: "54.20",
      notes: "",
      addedAt: "2026-11-15T09:00:00Z",
      transactions: [],
    },
    {
      id: "d2",
      kind: "other",
      state: "waiting",
      title: "",
      fileName: "photo.jpg",
      mediaType: "image/jpeg",
      size: 1_572_864,
      issuedOn: null,
      supplier: "",
      total: null,
      notes: "",
      addedAt: "2026-11-16T09:00:00Z",
      transactions: [],
    },
    {
      id: "d3",
      kind: "invoice",
      state: "filed",
      title: "Electricity, October",
      fileName: "power-october.pdf",
      mediaType: "application/pdf",
      size: 48_128,
      issuedOn: "2026-11-02",
      supplier: "Bright Power",
      total: "80.00",
      notes: "",
      addedAt: "2026-11-03T09:00:00Z",
      transactions: ["t2"],
    },
  ];
}

const titleOf = (document: FakeDocument) => document.title || document.fileName;

export function fakeDocuments(currency: CommodityView) {
  let documents = seed();
  let added = 0;

  const find = (id: string) => {
    const found = documents.find((document) => document.id === id);
    if (!found) {
      throw { code: "document.not_found", message: `there is no document ${id}`, details: {} };
    }
    return found;
  };

  const summary = (document: FakeDocument): DocumentSummary => ({
    id: document.id,
    title: titleOf(document),
    kind: document.kind,
    state: document.state,
    mediaType: document.mediaType,
  });

  const row = (document: FakeDocument, index: number): DocumentRowView => ({
    id: document.id,
    index,
    kind: document.kind,
    state: document.state,
    title: titleOf(document),
    fileName: document.fileName,
    mediaType: document.mediaType,
    size: document.size,
    issuedOn: document.issuedOn,
    supplier: document.supplier,
    total: document.total,
    currency: document.total ? currency.code : null,
    links: document.transactions.length,
    addedAt: document.addedAt,
  });

  const view = (document: FakeDocument): DocumentView => ({
    id: document.id,
    kind: document.kind,
    state: document.state,
    title: document.title,
    fileName: document.fileName,
    mediaType: document.mediaType,
    size: document.size,
    hash: "0".repeat(64),
    issuedOn: document.issuedOn,
    dueOn: null,
    supplier: document.supplier,
    number: null,
    currency: document.total ? currency : null,
    total: document.total,
    tax: null,
    notes: document.notes,
    origin: "dropped",
    addedAt: document.addedAt,
    addedBy: "Sam on DESK",
    supersededBy: null,
    supersedes: [],
    links: document.transactions.map((id) => ({
      type: "transaction",
      id,
      date: "2026-11-02",
      description: "Bright Power",
      amount: "80.00",
      currency,
      accounts: ["Assets:Checking", "Expenses:Utilities"],
    })),
    originalPresent: true,
  });

  const setState = (ids: readonly string[], from: DocumentState, to: DocumentState) => {
    let count = 0;
    for (const id of ids) {
      const document = find(id);
      if (document.state === from) {
        document.state = to;
        count += 1;
      }
    }
    return count;
  };

  return {
    waiting: () => documents.filter((document) => document.state === "waiting").length,
    ofTransaction: (id: string): DocumentSummary[] =>
      documents.filter((document) => document.transactions.includes(id)).map(summary),
    countFor: (id: string) =>
      documents.filter((document) => document.transactions.includes(id)).length,

    dispatch(command: Command): CommandResult | null {
      switch (command.type) {
        case "addDocuments": {
          const ids: string[] = [];
          for (const file of command.files) {
            added += 1;
            const id = `new-document-${added}`;
            ids.push(id);
            documents = [
              {
                id,
                kind: command.kind ?? "other",
                state: command.link ? "filed" : "waiting",
                title: "",
                fileName: file.fileName,
                mediaType: "application/pdf",
                size: file.content.length,
                issuedOn: null,
                supplier: "",
                total: null,
                notes: "",
                addedAt: "2026-11-19T09:00:00Z",
                transactions: command.link?.type === "transaction" ? [command.link.id] : [],
              },
              ...documents,
            ];
          }
          return { type: "documentsAdded", added: ids, duplicates: [], refused: [] };
        }
        case "editDocument": {
          const document = find(command.id);
          Object.assign(document, {
            kind: command.kind,
            title: command.title.trim(),
            issuedOn: command.issuedOn,
            supplier: command.supplier.trim(),
            total: command.total,
            notes: command.notes,
          });
          return { type: "documentEdited", id: command.id };
        }
        case "linkDocument": {
          const document = find(command.document.trim());
          if (command.target.type === "transaction") {
            document.transactions = [...document.transactions, command.target.id];
          }
          if (document.state === "waiting") {
            document.state = "filed";
          }
          return { type: "documentLinked", id: document.id };
        }
        case "unlinkDocument": {
          const document = find(command.document);
          document.transactions = document.transactions.filter((id) => id !== command.target.id);
          return { type: "documentUnlinked", id: document.id };
        }
        case "fileDocuments":
          return { type: "documentsFiled", count: setState(command.ids, "waiting", "filed") };
        case "returnDocuments":
          return {
            type: "documentsReturned",
            count: setState(command.ids, "filed", "waiting"),
          };
        case "deleteDocuments": {
          const before = documents.length;
          documents = documents.filter((document) => !command.ids.includes(document.id));
          return { type: "documentsDeleted", count: before - documents.length };
        }
        default:
          return null;
      }
    },

    query(query: Query): Answer | null {
      switch (query.type) {
        case "documents": {
          const words = query.filter.toLowerCase().split(/\s+/).filter(Boolean);
          const kept = documents.filter(
            (document) =>
              (!query.state || document.state === query.state) &&
              (!query.kind || document.kind === query.kind) &&
              words.every((word) =>
                `${document.title} ${document.supplier} ${document.fileName}`
                  .toLowerCase()
                  .includes(word),
              ),
          );
          return {
            type: "documents",
            totalCount: documents.length,
            matchCount: kept.length,
            offset: query.offset,
            rows: kept
              .slice(query.offset, query.offset + query.limit)
              .map((document, index) => row(document, query.offset + index)),
            waiting: documents.filter((document) => document.state === "waiting").length,
            filed: documents.filter((document) => document.state === "filed").length,
            superseded: 0,
            ignored: [],
          };
        }
        case "document":
          return { type: "document", ...view(find(query.id)) };
        case "documentHistory":
          return {
            type: "documentHistory",
            entries: [
              {
                changeSet: {
                  id: `added-${query.id}`,
                  seq: 1,
                  kind: "do",
                  command: "document.add",
                  detail: titleOf(find(query.id)),
                  at: find(query.id).addedAt,
                },
                actor: "Sam on DESK",
                changes: [{ type: "added" }],
              },
            ],
          };
        case "documentOriginal": {
          const document = find(query.id);
          return {
            type: "documentOriginal",
            fileName: document.fileName,
            mediaType: document.mediaType,
            content: btoa("%PDF-1.4 a made-up receipt"),
          };
        }
        default:
          return null;
      }
    },
  };
}
