// The stand-in engine's documents: two waiting to be reviewed, one filed with a transaction and
// an old receipt filed alone, enough for the documents screens and the register's paperclip.
// One has been read, one could not be, and the filed invoice is an e-invoice with two pages. The
// receipt read matches the weekly shop already in the book. Receipts are kept six years from
// their date and invoices ten from the end of their year, so the invoice is held and the old
// receipt may go. Two files in the documents folder belong to no document.

import type {
  Answer,
  BillLineView,
  Command,
  CommandResult,
  CommodityView,
  CountedFrom,
  DocumentFile,
  DocumentKind,
  DocumentReviewView,
  DocumentRowView,
  DocumentState,
  DocumentSummary,
  DocumentView,
  InvoiceView,
  KindKeepingView,
  LooseOriginalView,
  PastDocumentView,
  Query,
  ReadingStatus,
  ReviewCounts,
  ReviewStatus,
} from "../engine";
import { dayOf } from "../format/entry";

/** A picture small enough to write here: one pixel, as a PNG. */
const PIXEL =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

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
  reading: ReadingStatus;
  /** Why it could not be read. */
  code: string | null;
  /** The text read from each page. */
  pages: string[];
  invoice: InvoiceView | null;
  /** Where it stands in review, while it waits. */
  review: ReviewStatus;
  /** The newer version that replaced it. */
  supersededBy?: string;
  /** The file itself, in base64, where it is not a made-up PDF. */
  content?: string;
  /** The lines an e-invoice would give its bill, where it is one. */
  billLines?: BillLineView[];
}

/** The day the stand-in reckons keeping periods on. */
const TODAY = "2026-11-20";

const KINDS: readonly DocumentKind[] = [
  "receipt",
  "invoice",
  "credit_note",
  "statement",
  "contract",
  "other",
];

/** The first day a document dated `dated` may go, kept `years` counted from `from`. */
function mayGoOn(dated: string, years: number, from: CountedFrom): string {
  const year = Number(dated.slice(0, 4)) + years;
  return from === "year_end" ? `${year + 1}-01-01` : `${year}${dated.slice(4)}`;
}

const ELECTRICITY: InvoiceView = {
  syntax: "CII",
  profile: "urn:cen.eu:en16931:2017",
  creditNote: false,
  number: "INV-2026-1107",
  issuedOn: "2026-11-02",
  dueOn: "2026-12-02",
  currency: "USD",
  seller: { name: "Bright Power Ltd", vatId: "GB987654321", country: "GB" },
  buyer: { name: "Sam Taylor", vatId: null, country: null },
  net: "66.67",
  tax: "13.33",
  gross: "80.00",
  due: "80.00",
  taxes: [],
  iban: "GB33QQQQ99012312345678",
  bic: null,
  reference: "INV-2026-1107",
  lines: [{ name: "Energy used", quantity: "1", unitPrice: "66.67", net: "66.67" }],
};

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
      reading: "read",
      code: null,
      pages: ["Corner Grocer\n14/11/2026\nTotal 54.20"],
      invoice: null,
      review: "matches",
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
      // The evening of the 16th in New York, where the tests are.
      addedAt: "2026-11-17T01:30:00Z",
      transactions: [],
      reading: "failed",
      code: "document.unreadable",
      pages: [],
      invoice: null,
      review: "unreadable",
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
      reading: "read",
      code: null,
      pages: ["Bright Power Ltd\nInvoice INV-2026-1107", "Total due 80.00"],
      invoice: ELECTRICITY,
      review: "matches",
    },
    {
      id: "d4",
      kind: "receipt",
      state: "filed",
      title: "",
      fileName: "old-receipt.pdf",
      mediaType: "application/pdf",
      size: 12_288,
      issuedOn: "2017-03-04",
      supplier: "Corner Grocer",
      total: "12.00",
      notes: "",
      addedAt: "2017-03-05T09:00:00Z",
      transactions: [],
      reading: "read",
      code: null,
      pages: ["Corner Grocer\nTotal 12.00"],
      invoice: null,
      review: "matches",
    },
  ];
}

/** A supplier's e-invoice waiting for review, whose lines the bill would take as they are. */
function supplierEinvoice(): FakeDocument {
  const line = (description: string, quantity: string, price: string, amount: string) => ({
    description,
    quantity,
    unit: "",
    price,
    amount,
  });
  return {
    id: "d-einvoice",
    kind: "invoice",
    state: "waiting",
    title: "",
    fileName: "papier-nord-b-0042.pdf",
    mediaType: "application/pdf",
    size: 61_440,
    issuedOn: "2026-11-18",
    supplier: "Papier Nord (made up)",
    total: "96.14",
    notes: "",
    addedAt: "2026-11-19T09:00:00Z",
    transactions: [],
    reading: "read",
    code: null,
    pages: ["Papier Nord (made up)\nRechnung B-0042\n18.11.2026\nGesamt 96,14"],
    invoice: null,
    review: "ready",
    billLines: [
      { ...line("Copy paper, ream", "20", "4.25", "85.00"), taxCode: "DE19" },
      { ...line("Binding", "1", "12.00", "12.00"), taxCode: "DE7" },
      { ...line("Delivery", "1", "5.00", "5.00"), taxCode: null },
      { ...line("Deposit given back", "-1", "20.00", "-20.00"), taxCode: "DE19" },
    ],
  };
}

const titleOf = (document: FakeDocument) => document.title || document.fileName;

export function fakeDocuments(
  currency: CommodityView,
  options: {
    /** Whether a supplier's e-invoice also waits for review. */
    einvoice?: boolean;
    /** The currency that e-invoice is in, where that is not the book's. */
    einvoiceIn?: CommodityView;
    /** Why no document can be read from now on, where the reading helper cannot be locked in. */
    readingOff?: string;
  } = {},
) {
  const why = options.readingOff;
  let documents = options.einvoice ? [...seed(), supplierEinvoice()] : seed();
  let added = 0;
  const rules = new Map<DocumentKind, { years: number; countedFrom: CountedFrom }>([
    ["receipt", { years: 6, countedFrom: "date" }],
    ["invoice", { years: 10, countedFrom: "year_end" }],
  ]);
  let loose: LooseOriginalView[] = [
    {
      hash: "a".repeat(64),
      size: 30_720,
      fileName: "old-statement.pdf",
      title: "",
      kind: "statement",
      supplier: "First Bank",
      issuedOn: "2026-09-30",
      leftAt: "2026-10-15T09:00:00Z",
    },
    {
      hash: "b".repeat(64),
      size: 2_048,
      fileName: "",
      title: "",
      kind: null,
      supplier: "",
      issuedOn: null,
      leftAt: null,
    },
  ];

  /** The first day a document may go, while its period holds it. */
  const keptUntil = (document: FakeDocument): string | null => {
    const end = periodEnd(document);
    return end !== null && TODAY < end ? end : null;
  };
  const periodEnd = (document: FakeDocument): string | null => {
    const rule = rules.get(document.kind);
    if (document.state === "waiting" || !rule) {
      return null;
    }
    const dated = document.issuedOn ?? dayOf(document.addedAt);
    return mayGoOn(dated, rule.years, rule.countedFrom);
  };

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
    reading: document.reading,
    review: document.state === "waiting" ? document.review : null,
  });

  /** The review of a waiting document: the receipt read matches the weekly shop. */
  const review = (document: FakeDocument): DocumentReviewView => {
    const read = document.reading === "read";
    const place = (y: number) => ({ page: 1, x: 1000, y, width: 5000, height: 300 });
    return {
      id: document.id,
      status: document.review,
      kind: document.kind,
      fields: [
        {
          name: "issuedOn",
          value: read ? document.issuedOn : null,
          source: read && document.issuedOn ? "read" : "missing",
          confidence: read ? 80 : 0,
          place: read ? place(1400) : null,
        },
        { name: "dueOn", value: null, source: "missing", confidence: 0, place: null },
        {
          name: "supplier",
          value: read ? document.supplier || null : null,
          source: read && document.supplier ? "read" : "missing",
          confidence: read ? 90 : 0,
          place: read ? place(1000) : null,
        },
        { name: "number", value: null, source: "missing", confidence: 0, place: null },
        {
          name: "total",
          value: read ? document.total : null,
          source: read && document.total ? "read" : "missing",
          confidence: read ? 55 : 0,
          place: read ? place(1800) : null,
        },
        { name: "tax", value: null, source: "missing", confidence: 0, place: null },
      ],
      currency: (document.billLines && options.einvoiceIn) ?? currency,
      candidates:
        document.review === "matches"
          ? [
              {
                transaction: {
                  id: "t2",
                  date: "2026-11-14",
                  description: "Weekly shop",
                  amount: "54.20",
                  currency,
                  accounts: ["Expenses:Groceries", "Assets:Checking"],
                },
                score: 80,
                days: 0,
                words: false,
                number: false,
                hasDocument: false,
              },
            ]
          : [],
      draft:
        read && document.issuedOn && document.total
          ? {
              date: document.issuedOn,
              description: document.supplier,
              amount: document.total,
              paidFrom: {
                id: "Assets:Checking",
                path: "Assets:Checking",
                kind: "asset",
                commodity: currency,
              },
              other: {
                id: "Expenses:Groceries",
                path: "Expenses:Groceries",
                kind: "expense",
                commodity: currency,
              },
              incoming: false,
              confidence: 70,
              examples: 3,
            }
          : null,
      billLines: document.billLines ?? [],
      missing: read ? [] : ["issuedOn", "total"],
    };
  };

  const counts = (): ReviewCounts => {
    const waiting = documents.filter((document) => document.state === "waiting");
    const of = (status: ReviewStatus) =>
      waiting.filter((document) => document.review === status).length;
    return {
      matches: of("matches"),
      check: of("check"),
      ready: of("ready"),
      needsDetails: of("needs_details"),
    };
  };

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
    supersededBy: document.supersededBy ? summary(find(document.supersededBy)) : null,
    supersedes: documents.filter((older) => older.supersededBy === document.id).map(summary),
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
    keptUntil: keptUntil(document),
    bill: null,
    reading: {
      status: document.reading,
      code: document.code,
      pageCount: document.pages.length,
      pages: document.pages.map((_, index) => ({
        number: index + 1,
        width: 595,
        height: 842,
        source: "text",
        picture: true,
      })),
      engine: null,
      text: document.pages.map((page) => `${page}\n`).join("\n"),
      invoice: document.invoice,
      readAt: document.reading === "read" ? "2026-11-16T09:01:00Z" : null,
      thumbnail: document.reading === "read",
    },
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
    /** Keeps a picture as a filed document, as the business's logo is kept; or finds the one
     * kept already with the same content. Returns its id. */
    keepPicture(file: DocumentFile, mediaType: string): string {
      const earlier = documents.find((document) => document.content === file.content);
      if (earlier) {
        return earlier.id;
      }
      added += 1;
      const id = `new-document-${added}`;
      documents = [
        {
          id,
          kind: "other",
          state: "filed",
          title: "",
          fileName: file.fileName,
          mediaType,
          size: file.content.length,
          issuedOn: null,
          supplier: "",
          total: null,
          notes: "",
          addedAt: "2026-11-19T09:00:00Z",
          transactions: [],
          reading: "read",
          code: null,
          pages: [],
          invoice: null,
          review: "matches",
          content: file.content,
        },
        ...documents,
      ];
      return id;
    },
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
                pages: [],
                invoice: null,
                ...(why
                  ? { reading: "not_read", code: "reader.not_locked", review: "needs_details" }
                  : { reading: "waiting", code: null, review: "reading" }),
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
        case "returnDocuments": {
          const held = command.ids
            .map(find)
            .filter((document) => document.state === "filed" && keptUntil(document) !== null);
          const first = held[0];
          if (first) {
            throw {
              code: held.length > 1 ? "document.retained_return_many" : "document.retained_return",
              message: `${titleOf(first)} is kept`,
              details: {
                title: titleOf(first),
                date: keptUntil(first) ?? "",
                count: String(held.length),
              },
            };
          }
          return {
            type: "documentsReturned",
            count: setState(command.ids, "filed", "waiting"),
          };
        }
        case "deleteDocuments": {
          const held = command.ids.map(find).filter((document) => keptUntil(document) !== null);
          const first = held[0];
          if (first) {
            throw {
              code: held.length > 1 ? "document.retained_many" : "document.retained",
              message: `${titleOf(first)} is kept`,
              details: {
                title: titleOf(first),
                date: keptUntil(first) ?? "",
                count: String(held.length),
              },
            };
          }
          const going = documents.filter((document) => command.ids.includes(document.id));
          documents = documents.filter((document) => !command.ids.includes(document.id));
          loose = [
            ...going.map((document) => ({
              hash: `${document.id}`.padEnd(64, "0"),
              size: document.size,
              fileName: document.fileName,
              title: document.title,
              kind: document.kind,
              supplier: document.supplier,
              issuedOn: document.issuedOn,
              leftAt: "2026-11-20T10:00:00Z",
            })),
            ...loose,
          ];
          return { type: "documentsDeleted", count: going.length };
        }
        case "supersedeDocument": {
          const older = find(command.id);
          added += 1;
          const id = `newer-${added}`;
          documents = [
            {
              ...older,
              id,
              fileName: command.file.fileName,
              transactions: older.transactions,
              reading: "waiting",
              supersededBy: undefined,
            },
            ...documents,
          ];
          older.transactions = [];
          older.state = "superseded";
          older.supersededBy = id;
          return { type: "documentSuperseded", id };
        }
        case "setRetention": {
          if (command.years === null) {
            rules.delete(command.kind);
          } else {
            rules.set(command.kind, { years: command.years, countedFrom: command.countedFrom });
          }
          return {
            type: "retentionSet",
            kind: command.kind,
            years: command.years,
            countedFrom: command.countedFrom,
          };
        }
        case "removeOriginals": {
          const going = loose.filter((file) => command.hashes.includes(file.hash));
          loose = loose.filter((file) => !command.hashes.includes(file.hash));
          const bytes = going.reduce((sum, file) => sum + file.size, 0);
          return {
            type: "originalsRemoved",
            count: going.length,
            kilobytes: Math.ceil(bytes / 1024),
            failed: [],
          };
        }
        case "confirmDocument": {
          const document = find(command.id);
          Object.assign(document, {
            kind: command.fields.kind,
            issuedOn: command.fields.issuedOn,
            supplier: command.fields.supplier.trim(),
            total: command.fields.total,
            state: "filed",
          });
          let transaction: string | null = null;
          if (command.action.type === "link") {
            transaction = command.action.transaction;
          } else if (command.action.type === "enter" || command.action.type === "bill") {
            added += 1;
            transaction = `entered-${added}`;
          }
          if (transaction) {
            document.transactions = [...document.transactions, transaction];
          }
          return { type: "documentConfirmed", id: document.id, transaction };
        }
        case "linkSureMatches": {
          let count = 0;
          for (const document of documents) {
            if (document.state === "waiting" && document.review === "matches") {
              document.transactions = [...document.transactions, "t2"];
              document.state = "filed";
              count += 1;
            }
          }
          return { type: "sureMatchesLinked", count };
        }
        case "readAgain": {
          if (why) {
            throw {
              code: "reader.not_locked",
              message: "no document can be read",
              details: { why },
            };
          }
          for (const id of command.ids) {
            Object.assign(find(id), { reading: "waiting", code: null });
          }
          return { type: "readingAgain", count: command.ids.length };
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
              (!query.review ||
                (document.state === "waiting" && document.review === query.review)) &&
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
            reading: {
              on: !why,
              waiting: documents.filter(
                (document) => document.reading === "waiting" || document.reading === "reading",
              ).length,
              whyNot: why ?? null,
            },
            review: counts(),
          };
        }
        case "documentReview":
          return { type: "documentReview", ...review(find(query.id)) };
        case "keeping": {
          const kinds: KindKeepingView[] = KINDS.map((kind) => {
            const rule = rules.get(kind);
            const ofKind = documents.filter((document) => document.kind === kind);
            const ends = ofKind.map(periodEnd).filter((end): end is string => end !== null);
            return {
              kind,
              years: rule?.years ?? null,
              countedFrom: rule?.countedFrom ?? "year_end",
              kept: ends.filter((end) => TODAY < end).length,
              past: ends.filter((end) => TODAY >= end).length,
            };
          });
          const past: PastDocumentView[] = documents.flatMap((document) => {
            const end = periodEnd(document);
            return end !== null && TODAY >= end
              ? [
                  {
                    id: document.id,
                    title: titleOf(document),
                    kind: document.kind,
                    state: document.state,
                    dated: document.issuedOn ?? dayOf(document.addedAt),
                    mayGoOn: end,
                  },
                ]
              : [];
          });
          return { type: "keeping", kinds, past, pastCount: past.length, today: TODAY };
        }
        case "documentSpace": {
          const kilobytes = (sizes: number[]) =>
            Math.ceil(sizes.reduce((sum, size) => sum + size, 0) / 1024);
          return {
            type: "documentSpace",
            originals: {
              count: documents.length + loose.length,
              kilobytes: kilobytes([
                ...documents.map((document) => document.size),
                ...loose.map((file) => file.size),
              ]),
            },
            loose: { count: loose.length, kilobytes: kilobytes(loose.map((file) => file.size)) },
            cacheKilobytes: 2_048,
          };
        }
        case "looseOriginals":
          return { type: "looseOriginals", originals: loose };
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
        case "documentPage": {
          const document = find(query.id);
          const text = document.pages[query.page - 1];
          if (text === undefined) {
            throw { code: "document.page_not_found", message: "no such page", details: {} };
          }
          return {
            type: "documentPage",
            number: query.page,
            picture: PIXEL,
            width: 1400,
            height: 1981,
            lines: text.split("\n").map((line, index) => ({
              text: line,
              x: 1000,
              y: 1000 + index * 400,
              width: 5000,
              height: 300,
            })),
          };
        }
        case "documentThumbnail": {
          const document = find(query.id);
          return {
            type: "documentThumbnail",
            picture: document.reading === "read" ? PIXEL : null,
          };
        }
        case "documentOriginal": {
          const document = find(query.id);
          return {
            type: "documentOriginal",
            fileName: document.fileName,
            mediaType: document.mediaType,
            content: document.content ?? btoa("%PDF-1.4 a made-up receipt"),
          };
        }
        default:
          return null;
      }
    },
  };
}
