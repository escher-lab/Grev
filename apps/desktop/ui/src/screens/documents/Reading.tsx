// What reading a document found, as the screens show it: a thumbnail in the list, and in the
// drawer the pages as reading drew them, the text read from them, and an e-invoice's own data.
// Documents are read in the background; each part asks again as each document is read.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useId, useState } from "react";
import { keys, useEngine, useProblems } from "../../app/context";
import { Icon } from "../../components/Icon";
import { untilTheEnd } from "../../components/untilTheEnd";
import type {
  DocumentReadingView,
  DocumentRowView,
  DocumentView,
  InvoiceView,
  PageSource,
} from "../../engine";
import { formatDecimal, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { type MessageId, type Translate, useT } from "../../i18n";
import { readingOff, readingReason } from "./words";

/** A document's thumbnail once it has been read, and until then the mark of a document. */
export function Thumbnail({ row }: { row: DocumentRowView }) {
  const engine = useEngine();
  const thumbnail = useQuery({
    queryKey: keys.documentThumbnail(row.id, row.reading),
    queryFn: () => engine.documentThumbnail(row.id),
    enabled: row.reading === "read",
    staleTime: Number.POSITIVE_INFINITY,
  });
  const picture = thumbnail.data?.picture;
  return (
    <span className="document-mark">
      {picture ? (
        <img className="document-thumb" src={picture} alt="" />
      ) : (
        <Icon name="document" size={18} />
      )}
    </span>
  );
}

const SOURCES: Record<PageSource, MessageId> = {
  text: "document.reading.source.text",
  recognised: "document.reading.source.recognised",
  none: "document.reading.source.none",
};

/** The drawer's account of what reading found, with a way to read the document again. */
export function DocumentReading(props: {
  view: DocumentView;
  title: string;
  onAnnounce: (text: string) => void;
}) {
  const { view, title } = props;
  const reading = view.reading;
  const t = useT();
  const engine = useEngine();
  const problems = useProblems();
  const queryClient = useQueryClient();
  const headingId = useId();
  const [page, setPage] = useState(1);
  const count = reading.pages.length;
  const number = Math.min(page, Math.max(count, 1));

  const readAgain = async () => {
    try {
      await engine.dispatch({ type: "readAgain", ids: [view.id] });
      props.onAnnounce(t("document.reading.readingAgain", { title }));
      await queryClient.invalidateQueries({ queryKey: keys.documents });
    } catch (error) {
      problems.report(error);
    }
  };

  return (
    <section className="document-reading" aria-labelledby={headingId}>
      <div className="document-reading-head">
        <h3 id={headingId}>{t("document.reading.heading")}</h3>
        {(reading.status === "read" || reading.status === "failed") && (
          <button type="button" className="btn" onClick={() => void readAgain()}>
            <Icon name="repeat" />
            {t("document.reading.readAgain")}
          </button>
        )}
      </div>
      <ReadingState reading={reading} t={t} />
      {count > 0 && (
        <PageViewer
          id={view.id}
          title={title}
          number={number}
          count={count}
          source={reading.pages[number - 1]?.source ?? "none"}
          onPage={setPage}
        />
      )}
      {reading.pageCount > count && count > 0 && (
        <p className="muted">{t("document.reading.longDocument", { count })}</p>
      )}
      {reading.invoice && <InvoiceFacts invoice={reading.invoice} t={t} />}
      {reading.status === "read" && count > 0 && (
        <details className="document-text">
          <summary>{t("document.reading.text")}</summary>
          {reading.text.trim() === "" ? (
            <p className="muted">{t("document.reading.noText")}</p>
          ) : (
            <div className="document-text-body">{reading.text}</div>
          )}
        </details>
      )}
    </section>
  );
}

/** Where reading stands, in a sentence, when there is something to say. */
function ReadingState({ reading, t }: { reading: DocumentReadingView; t: Translate }) {
  switch (reading.status) {
    case "waiting":
      return (
        <p className="status" role="status">
          <Icon name="history" size={18} />
          {t("document.reading.waiting")}
        </p>
      );
    case "reading":
      return (
        <p className="status" role="status">
          <Icon name="eye" size={18} />
          {t("document.reading.reading")}
        </p>
      );
    case "failed":
      return (
        <p className="status status-warning">
          <Icon name="warning" size={18} />
          {t("document.reading.failed", { why: readingReason(t, reading.code) })}
        </p>
      );
    case "not_read":
      return readingOff(reading) ? (
        <p className="status status-warning">
          <Icon name="warning" size={18} />
          {t("document.reading.off")}
        </p>
      ) : (
        <p className="muted">{t("document.reading.notRead")}</p>
      );
    case "nothing_to_read":
      return <p className="muted">{t("document.reading.nothingToRead")}</p>;
    case "read":
      return null;
  }
}

/** One page as reading drew it, and a way to step through the pages. */
function PageViewer(props: {
  id: string;
  title: string;
  number: number;
  count: number;
  source: PageSource;
  onPage: (number: number) => void;
}) {
  const { id, number, count } = props;
  const engine = useEngine();
  const t = useT();
  const page = useQuery({
    queryKey: keys.documentPage(id, number),
    queryFn: () => engine.documentPage(id, number),
    placeholderData: (previous) => previous,
  });
  const drawn = page.data;
  return (
    <figure className="document-page">
      <div className="document-page-frame">
        {drawn?.picture ? (
          <img
            src={drawn.picture}
            alt={t("document.reading.pagePicture", { number, title: props.title })}
            width={drawn.width}
            height={drawn.height}
          />
        ) : (
          <p className="muted" role={page.isPending ? "status" : undefined}>
            {page.isPending ? t("document.reading.loadingPage") : t("document.reading.noPicture")}
          </p>
        )}
      </div>
      <figcaption className="page-stepper">
        {count > 1 && (
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("document.reading.previousPage")}
            {...untilTheEnd(number <= 1, () => props.onPage(number - 1))}
          >
            <Icon name="chevronLeft" />
          </button>
        )}
        <span>{t("document.reading.page", { number, count })}</span>
        {count > 1 && (
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("document.reading.nextPage")}
            {...untilTheEnd(number >= count, () => props.onPage(number + 1))}
          >
            <Icon name="chevron" />
          </button>
        )}
        <span className="muted">{t(SOURCES[props.source])}</span>
      </figcaption>
    </figure>
  );
}

/** An e-invoice's own data, exactly as it gives it. */
function InvoiceFacts({ invoice, t }: { invoice: InvoiceView; t: Translate }) {
  const locale = readerLocale();
  const money = (value: string | null) =>
    value === null
      ? null
      : `${formatDecimal(value, locale).text}${invoice.currency ? ` ${invoice.currency}` : ""}`;
  const day = (value: string | null) => (value === null ? null : formatDate(value, locale));
  const facts: [MessageId, string | null][] = [
    ["document.invoice.seller", invoice.seller.name],
    ["document.invoice.sellerVat", invoice.seller.vatId],
    ["document.invoice.buyer", invoice.buyer.name],
    ["document.invoice.number", invoice.number],
    ["document.invoice.issuedOn", day(invoice.issuedOn)],
    ["document.invoice.dueOn", day(invoice.dueOn)],
    ["document.invoice.net", money(invoice.net)],
    ["document.invoice.tax", money(invoice.tax)],
    ["document.invoice.gross", money(invoice.gross)],
    ["document.invoice.due", money(invoice.due)],
    ["document.invoice.iban", invoice.iban],
    ["document.invoice.reference", invoice.reference],
  ];
  return (
    <div className="document-invoice">
      <h4>{t("document.invoice.heading")}</h4>
      <p className="muted">
        {t(invoice.creditNote ? "document.invoice.creditNote" : "document.invoice.invoice", {
          syntax: invoice.syntax,
        })}
      </p>
      <dl className="invoice-facts">
        {facts
          .filter((fact): fact is [MessageId, string] => fact[1] !== null && fact[1] !== "")
          .map(([label, value]) => (
            <div key={label}>
              <dt>{t(label)}</dt>
              <dd>{value}</dd>
            </div>
          ))}
      </dl>
      {invoice.lines.length > 0 && (
        <details className="invoice-lines">
          <summary>{t("document.invoice.lines", { count: invoice.lines.length })}</summary>
          <ul>
            {invoice.lines.map((line, index) => (
              // Lines have no identity of their own, and never move.
              // biome-ignore lint/suspicious/noArrayIndexKey: see above
              <li key={index}>
                <span>
                  {t("document.invoice.line", {
                    name: line.name ?? "",
                    quantity: line.quantity ?? "1",
                    price: money(line.unitPrice) ?? "",
                  })}
                </span>
                <span className="num">{money(line.net)}</span>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
