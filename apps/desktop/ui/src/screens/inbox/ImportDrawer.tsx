// Bringing a statement in. The person drops a file or chooses one; the drawer shows what it
// holds and what would come of it: which account it belongs to, how many lines are new,
// which the book already has and which cannot be read. A CSV file is shown column by
// column, each with its role, and the layout can be saved for the bank's next file.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type DragEvent, useId, useRef, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon, type IconName } from "../../components/Icon";
import type {
  CsvLayoutView,
  CsvPreview,
  DateOrder,
  PreviewStatus,
  StatementFile,
  StatementPreview,
  StatementReading,
} from "../../engine";
import { formatDecimal, formatMoment, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, type MessageId, type Translate, useT } from "../../i18n";
import { MONEY_KINDS, offeredAccounts } from "../accounts/offered";
import {
  assignRole,
  type ColumnRole,
  fromRoles,
  ROLES,
  reshapes,
  rolesOf,
  toBase64,
} from "./layout";

const DATE_ORDERS: readonly DateOrder[] = ["ymd", "dmy", "mdy"];

const STATUS: Record<PreviewStatus, { icon: IconName; word: MessageId; tone: string }> = {
  new: { icon: "plus", word: "importStatement.status.new", tone: "status-positive" },
  already_imported: {
    icon: "checkCircle",
    word: "importStatement.status.already_imported",
    tone: "",
  },
  too_precise: {
    icon: "warning",
    word: "importStatement.status.too_precise",
    tone: "status-warning",
  },
};

const ROLE_NAMES: Record<ColumnRole, MessageId> = {
  ignore: "layout.role.ignore",
  date: "layout.role.date",
  amount: "layout.role.amount",
  moneyIn: "layout.role.moneyIn",
  moneyOut: "layout.role.moneyOut",
  direction: "layout.role.direction",
  payee: "layout.role.payee",
  memo: "layout.role.memo",
  number: "layout.role.number",
  reference: "layout.role.reference",
  balance: "layout.role.balance",
};

export function ImportDrawer(props: {
  isOpen: boolean;
  /** The account the inbox is showing, if one: a good guess for where a file goes. */
  account: string;
  onClose: () => void;
  onImported: (text: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.isOpen}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide import-drawer">
          {props.isOpen && <ImportForm {...props} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/** A file chosen, with a number of its own so a second choice of the same name reads again. */
interface Chosen extends StatementFile {
  token: number;
}

/** Counts the files chosen while the app runs, so no two share a preview. */
let chosenSoFar = 0;

function ImportForm(props: {
  account: string;
  onClose: () => void;
  onImported: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const inputRef = useRef<HTMLInputElement>(null);
  const accountId = useId();
  const partId = useId();
  const dateOrderId = useId();
  const [file, setFile] = useState<Chosen | null>(null);
  const [reading, setReading] = useState<StatementReading>({ part: 0 });
  // Each CSV column's role as the person set it, which can hold half a pair of money in
  // and money out columns that the layout itself cannot.
  const [roles, setRoles] = useState<ColumnRole[] | null>(null);
  const [account, setAccount] = useState("");
  const [dragging, setDragging] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<unknown>(null);

  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const asked = account || props.account;
  const preview = useQuery({
    // Not part of the book's queries: an import refreshes those, and this drawer closes then
    // rather than reading the file again. Nothing is kept once the drawer is closed.
    queryKey: ["statementPreview", file?.token ?? 0, JSON.stringify(reading), asked],
    queryFn: () =>
      engine.previewStatement({
        file: { fileName: file?.fileName ?? "", content: file?.content ?? "" },
        reading,
        ...(asked ? { account: asked } : {}),
      }),
    enabled: file !== null,
    placeholderData: (previous) => previous,
    gcTime: 0,
  });

  async function take(chosen: File | undefined) {
    if (!chosen) {
      return;
    }
    setProblem(null);
    const bytes = new Uint8Array(await chosen.arrayBuffer());
    setReading({ part: 0 });
    setRoles(null);
    chosenSoFar += 1;
    setFile({ fileName: chosen.name, content: toBase64(bytes), token: chosenSoFar });
  }

  function onDrop(event: DragEvent<HTMLDivElement>) {
    event.preventDefault();
    setDragging(false);
    void take(event.dataTransfer.files[0]);
  }

  const view = preview.data;
  // The bank's account may have been closed here since: it is still shown as the one the file is
  // of, and the engine says that it takes nothing new.
  const target = account || view?.account?.id || props.account;
  const targets = offeredAccounts(accounts.data?.accounts ?? [], {
    kinds: MONEY_KINDS,
    chosen: [target],
  });
  const layout = reading.layout ?? view?.csv?.layout ?? null;
  const columns = view?.csv?.columns ?? 0;
  const shownRoles =
    roles && roles.length === columns ? roles : layout ? rolesOf(layout, columns) : [];

  async function bringIn() {
    if (!file || !view || !target) {
      return;
    }
    setBusy(true);
    setProblem(null);
    try {
      const outcome = await engine.dispatch({
        type: "importStatement",
        file: { fileName: file.fileName, content: file.content },
        reading,
        account: target,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const added = outcome.result.type === "statementImported" ? outcome.result.added : 0;
      props.onImported(
        added > 0
          ? t("importStatement.added", { count: added, file: file.fileName })
          : t("importStatement.nothingNew", { file: file.fileName }),
      );
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const blocked =
    !view || !target || view.currencyMismatch !== null || (view.csv !== null && !view.csv.complete);

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("importStatement.title")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("importStatement.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>

      <div className="body">
        <input
          ref={inputRef}
          type="file"
          className="sr-only"
          tabIndex={-1}
          aria-hidden="true"
          accept=".ofx,.qfx,.qif,.csv,.txt,.xml,.sta,.940,.mt940"
          onChange={(event) => void take(event.target.files?.[0])}
        />
        {/* biome-ignore lint/a11y/noStaticElementInteractions: a drop target; the button inside it is the way in by keyboard. */}
        <div
          className={dragging ? "dropzone dropzone-over" : "dropzone"}
          onDragOver={(event) => {
            event.preventDefault();
            setDragging(true);
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={onDrop}
        >
          <Icon name="upload" size={28} />
          <p>{file ? file.fileName : t("importStatement.drop")}</p>
          <p className="muted">{t("importStatement.forms")}</p>
          <button type="button" className="btn" onClick={() => inputRef.current?.click()}>
            {t(file ? "importStatement.another" : "importStatement.choose")}
          </button>
        </div>

        {file && preview.isPending && (
          <p role="status">{t("importStatement.reading", { file: file.fileName })}</p>
        )}
        {preview.isError && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, preview.error)}</span>
          </div>
        )}

        {view && (
          <>
            <Summary view={view} t={t} locale={locale} />

            <div className="field">
              <label htmlFor={accountId}>{t("importStatement.account")}</label>
              <select
                id={accountId}
                value={target}
                aria-describedby={`${accountId}-hint`}
                onChange={(event) => setAccount(event.target.value)}
              >
                <option value="" disabled>
                  {t("importStatement.account.none")}
                </option>
                {targets.map((candidate) => (
                  <option key={candidate.id} value={candidate.id}>
                    {candidate.path}
                  </option>
                ))}
              </select>
              <span id={`${accountId}-hint`} className="field-hint">
                {t("importStatement.account.hint")}
              </span>
            </div>

            {view.parts.length > 1 && (
              <div className="field">
                <label htmlFor={partId}>{t("importStatement.part")}</label>
                <select
                  id={partId}
                  value={reading.part}
                  onChange={(event) => setReading({ ...reading, part: Number(event.target.value) })}
                >
                  {view.parts.map((part, index) => (
                    <option key={`${part.bankAccount ?? index}`} value={index}>
                      {t("importStatement.partOption", {
                        account: part.bankAccount ?? String(index + 1),
                        lines: part.lines,
                      })}
                    </option>
                  ))}
                </select>
              </div>
            )}

            {view.format === "qif" && view.dateOrder && (
              <div className="field">
                <label htmlFor={dateOrderId}>{t("importStatement.dateOrder")}</label>
                <select
                  id={dateOrderId}
                  value={reading.dateOrder ?? view.dateOrder.order}
                  onChange={(event) =>
                    setReading({ ...reading, dateOrder: event.target.value as DateOrder })
                  }
                >
                  {DATE_ORDERS.map((order) => (
                    <option key={order} value={order}>
                      {t(`importStatement.dateOrder.${order}` as const)}
                    </option>
                  ))}
                </select>
                {!view.dateOrder.certain && !reading.dateOrder && (
                  <span className="field-hint status status-warning">
                    <Icon name="warning" size={18} />
                    {t("importStatement.dateOrder.guess")}
                  </span>
                )}
              </div>
            )}

            {view.csv && layout && (
              <LayoutEditor
                csv={view.csv}
                layout={layout}
                roles={shownRoles}
                guessed={view.dateOrder !== null && !view.dateOrder.certain && !reading.layout}
                onChange={(next, nextRoles) => {
                  setRoles(nextRoles);
                  setReading({ ...reading, layout: next });
                }}
                onSaved={(id) => setReading({ ...reading, layoutId: id })}
              />
            )}

            <Lines view={view} t={t} locale={locale} />
          </>
        )}

        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </div>

      <footer>
        <button
          type="button"
          className="btn btn-primary"
          disabled={busy || blocked || (view?.newLines ?? 0) === 0}
          onClick={() => void bringIn()}
        >
          {t("importStatement.add", { count: view?.newLines ?? 0 })}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("importStatement.cancel")}
        </button>
      </footer>
    </>
  );
}

/** What the file is, and what importing it would bring in. */
function Summary({ view, t, locale }: { view: StatementPreview; t: Translate; locale: string }) {
  const figure = (amount: string) => formatDecimal(amount, locale).text;
  return (
    <section className="import-summary" aria-label={t("importStatement.summary")}>
      <dl className="details">
        <dt>{t("importStatement.form")}</dt>
        <dd>
          {t("importStatement.format", {
            format: t(`importStatement.format.${view.format}` as const),
          })}
        </dd>
        {view.bankAccount && (
          <>
            <dt>{t("importStatement.bankAccount")}</dt>
            <dd>{view.bankAccount}</dd>
          </>
        )}
        {view.startsOn && view.endsOn && (
          <>
            <dt>{t("importStatement.period")}</dt>
            <dd>
              {t("importStatement.periodValue", {
                from: formatDate(view.startsOn, locale),
                to: formatDate(view.endsOn, locale),
              })}
            </dd>
          </>
        )}
        {view.opening && (
          <>
            <dt>{t("importStatement.opening")}</dt>
            <dd className="num-left">{figure(view.opening.amount)}</dd>
          </>
        )}
        {view.closing && (
          <>
            <dt>{t("importStatement.closing")}</dt>
            <dd className="num-left">{figure(view.closing.amount)}</dd>
          </>
        )}
      </dl>
      <ul className="import-counts">
        <li className="status status-positive">
          <Icon name="plus" size={18} />
          {t("importStatement.newLines", { count: view.newLines })}
        </li>
        {view.alreadyImported > 0 && (
          <li className="status">
            <Icon name="checkCircle" size={18} />
            {t("importStatement.alreadyImported", { count: view.alreadyImported })}
          </li>
        )}
        {view.unreadable > 0 && (
          <li className="status status-warning">
            <Icon name="warning" size={18} />
            {t("importStatement.unreadable", { count: view.unreadable })}
          </li>
        )}
      </ul>
      {view.importedBefore && (
        <div className="banner banner-warning">
          <Icon name="warning" />
          <span>
            {t("importStatement.before", {
              date: formatMoment(view.importedBefore.at, locale),
              account: view.importedBefore.account.path,
            })}
          </span>
        </div>
      )}
      {view.currencyMismatch && (
        <div className="banner banner-negative" role="alert">
          <Icon name="error" />
          <span>
            {t("importStatement.mismatch", {
              file: view.currencyMismatch.file,
              account: view.currencyMismatch.account,
            })}
          </span>
        </div>
      )}
      {view.notes.length > 0 && (
        <ul className="import-notes">
          {view.notes.map((note) => (
            <li key={note.code} className="muted">
              {translateNote(t, note.code, note.count)}
            </li>
          ))}
        </ul>
      )}
      {view.problems.length > 0 && (
        <ul className="import-notes">
          {view.problems.slice(0, 20).map((problem) => (
            <li key={`${problem.entry}-${problem.code}`} className="status status-warning">
              <Icon name="warning" size={18} />
              {translateProblem(t, problem.code, problem.entry, problem.text)}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function translateNote(t: Translate, code: string, count: number): string {
  switch (code) {
    case "statement.zero_left_out":
      return t("importStatement.note.statement.zero_left_out", { count });
    case "statement.pending_left_out":
      return t("importStatement.note.statement.pending_left_out", { count });
    case "statement.corrections_left_out":
      return t("importStatement.note.statement.corrections_left_out", { count });
    default:
      return `${code}: ${count}`;
  }
}

function translateProblem(t: Translate, code: string, entry: number, text: string): string {
  return code === "statement.line_date"
    ? t("importStatement.problem.statement.line_date", { entry, text })
    : t("importStatement.problem.statement.line_amount", { entry, text });
}

/** The file's first lines as they would come in. */
function Lines({ view, t, locale }: { view: StatementPreview; t: Translate; locale: string }) {
  if (view.lines.length === 0) {
    return null;
  }
  const total = view.newLines + view.alreadyImported;
  return (
    <section aria-labelledby="import-lines">
      <h3 id="import-lines">{t("importStatement.lines")}</h3>
      <table className="table import-lines">
        <thead>
          <tr>
            <th scope="col">{t("importStatement.column.date")}</th>
            <th scope="col">{t("importStatement.column.payee")}</th>
            <th scope="col" className="num">
              {t("importStatement.column.amount")}
            </th>
            <th scope="col">{t("importStatement.column.status")}</th>
          </tr>
        </thead>
        <tbody>
          {view.lines.map((line) => {
            const status = STATUS[line.status];
            const shown = formatDecimal(line.amount, locale);
            return (
              <tr key={line.entry}>
                <td>{formatDate(line.date, locale)}</td>
                <td className="register-text">
                  {line.payee || line.memo}
                  {/* The dot keeps to the words before it, should the memo start a new line. */}
                  {line.payee && line.memo && (
                    <span className="muted">
                      {"\u00a0·"} {line.memo}
                    </span>
                  )}
                </td>
                <td className={shown.negative ? "num neg" : "num"}>{shown.text}</td>
                <td>
                  <span className={`status ${status.tone}`.trim()}>
                    <Icon name={status.icon} size={18} />
                    {t(status.word)}
                  </span>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {total > view.lines.length && (
        <p className="muted">{t("importStatement.more", { count: total - view.lines.length })}</p>
      )}
    </section>
  );
}

/** A CSV file column by column, each with its role, and the conventions it is written in. */
function LayoutEditor(props: {
  csv: CsvPreview;
  layout: CsvLayoutView;
  roles: ColumnRole[];
  guessed: boolean;
  /** A new layout, with the roles that led to it; none when the columns themselves change. */
  onChange: (layout: CsvLayoutView, roles: ColumnRole[] | null) => void;
  onSaved: (id: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const nameId = useId();
  const [name, setName] = useState(props.csv.saved?.name ?? "");
  const [saved, setSaved] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const { csv, layout, roles } = props;
  const change = (patch: Partial<CsvLayoutView>) =>
    props.onChange({ ...layout, ...patch }, reshapes(patch) ? null : roles);

  async function save() {
    setProblem(null);
    try {
      const outcome = await engine.dispatch({
        type: "saveCsvLayout",
        name: name.trim(),
        signature: csv.signature,
        layout,
        ...(csv.saved ? { id: csv.saved.id } : {}),
      });
      await queryClient.invalidateQueries({ queryKey: keys.statements });
      if (outcome.result.type === "layoutSaved") {
        props.onSaved(outcome.result.id);
        setSaved(t("layout.savedAs", { name: name.trim() }));
      }
    } catch (error) {
      setProblem(error);
    }
  }

  return (
    <section className="layout-editor" aria-labelledby="layout-title">
      <h3 id="layout-title">{t("layout.title")}</h3>
      {csv.saved && <p className="muted">{t("layout.saved", { name: csv.saved.name })}</p>}
      {!csv.complete && (
        <div className="banner banner-warning">
          <Icon name="warning" />
          <span>{t("layout.incomplete")}</span>
        </div>
      )}
      <table className="table layout-columns">
        <thead>
          <tr>
            <th scope="col">{t("layout.columnHeading")}</th>
            <th scope="col">{t("layout.samples")}</th>
            <th scope="col">{t("layout.holds")}</th>
          </tr>
        </thead>
        <tbody>
          {roles.map((role, column) => {
            const label = csv.header[column] || t("layout.column", { number: column + 1 });
            const firstValues = csv.rows
              .slice(0, 3)
              .map((row) => row[column] ?? "")
              .filter((value) => value !== "");
            return (
              // biome-ignore lint/suspicious/noArrayIndexKey: a column's place is what it is.
              <tr key={column}>
                <th scope="row">{label}</th>
                <td className="layout-samples muted">
                  {firstValues.length > 0 && (
                    <ul>
                      {firstValues.map((value, place) => (
                        // biome-ignore lint/suspicious/noArrayIndexKey: values may repeat.
                        <li key={place}>{value}</li>
                      ))}
                    </ul>
                  )}
                </td>
                <td>
                  <select
                    aria-label={t("layout.role", { column: label })}
                    value={role}
                    onChange={(event) => {
                      const next = assignRole(roles, column, event.target.value as ColumnRole);
                      props.onChange(fromRoles(layout, next), next);
                    }}
                  >
                    {ROLES.map((choice) => (
                      <option key={choice} value={choice}>
                        {t(ROLE_NAMES[choice])}
                      </option>
                    ))}
                  </select>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>

      <div className="layout-options">
        <label className="field">
          <span>{t("importStatement.dateOrder")}</span>
          <select
            value={layout.dateOrder}
            onChange={(event) => change({ dateOrder: event.target.value as DateOrder })}
          >
            {DATE_ORDERS.map((order) => (
              <option key={order} value={order}>
                {t(`importStatement.dateOrder.${order}` as const)}
              </option>
            ))}
          </select>
          {props.guessed && (
            <span className="field-hint status status-warning">
              <Icon name="warning" size={18} />
              {t("importStatement.dateOrder.guess")}
            </span>
          )}
        </label>
        <label className="field">
          <span>{t("layout.decimal")}</span>
          <select
            value={layout.decimal}
            onChange={(event) =>
              change({ decimal: event.target.value as CsvLayoutView["decimal"] })
            }
          >
            <option value="point">{t("layout.decimal.point")}</option>
            <option value="comma">{t("layout.decimal.comma")}</option>
          </select>
        </label>
        <label className="field">
          <span>{t("layout.delimiter")}</span>
          <select
            value={layout.delimiter}
            onChange={(event) => change({ delimiter: event.target.value })}
          >
            <option value=",">{t("layout.delimiter.comma")}</option>
            <option value=";">{t("layout.delimiter.semicolon")}</option>
            <option value={"\t"}>{t("layout.delimiter.tab")}</option>
            <option value="|">{t("layout.delimiter.bar")}</option>
          </select>
        </label>
        <label className="field">
          <span>{t("layout.encoding")}</span>
          <select
            value={layout.encoding}
            onChange={(event) => change({ encoding: event.target.value })}
          >
            <option value="">{t("layout.encoding.auto")}</option>
            <option value="utf-8">{t("layout.encoding.utf8")}</option>
            <option value="windows-1252">{t("layout.encoding.windows")}</option>
            <option value="utf-16le">{t("layout.encoding.utf16")}</option>
          </select>
        </label>
        <label className="field">
          <span>{t("layout.skip")}</span>
          <input
            type="number"
            min={0}
            max={100}
            value={layout.skip}
            onChange={(event) => change({ skip: Math.max(0, Number(event.target.value) || 0) })}
          />
        </label>
      </div>
      <label className="check">
        <input
          type="checkbox"
          checked={layout.header}
          onChange={(event) => change({ header: event.target.checked })}
        />
        <span>{t("layout.header")}</span>
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={layout.negate}
          onChange={(event) => change({ negate: event.target.checked })}
        />
        <span>{t("layout.negate")}</span>
      </label>

      <div className="field">
        <label htmlFor={nameId}>{t("layout.name")}</label>
        <div className="layout-save">
          <input
            id={nameId}
            type="text"
            value={name}
            aria-describedby={`${nameId}-hint`}
            onChange={(event) => setName(event.target.value)}
          />
          <button
            type="button"
            className="btn"
            disabled={name.trim() === "" || !csv.complete}
            onClick={() => void save()}
          >
            {t("layout.save")}
          </button>
        </div>
        <span id={`${nameId}-hint`} className="field-hint">
          {t("layout.name.hint")}
        </span>
        {saved && (
          <span className="status status-positive" role="status">
            <Icon name="checkCircle" size={18} />
            {saved}
          </span>
        )}
        {problem !== null && (
          <span className="field-error" role="alert">
            {describeError(t, problem)}
          </span>
        )}
      </div>
    </section>
  );
}
