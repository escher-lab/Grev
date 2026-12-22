// The documents waiting to be reviewed, one line each: a thumbnail, who it is from, its date
// and total, and where it stands in review. Only the lines on screen are drawn. The list is one
// stop for the keyboard, and the line chosen is the document under review; up and down are
// handled by the review around it, so they work wherever the focus is.

import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useEffect, useId, useRef, useState } from "react";
import type { DocumentKind, DocumentRowView, ReviewStatus } from "../../engine";
import { formatDecimal, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { type Translate, useT } from "../../i18n";
import { useDocumentRows } from "./data";
import { Thumbnail } from "./Reading";
import { fileKind, ReviewMark } from "./words";

export function ReviewQueue(props: {
  kind: DocumentKind | undefined;
  filter: string;
  review: ReviewStatus | undefined;
  count: number;
  /** The place in the list of the document under review. */
  current: number;
  /** The document under review, which may have been asked for by the address. */
  currentId: string | null;
  /** What says how the keyboard moves through the review. */
  describedBy?: string;
  onChoose(index: number, row: DocumentRowView): void;
}) {
  const t = useT();
  const locale = readerLocale();
  const listId = useId();
  const scrollRef = useRef<HTMLDivElement>(null);
  const [rowHeight] = useState(lineHeightInPixels);
  const virtualizer = useVirtualizer({
    count: props.count,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 6,
  });
  const items = virtualizer.getVirtualItems();
  const rowAt = useDocumentRows(
    "waiting",
    props.kind,
    props.filter,
    items.map((item) => item.index),
    props.count,
    props.review,
  );

  // The document under review is always in view, in another queue as in this one.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when it or the queue changes.
  useEffect(() => {
    if (props.count > 0) {
      virtualizer.scrollToIndex(props.current, { align: "auto" });
    }
  }, [props.current, props.count, props.kind, props.filter, props.review]);

  const optionId = (index: number) => `${listId}-${index}`;
  const isCurrent = (index: number) =>
    props.currentId !== null ? rowAt(index)?.id === props.currentId : index === props.current;
  const shown = items.find((item) => isCurrent(item.index));
  return (
    <div className="review-queue" ref={scrollRef} data-scroll-root="">
      <div
        role="listbox"
        tabIndex={0}
        className="review-list"
        aria-label={t("review.queue.label")}
        aria-describedby={props.describedBy}
        aria-activedescendant={shown ? optionId(shown.index) : undefined}
        style={{ blockSize: virtualizer.getTotalSize() }}
      >
        {items.map((item) => {
          const row = rowAt(item.index);
          return (
            <QueueLine
              key={item.key}
              id={optionId(item.index)}
              index={item.index}
              count={props.count}
              start={item.start}
              row={row}
              current={isCurrent(item.index)}
              locale={locale}
              t={t}
              onChoose={props.onChoose}
            />
          );
        })}
      </div>
    </div>
  );
}

const QueueLine = memo(function QueueLine(props: {
  id: string;
  index: number;
  count: number;
  start: number;
  row: DocumentRowView | undefined;
  current: boolean;
  locale: string;
  t: Translate;
  onChoose(index: number, row: DocumentRowView): void;
}) {
  const { row, t, locale } = props;
  const placed = {
    id: props.id,
    "aria-selected": props.current,
    "aria-setsize": props.count,
    "aria-posinset": props.index + 1,
    style: { transform: `translateY(${props.start}px)` },
  } as const;
  if (!row) {
    return (
      // Focus stays on the list, which points at its choice with aria-activedescendant.
      // biome-ignore lint/a11y/useFocusableInteractive: see above
      <div {...placed} role="option" className="review-line" aria-busy="true">
        <span className="muted">{t("review.queue.loading")}</span>
      </div>
    );
  }
  const name = row.supplier || row.title;
  const date = row.issuedOn ? formatDate(row.issuedOn, locale) : null;
  const total = row.total
    ? `${formatDecimal(row.total, locale).text}${row.currency ? ` ${row.currency}` : ""}`
    : null;
  return (
    // Focus stays on the list, which moves its choice with the keyboard through
    // aria-activedescendant, as a listbox does; a click chooses too.
    // biome-ignore lint/a11y/useFocusableInteractive: see above
    // biome-ignore lint/a11y/useKeyWithClickEvents: see above
    <div
      {...placed}
      role="option"
      className={props.current ? "review-line review-line-current" : "review-line"}
      onClick={() => props.onChoose(props.index, row)}
    >
      <Thumbnail row={row} />
      <span className="review-line-text">
        <span className="review-line-name">{name}</span>
        <span className="muted">
          {[date ?? fileKind(t, row.mediaType), total].filter(Boolean).join(" · ")}
        </span>
        {row.review && <ReviewMark status={row.review} t={t} />}
      </span>
    </div>
  );
});

/** The height of a line in pixels: 5.75rem, at whatever size the reader has set. */
function lineHeightInPixels(): number {
  const root = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  return Math.round((Number.isFinite(root) && root > 0 ? root : 16) * 5.75);
}
