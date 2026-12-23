// The documents, one row each: the date on it, a thumbnail once it has been read, what it is
// called and from whom, its kind, its total, what it is linked to, and where it stands. Only
// the rows on screen are drawn.
//
// The keyboard does everything. Up and down move between documents, Enter opens one, Space
// selects it, F files it, R sends it back to be reviewed and Delete deletes it.

import { useVirtualizer } from "@tanstack/react-virtual";
import {
  type KeyboardEvent,
  type MouseEvent,
  memo,
  type ReactNode,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { Icon } from "../../components/Icon";
import { useNewListFromTop } from "../../components/useNewListFromTop";
import type { DocumentKind, DocumentRowView, DocumentState } from "../../engine";
import { formatDecimal, readerLocale } from "../../format/amount";
import { dayOf, formatDate } from "../../format/entry";
import { useT } from "../../i18n";
import { useDocumentRows } from "./data";
import { Thumbnail } from "./Reading";
import { DocumentStatus, fileKind, KIND_NAMES, ReadingMark } from "./words";

const COLUMNS = 8;

export interface DocumentActions {
  onOpen(row: DocumentRowView): void;
  onFile(ids: string[]): void;
  onReturn(ids: string[]): void;
  onDelete(rows: DocumentRowView[]): void;
  onToggleSelect(row: DocumentRowView): void;
}

export function DocumentsTable(
  props: DocumentActions & {
    state: DocumentState | undefined;
    kind: DocumentKind | undefined;
    filter: string;
    count: number;
    selected: ReadonlySet<string>;
  },
) {
  const t = useT();
  const locale = readerLocale();
  const keysId = useId();
  const { count } = props;

  const [active, setActive] = useState<number | null>(null);
  const activeIndex = count === 0 ? null : Math.min(Math.max(active ?? 0, 0), count - 1);

  const scrollRef = useRef<HTMLDivElement>(null);
  const headRef = useRef<HTMLTableSectionElement>(null);
  const [headHeight, setHeadHeight] = useState(0);
  const [rowHeight] = useState(rowHeightInPixels);
  useLayoutEffect(() => {
    setHeadHeight(headRef.current?.offsetHeight ?? 0);
  }, []);

  const virtualizer = useVirtualizer<HTMLDivElement, HTMLTableSectionElement>({
    count,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 8,
    scrollMargin: headHeight,
    scrollPaddingStart: headHeight,
  });
  const items = virtualizer.getVirtualItems();
  const rowAt = useDocumentRows(
    props.state,
    props.kind,
    props.filter,
    items.map((item) => item.index),
    count,
  );

  const focusRequest = useRef<number | null>(null);
  useLayoutEffect(() => {
    const wanted = focusRequest.current;
    if (wanted === null) {
      return;
    }
    const row = scrollRef.current?.querySelector<HTMLElement>(`tr[data-row-index="${wanted}"]`);
    if (row) {
      focusRequest.current = null;
      row.focus({ preventScroll: true });
    }
  });

  function focusRow(index: number) {
    if (count === 0) {
      return;
    }
    const next = Math.min(Math.max(index, 0), count - 1);
    setActive(next);
    focusRequest.current = next;
    virtualizer.scrollToIndex(next, { align: "auto" });
  }

  // When the row with the cursor is taken away (filed, deleted), focus goes to the row that
  // takes its place rather than leaving the list.
  const rowHadFocus = useRef(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the count changes.
  useLayoutEffect(() => {
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (rowHadFocus.current && lost && activeIndex !== null) {
      focusRow(activeIndex);
    }
  }, [count]);

  // Another search, kind or state is another list: the cursor starts again on its first row, and
  // the focus follows it if it was in the list.
  useNewListFromTop([props.state, props.kind, props.filter], () => {
    if (focusRequest.current !== null || scrollRef.current?.contains(document.activeElement)) {
      focusRow(0);
    } else {
      setActive(null);
      virtualizer.scrollToOffset(0);
    }
  });

  function rowsPerScreen(): number {
    const height = (scrollRef.current?.clientHeight ?? 0) - headHeight;
    return Math.max(1, Math.floor(height / rowHeight) - 1);
  }

  function rowFromEvent(target: EventTarget): { index: number; row?: DocumentRowView } | null {
    if (!(target instanceof Element)) {
      return null;
    }
    const element = target.closest<HTMLElement>("tr[data-row-index]");
    if (!element) {
      return null;
    }
    const index = Number(element.dataset.rowIndex);
    return { index, row: rowAt(index) };
  }

  function onKeyDown(event: KeyboardEvent<HTMLTableElement>) {
    if (!(event.target instanceof HTMLTableRowElement)) {
      return;
    }
    const found = rowFromEvent(event.target);
    if (!found || event.altKey || event.ctrlKey || event.metaKey) {
      return;
    }
    const { index, row } = found;
    switch (event.key) {
      case "ArrowDown":
        focusRow(index + 1);
        break;
      case "ArrowUp":
        focusRow(index - 1);
        break;
      case "PageDown":
        focusRow(index + rowsPerScreen());
        break;
      case "PageUp":
        focusRow(index - rowsPerScreen());
        break;
      case "Home":
        focusRow(0);
        break;
      case "End":
        focusRow(count - 1);
        break;
      case "Enter":
      case "i":
      case "I":
        if (row) {
          props.onOpen(row);
        }
        break;
      case " ":
        if (row) {
          props.onToggleSelect(row);
        }
        break;
      case "f":
      case "F":
        if (row?.state === "waiting") {
          props.onFile([row.id]);
        }
        break;
      case "r":
      case "R":
        if (row?.state === "filed") {
          props.onReturn([row.id]);
        }
        break;
      case "Delete":
        if (row) {
          props.onDelete([row]);
        }
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  function onClick(event: MouseEvent<HTMLTableElement>) {
    const found = rowFromEvent(event.target);
    if (!found) {
      return;
    }
    setActive(found.index);
    const action =
      event.target instanceof Element
        ? event.target.closest<HTMLElement>("[data-action]")?.dataset.action
        : undefined;
    if (action === "open" && found.row) {
      props.onOpen(found.row);
    }
  }

  function onDoubleClick(event: MouseEvent<HTMLTableElement>) {
    if (!(event.target instanceof Element) || event.target.closest("[data-action], input")) {
      return;
    }
    const found = rowFromEvent(event.target);
    if (found?.row) {
      props.onOpen(found.row);
    }
  }

  const bodies: ReactNode[] = [];
  let reached = headHeight;
  for (const item of items) {
    if (item.start > reached) {
      bodies.push(<Spacer key={`gap-${item.index}`} height={item.start - reached} />);
    }
    const row = rowAt(item.index);
    bodies.push(
      <DocumentLine
        key={String(item.key)}
        index={item.index}
        row={row}
        selected={item.index === activeIndex}
        checked={row !== undefined && props.selected.has(row.id)}
        locale={locale}
        measureRef={virtualizer.measureElement}
        onToggleSelect={props.onToggleSelect}
      />,
    );
    reached = item.end;
  }
  const rest = virtualizer.getTotalSize() + headHeight - reached;
  if (rest > 0) {
    bodies.push(<Spacer key="rest" height={rest} />);
  }

  return (
    <div className="register-scroll documents-scroll" ref={scrollRef} data-scroll-root="">
      <table
        className="table register-table documents-table"
        // A real table keeps its rows and column headings for assistive technology; the
        // grid role adds that its rows are moved between and acted on with the keyboard.
        // biome-ignore lint/a11y/noNoninteractiveElementToInteractiveRole: an ARIA data grid.
        role="grid"
        aria-label={t("documents.table.caption")}
        aria-describedby={keysId}
        aria-rowcount={count + 1}
        onKeyDown={onKeyDown}
        onFocus={(event) => {
          if (event.target instanceof HTMLTableRowElement) {
            rowHadFocus.current = true;
          }
        }}
        onBlur={(event) => {
          const next = event.relatedTarget;
          if (next instanceof Node && !event.currentTarget.contains(next)) {
            rowHadFocus.current = false;
          }
        }}
        onClick={onClick}
        onDoubleClick={onDoubleClick}
      >
        <colgroup>
          <col className="col-select" />
          <col className="col-date" />
          <col className="col-description" />
          <col className="col-kind" />
          <col className="col-figure" />
          <col className="col-links" />
          <col className="col-state" />
          <col className="col-action" />
        </colgroup>
        <thead ref={headRef}>
          <tr aria-rowindex={1}>
            <th scope="col">
              <span className="sr-only">{t("documents.column.select")}</span>
            </th>
            <th scope="col">{t("documents.column.date")}</th>
            <th scope="col">{t("documents.column.document")}</th>
            <th scope="col">{t("documents.column.kind")}</th>
            <th scope="col" className="num">
              {t("documents.column.total")}
            </th>
            <th scope="col">{t("documents.column.links")}</th>
            <th scope="col">{t("documents.column.state")}</th>
            <th scope="col">
              <span className="sr-only">{t("documents.column.action")}</span>
            </th>
          </tr>
        </thead>
        {bodies}
      </table>
      <p id={keysId} className="sr-only">
        {t("documents.keys")}
      </p>
    </div>
  );
}

function Spacer({ height }: { height: number }) {
  return (
    <tbody className="register-spacer" aria-hidden="true">
      <tr style={{ height }}>
        <td colSpan={COLUMNS} />
      </tr>
    </tbody>
  );
}

const DocumentLine = memo(function DocumentLine(props: {
  index: number;
  row: DocumentRowView | undefined;
  selected: boolean;
  checked: boolean;
  locale: string;
  measureRef: (element: HTMLTableSectionElement | null) => void;
  onToggleSelect(row: DocumentRowView): void;
}) {
  const t = useT();
  const { row, index, locale } = props;
  const rowProps = {
    "data-row-index": index,
    "aria-rowindex": index + 2,
    "aria-selected": props.selected,
    tabIndex: props.selected ? 0 : -1,
  };
  if (!row) {
    return (
      <tbody ref={props.measureRef} data-index={index}>
        <tr className="register-row" aria-busy="true" {...rowProps}>
          <td colSpan={COLUMNS} className="muted">
            {t("documents.loadingRow")}
          </td>
        </tr>
      </tbody>
    );
  }
  const date = row.issuedOn ?? dayOf(row.addedAt);
  return (
    <tbody ref={props.measureRef} data-index={index}>
      <tr className="register-row documents-row" {...rowProps}>
        <td className="inbox-select">
          <label className="inbox-check">
            <input
              type="checkbox"
              tabIndex={-1}
              checked={props.checked}
              aria-label={t("documents.select", { title: row.title })}
              onChange={() => props.onToggleSelect(row)}
            />
          </label>
        </td>
        <td>
          {formatDate(date, locale)}
          {!row.issuedOn && <span className="sr-only"> {t("documents.dateAdded")}</span>}
        </td>
        <td className="register-text">
          <span className="document-cell">
            <Thumbnail row={row} />
            <span className="document-name">{row.title}</span>
            <span className="muted document-from">
              {" · "}
              {row.supplier || fileKind(t, row.mediaType)}
            </span>
            <ReadingMark status={row.reading} t={t} />
          </span>
        </td>
        <td>{t(KIND_NAMES[row.kind])}</td>
        <td className="num">
          {row.total && (
            <>
              {formatDecimal(row.total, locale).text}
              {row.currency && <span className="muted"> {row.currency}</span>}
            </>
          )}
        </td>
        <td>
          {row.links > 0 ? (
            <span className="status">
              <Icon name="paperclip" size={18} />
              {t("documents.links", { count: row.links })}
            </span>
          ) : (
            <span className="muted">{t("documents.notLinked")}</span>
          )}
        </td>
        <td>
          <DocumentStatus state={row.state} t={t} />
        </td>
        <td className="inbox-action">
          <button type="button" className="btn btn-ghost" data-action="open" tabIndex={-1}>
            {t("documents.open")}
          </button>
        </td>
      </tr>
    </tbody>
  );
});

/** The height of a row in pixels: 2.75rem, at whatever size the reader has set. */
function rowHeightInPixels(): number {
  const root = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  return Math.round((Number.isFinite(root) && root > 0 ? root : 16) * 2.75);
}
