// Keeping documents: how long each kind is kept, the documents past their period, the files no
// document holds any more, and a folder to watch for new documents.
//
// A period guards against deleting a filed document too soon. Deleting one past its period is
// the ordinary delete, which Undo takes back. Removing a file for good is the one step here
// that cannot be undone, so it asks first.

import { type UseQueryResult, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import { keys, useEngine, useProblems } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import { WithPath } from "../../components/Words";
import type {
  CountedFrom,
  DocumentKind,
  KeepingView,
  KindKeepingView,
  LooseOriginalsView,
  LooseOriginalView,
} from "../../engine";
import { formatMoment, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { CountTile } from "../inbox/InboxFrame";
import { fileSize, KIND_NAMES } from "./words";

/** The longest keeping period, in years. */
const LONGEST = 100;

const COUNTED_FROM: readonly CountedFrom[] = ["year_end", "date"];

const PLURAL_NAMES = {
  receipt: "keeping.kinds.receipt",
  invoice: "keeping.kinds.invoice",
  credit_note: "keeping.kinds.credit_note",
  statement: "keeping.kinds.statement",
  contract: "keeping.kinds.contract",
  other: "keeping.kinds.other",
} as const satisfies Record<DocumentKind, string>;

const LOWER_NAMES = {
  receipt: "keeping.kindsLower.receipt",
  invoice: "keeping.kindsLower.invoice",
  credit_note: "keeping.kindsLower.credit_note",
  statement: "keeping.kindsLower.statement",
  contract: "keeping.kindsLower.contract",
  other: "keeping.kindsLower.other",
} as const satisfies Record<DocumentKind, string>;

export function KeepingWorkspace(props: {
  announcement: ReactNode;
  announce: (text: string) => void;
  /** Asks to delete documents; the screen asks the person first. */
  onDelete: (ids: string[]) => void;
}) {
  const engine = useEngine();
  const t = useT();
  const keeping = useQuery({ queryKey: keys.keeping, queryFn: () => engine.keeping() });
  // The room taken looks at every file, so it follows the rest rather than holding it up.
  const space = useQuery({ queryKey: keys.documentSpace, queryFn: () => engine.documentSpace() });
  const room = space.data;
  const loose = useQuery({
    queryKey: keys.looseOriginals,
    queryFn: () => engine.looseOriginals(),
  });

  if (keeping.isError) {
    return (
      <div className="banner banner-negative" role="alert">
        <Icon name="error" />
        <span>{describeError(t, keeping.error)}</span>
      </div>
    );
  }
  const view = keeping.data;
  if (!view) {
    return (
      <p className="sr-only" role="status">
        {t("keeping.loading")}
      </p>
    );
  }
  return (
    <>
      <div className="tiles tiles-fit">
        <CountTile
          label={t("keeping.tile.past")}
          count={view.pastCount}
          note={t("keeping.tile.past.sub")}
        />
        <SizeTile
          label={t("keeping.tile.originals")}
          kilobytes={room?.originals.kilobytes}
          note={room ? t("keeping.tile.originals.sub", { count: room.originals.count }) : ""}
        />
        <SizeTile
          label={t("keeping.tile.loose")}
          kilobytes={room?.loose.kilobytes}
          note={room ? t("keeping.tile.loose.sub", { count: room.loose.count }) : ""}
        />
        <SizeTile
          label={t("keeping.tile.cache")}
          kilobytes={room?.cacheKilobytes}
          note={t("keeping.tile.cache.sub")}
        />
      </div>
      <p className="keeping-note" role="status">
        {props.announcement}
      </p>
      <Periods kinds={view.kinds} announce={props.announce} />
      <Past view={view} onDelete={props.onDelete} />
      <LooseFiles loose={loose} announce={props.announce} />
      <Watching announce={props.announce} />
    </>
  );
}

/** A size in a tile, or while it is being worked out, a word saying so. */
function SizeTile(props: { label: string; kilobytes: number | undefined; note: string }) {
  const t = useT();
  return (
    <div className="tile" aria-busy={props.kilobytes === undefined || undefined}>
      <span className="label">{props.label}</span>
      <span className="value">
        {props.kilobytes === undefined
          ? t("keeping.measuring")
          : fileSize(t, props.kilobytes * 1024, readerLocale())}
      </span>
      <span className="sub">{props.note}</span>
    </div>
  );
}

/** Each kind's period, each changed and saved on its own. */
function Periods(props: { kinds: readonly KindKeepingView[]; announce: (text: string) => void }) {
  const t = useT();
  return (
    <section className="keeping-section" aria-labelledby="keeping-periods">
      <h2 id="keeping-periods">{t("keeping.periods.title")}</h2>
      <p className="muted keeping-hint">{t("keeping.periods.hint")}</p>
      <TableScroll>
        <table className="table keeping-periods">
          <caption className="sr-only">{t("keeping.periods.caption")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("keeping.column.kind")}</th>
              <th scope="col">{t("keeping.column.years")}</th>
              <th scope="col">{t("keeping.column.from")}</th>
              <th scope="col" className="num">
                {t("keeping.column.kept")}
              </th>
              <th scope="col" className="num">
                {t("keeping.column.past")}
              </th>
              <th scope="col">
                <span className="sr-only">{t("keeping.column.action")}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {props.kinds.map((kind) => (
              // Keyed by what is saved, so a change made elsewhere, or undone, starts the row
              // afresh.
              <PeriodRow
                key={`${kind.kind}:${kind.years ?? ""}:${kind.countedFrom}`}
                view={kind}
                announce={props.announce}
              />
            ))}
          </tbody>
        </table>
      </TableScroll>
    </section>
  );
}

function PeriodRow(props: { view: KindKeepingView; announce: (text: string) => void }) {
  const { view } = props;
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  const [years, setYears] = useState(view.years === null ? "" : String(view.years));
  const [from, setFrom] = useState<CountedFrom>(view.countedFrom);
  const [busy, setBusy] = useState(false);

  const typed = years.trim();
  const wanted = typed === "" ? null : Number(typed);
  const invalid = wanted !== null && (!Number.isInteger(wanted) || wanted < 1 || wanted > LONGEST);
  const changed = wanted !== view.years || (wanted !== null && from !== view.countedFrom);
  const lower = t(LOWER_NAMES[view.kind]);
  const errorId = `keeping-years-error-${view.kind}`;

  async function save() {
    if (invalid || !changed) {
      return;
    }
    setBusy(true);
    try {
      await engine.dispatch({
        type: "setRetention",
        kind: view.kind,
        years: wanted,
        countedFrom: from,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const kind = t(PLURAL_NAMES[view.kind]);
      props.announce(
        wanted === null
          ? t("keeping.cleared", { kind })
          : t("keeping.set", { kind, years: wanted }),
      );
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <tr className="table-row-h">
      <th scope="row" className="keeping-kind">
        {t(KIND_NAMES[view.kind])}
      </th>
      <td>
        <span className="keeping-years">
          <input
            type="number"
            min={1}
            max={LONGEST}
            step={1}
            inputMode="numeric"
            value={years}
            placeholder={t("keeping.years.none")}
            aria-label={t("keeping.years.label", { kind: lower })}
            aria-invalid={invalid || undefined}
            aria-describedby={invalid ? errorId : undefined}
            onChange={(event) => setYears(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                void save();
              }
            }}
          />
          <span className="muted">{t("keeping.years.unit")}</span>
        </span>
        {invalid && (
          <span id={errorId} className="field-error">
            {t("keeping.years.invalid")}
          </span>
        )}
      </td>
      <td>
        <select
          value={from}
          disabled={wanted === null}
          aria-label={t("keeping.from.label", { kind: lower })}
          onChange={(event) => setFrom(event.target.value as CountedFrom)}
        >
          {COUNTED_FROM.map((choice) => (
            <option key={choice} value={choice}>
              {t(`keeping.from.${choice}`)}
            </option>
          ))}
        </select>
      </td>
      <td className="num">{view.kept.toLocaleString(locale)}</td>
      <td className="num">{view.past.toLocaleString(locale)}</td>
      <td>
        <button
          type="button"
          className="btn btn-sm"
          disabled={busy || !changed || invalid}
          aria-label={t("keeping.saveFor", { kind: lower })}
          onClick={() => void save()}
        >
          {t("keeping.save")}
        </button>
      </td>
    </tr>
  );
}

/** The documents past their period, which may now be deleted as any other is. */
function Past(props: { view: KeepingView; onDelete: (ids: string[]) => void }) {
  const { view } = props;
  const t = useT();
  const locale = readerLocale();
  return (
    <section className="keeping-section" aria-labelledby="keeping-past">
      <div className="keeping-section-head">
        <h2 id="keeping-past">{t("keeping.past.title")}</h2>
        {view.past.length > 0 && (
          <button
            type="button"
            className="btn"
            onClick={() => props.onDelete(view.past.map((past) => past.id))}
          >
            <Icon name="trash" />
            {t("keeping.past.delete", { count: view.past.length })}
          </button>
        )}
      </div>
      {view.pastCount === 0 ? (
        <p className="muted">{t("keeping.past.empty")}</p>
      ) : (
        <>
          {view.pastCount > view.past.length && (
            <p className="muted">
              {t("keeping.past.shown", { shown: view.past.length, count: view.pastCount })}
            </p>
          )}
          <TableScroll>
            <table className="table">
              <caption className="sr-only">{t("keeping.past.caption")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("keeping.column.document")}</th>
                  <th scope="col">{t("keeping.column.kind")}</th>
                  <th scope="col">{t("keeping.column.dated")}</th>
                  <th scope="col">{t("keeping.column.mayGo")}</th>
                </tr>
              </thead>
              <tbody>
                {view.past.map((past) => (
                  <tr key={past.id} className="table-row-h">
                    <td>
                      <Link to="/documents/keeping" search={{ doc: past.id }}>
                        {past.title}
                      </Link>
                    </td>
                    <td>{t(KIND_NAMES[past.kind])}</td>
                    <td>{formatDate(past.dated, locale)}</td>
                    <td>{formatDate(past.mayGoOn, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableScroll>
        </>
      )}
    </section>
  );
}

/** The files in the documents folder that no document holds, to remove for good. */
function LooseFiles(props: {
  loose: UseQueryResult<LooseOriginalsView>;
  announce: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(() => new Set());
  const [asking, setAsking] = useState(false);
  const files = props.loose.data?.originals ?? [];
  // Only files still listed count as chosen.
  const picked = files.filter((file) => chosen.has(file.hash));
  const all = files.length > 0 && picked.length === files.length;

  function toggle(hash: string) {
    setChosen((current) => {
      const next = new Set(current);
      if (!next.delete(hash)) {
        next.add(hash);
      }
      return next;
    });
  }

  async function remove() {
    setAsking(false);
    try {
      const outcome = await engine.dispatch({
        type: "removeOriginals",
        hashes: picked.map((file) => file.hash),
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setChosen(new Set());
      if (outcome.result.type === "originalsRemoved") {
        const removed = outcome.result;
        const words = [
          t("keeping.removed", {
            count: removed.count,
            size: fileSize(t, removed.kilobytes * 1024, locale),
          }),
        ];
        if (removed.failed.length > 0) {
          words.push(t("keeping.removeFailed", { count: removed.failed.length }));
        }
        props.announce(words.join(" "));
      }
    } catch (error) {
      problems.report(error);
    }
  }

  return (
    <section className="keeping-section" aria-labelledby="keeping-loose">
      <div className="keeping-section-head">
        <h2 id="keeping-loose">{t("keeping.loose.title")}</h2>
        {files.length > 0 && (
          <button
            type="button"
            className="btn btn-danger"
            disabled={picked.length === 0}
            onClick={() => setAsking(true)}
          >
            <Icon name="trash" />
            {t("keeping.loose.remove", { count: picked.length })}
          </button>
        )}
      </div>
      <p className="muted keeping-hint">{t("keeping.loose.hint")}</p>
      {props.loose.isError ? (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>{describeError(t, props.loose.error)}</span>
        </div>
      ) : files.length === 0 ? (
        <p className="muted">
          {props.loose.data ? t("keeping.loose.empty") : t("keeping.loading")}
        </p>
      ) : (
        <TableScroll>
          <table className="table">
            <caption className="sr-only">{t("keeping.loose.caption")}</caption>
            <thead>
              <tr>
                <th scope="col" className="keeping-check">
                  <label className="inbox-check">
                    <input
                      type="checkbox"
                      checked={all}
                      aria-label={t("keeping.loose.selectAll")}
                      onChange={() =>
                        setChosen(all ? new Set() : new Set(files.map((file) => file.hash)))
                      }
                    />
                  </label>
                </th>
                <th scope="col">{t("keeping.column.file")}</th>
                <th scope="col">{t("keeping.column.was")}</th>
                <th scope="col">{t("keeping.column.left")}</th>
                <th scope="col" className="num">
                  {t("keeping.column.size")}
                </th>
              </tr>
            </thead>
            <tbody>
              {files.map((file) => (
                <tr key={file.hash} className="table-row-h" aria-selected={chosen.has(file.hash)}>
                  <td className="keeping-check">
                    <label className="inbox-check">
                      <input
                        type="checkbox"
                        checked={chosen.has(file.hash)}
                        aria-label={t("keeping.loose.select", { file: nameOf(t, file) })}
                        onChange={() => toggle(file.hash)}
                      />
                    </label>
                  </td>
                  <td className="col-words">{nameOf(t, file)}</td>
                  <td>{whatItWas(t, file, locale)}</td>
                  <td>
                    {file.leftAt && (
                      <time dateTime={file.leftAt}>{formatMoment(file.leftAt, locale)}</time>
                    )}
                  </td>
                  <td className="num">{fileSize(t, file.size, locale)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </TableScroll>
      )}
      <ConfirmDialog
        isOpen={asking}
        title={t("keeping.confirmRemove.title", { count: picked.length })}
        body={t("keeping.confirmRemove.body", { count: picked.length })}
        confirmLabel={t("keeping.confirmRemove.remove")}
        cancelLabel={t("keeping.confirmRemove.keep")}
        onConfirm={() => void remove()}
        onCancel={() => setAsking(false)}
      />
    </section>
  );
}

function nameOf(t: ReturnType<typeof useT>, file: LooseOriginalView): string {
  return file.fileName || t("keeping.loose.unknown");
}

function whatItWas(t: ReturnType<typeof useT>, file: LooseOriginalView, locale: string): string {
  const parts = [
    file.kind ? t(KIND_NAMES[file.kind]) : "",
    file.title,
    file.supplier,
    file.issuedOn ? formatDate(file.issuedOn, locale) : "",
  ];
  return parts.filter((part) => part !== "").join(" · ");
}

/** The folder watched for new documents: chosen here in the desktop app. */
function Watching(props: { announce: (text: string) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const watched = useQuery({
    queryKey: keys.watchedFolder,
    queryFn: () => engine.watchedFolder(),
  });
  const folder = watched.data ?? null;

  async function choose() {
    try {
      const chosen = await engine.watchFolder();
      queryClient.setQueryData(keys.watchedFolder, chosen);
      if (chosen !== null && chosen !== folder) {
        props.announce(t("keeping.watch.started", { folder: chosen }));
      }
    } catch (error) {
      problems.report(error);
    }
  }

  async function stop() {
    try {
      await engine.stopWatching();
      queryClient.setQueryData(keys.watchedFolder, null);
      props.announce(t("keeping.watch.stopped"));
    } catch (error) {
      problems.report(error);
    }
  }

  return (
    <section className="keeping-section" aria-labelledby="keeping-watch">
      <h2 id="keeping-watch">{t("keeping.watch.title")}</h2>
      <p className="muted keeping-hint">{t("keeping.watch.hint")}</p>
      <p className="status keeping-folder">
        <Icon name="folder" size={18} />
        <span>
          {folder === null ? (
            t("keeping.watch.none")
          ) : (
            <WithPath text={t("keeping.watch.watching", { folder })} />
          )}
        </span>
      </p>
      {engine.canWatchFolder ? (
        <div className="keeping-actions">
          <button type="button" className="btn" onClick={() => void choose()}>
            <Icon name="folder" />
            {folder === null ? t("keeping.watch.choose") : t("keeping.watch.chooseAnother")}
          </button>
          {folder !== null && (
            <button type="button" className="btn" onClick={() => void stop()}>
              {t("keeping.watch.stop")}
            </button>
          )}
        </div>
      ) : (
        <p className="muted">
          {folder === null ? t("keeping.watch.desktopOnly") : t("keeping.watch.server")}
        </p>
      )}
    </section>
  );
}
