// The page of a document under review, as reading drew it, with a box where each field was
// found. The field in focus beside it lights its box, and brings it into view. The page fits
// the column's width; zooming makes it larger, and the column scrolls.

import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useEffect, useRef } from "react";
import { keys, useEngine, useProblems } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { DocumentReadingView, FieldName, FieldPlace } from "../../engine";
import { useT } from "../../i18n";
import { readingOff, readingReason } from "./words";

/** How far the page can be zoomed, as shares of the column's width. */
export const ZOOMS: readonly number[] = [0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3];
const LEAST_ZOOM = 0.5;
const MOST_ZOOM = 3;

export function ReviewPage(props: {
  id: string;
  title: string;
  reading: DocumentReadingView | undefined;
  /** The page shown, counting from 1. */
  page: number;
  onPage(page: number): void;
  zoom: number;
  onZoom(zoom: number): void;
  /** Where each field was found. */
  boxes: readonly { name: FieldName; place: FieldPlace }[];
  /** The field in focus, whose box is lit. */
  lit: FieldName | null;
}) {
  const t = useT();
  const engine = useEngine();
  const problems = useProblems();
  const { id, page, reading } = props;
  const count = reading?.pages.length ?? 0;
  const drawn = useQuery({
    queryKey: keys.documentPage(id, page),
    queryFn: () => engine.documentPage(id, page),
    enabled: count > 0,
  });
  const litRef = useRef<HTMLSpanElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: when another field lights up.
  useEffect(() => {
    litRef.current?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [props.lit, page]);

  const step = (by: number) => {
    const at = ZOOMS.findIndex((zoom) => zoom >= props.zoom);
    const next = ZOOMS[Math.min(Math.max((at < 0 ? 2 : at) + by, 0), ZOOMS.length - 1)];
    props.onZoom(next ?? 1);
  };

  let body: ReactNode;
  if (!reading || reading.status === "waiting" || reading.status === "reading") {
    body = (
      <p className="status review-page-note" role="status">
        <Icon name="eye" size={18} />
        {t("review.page.reading")}
      </p>
    );
  } else if (reading.status === "failed" || readingOff(reading)) {
    // What it says is filled in by hand, from the original.
    body = (
      <div className="review-page-unread">
        <p className="status status-warning review-page-note">
          <Icon name="warning" size={18} />
          {reading.status === "failed"
            ? t("document.reading.failed", { why: readingReason(t, reading.code) })
            : t("review.page.off")}
        </p>
        <button
          type="button"
          className="btn"
          onClick={() => void engine.openOriginal(id).catch(problems.report)}
        >
          <Icon name="openOutside" />
          {t("document.openOriginal")}
        </button>
      </div>
    );
  } else if (count === 0) {
    body = (
      <p className="muted review-page-note">
        {reading.invoice ? t("review.page.invoice") : t("review.page.none")}
      </p>
    );
  } else {
    const picture = drawn.data?.picture;
    body = (
      <div className="review-sheet" style={{ inlineSize: `${props.zoom * 100}%` }}>
        {picture ? (
          <img
            src={picture}
            alt={t("document.reading.pagePicture", { number: page, title: props.title })}
            width={drawn.data?.width}
            height={drawn.data?.height}
          />
        ) : (
          <p className="muted review-page-note" role={drawn.isPending ? "status" : undefined}>
            {drawn.isPending ? t("document.reading.loadingPage") : t("document.reading.noPicture")}
          </p>
        )}
        {picture &&
          props.boxes
            .filter((box) => box.place.page === page)
            .map((box) => (
              <span
                key={box.name}
                ref={box.name === props.lit ? litRef : undefined}
                className={box.name === props.lit ? "field-box field-box-lit" : "field-box"}
                aria-hidden="true"
                style={{
                  insetInlineStart: `${box.place.x / 100}%`,
                  insetBlockStart: `${box.place.y / 100}%`,
                  inlineSize: `${box.place.width / 100}%`,
                  blockSize: `${box.place.height / 100}%`,
                }}
              />
            ))}
      </div>
    );
  }

  return (
    <section className="review-page" aria-label={t("review.page.label")}>
      <div className="review-page-frame">{body}</div>
      {count > 0 && (
        <div className="page-stepper review-page-tools">
          {count > 1 && (
            <button
              type="button"
              className="btn btn-icon"
              aria-label={t("document.reading.previousPage")}
              disabled={page <= 1}
              onClick={() => props.onPage(page - 1)}
            >
              <Icon name="chevronLeft" />
            </button>
          )}
          <span>{t("document.reading.page", { number: page, count })}</span>
          {count > 1 && (
            <button
              type="button"
              className="btn btn-icon"
              aria-label={t("document.reading.nextPage")}
              disabled={page >= count}
              onClick={() => props.onPage(page + 1)}
            >
              <Icon name="chevron" />
            </button>
          )}
          <span className="grow" />
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("review.page.zoomOut")}
            disabled={props.zoom <= LEAST_ZOOM}
            onClick={() => step(-1)}
          >
            <Icon name="zoomOut" />
          </button>
          <span className="review-zoom" aria-live="polite">
            {t("review.page.zoom", { percent: Math.round(props.zoom * 100) })}
          </span>
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("review.page.zoomIn")}
            disabled={props.zoom >= MOST_ZOOM}
            onClick={() => step(1)}
          >
            <Icon name="zoomIn" />
          </button>
          <button
            type="button"
            className="btn"
            disabled={props.zoom === 1}
            onClick={() => props.onZoom(1)}
          >
            {t("review.page.fit")}
          </button>
        </div>
      )}
    </section>
  );
}
