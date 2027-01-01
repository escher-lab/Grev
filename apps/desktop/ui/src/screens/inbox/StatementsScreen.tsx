// Every statement brought in, newest first: the account it went to, the period it covers,
// what became of its lines, and whether the book agrees with the bank's closing balance.
// Below them, the saved CSV layouts, to rename or delete.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type FormEvent, useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { SavedLayoutView, StatementView } from "../../engine";
import { formatDecimal, formatMoment, readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import { ImportDrawer } from "./ImportDrawer";
import { InboxHead, useAnnouncement } from "./InboxFrame";

export function StatementsScreen() {
  const engine = useEngine();
  const t = useT();
  const statements = useQuery({ queryKey: keys.statements, queryFn: () => engine.statements() });
  const [importing, setImporting] = useState(false);
  const [announcement, announce] = useAnnouncement();

  return (
    <main className="main">
      <div className="page inbox-page">
        <ProblemBanner />
        <InboxHead onImport={() => setImporting(true)} />
        <p className="register-note" role="status">
          {announcement}
        </p>

        {statements.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, statements.error)}</span>
          </div>
        ) : statements.isPending ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            {statements.data.statements.length === 0 ? (
              <div className="card pattern-blocks">
                <div className="empty">
                  <h2>{t("statements.empty.title")}</h2>
                  <p>{t("statements.empty.body")}</p>
                  <button
                    type="button"
                    className="btn btn-primary"
                    onClick={() => setImporting(true)}
                  >
                    <Icon name="upload" />
                    {t("inbox.import")}
                  </button>
                </div>
              </div>
            ) : (
              <StatementTable statements={statements.data.statements} t={t} />
            )}
            <Layouts layouts={statements.data.layouts} onAnnounce={announce} />
          </>
        )}
      </div>

      <ImportDrawer
        isOpen={importing}
        account=""
        onClose={() => setImporting(false)}
        onImported={(text) => {
          setImporting(false);
          announce(text);
        }}
      />
    </main>
  );
}

function StatementTable({ statements, t }: { statements: StatementView[]; t: Translate }) {
  const locale = readerLocale();
  return (
    <TableScroll>
      <table className="table statements-table">
        <caption className="sr-only">{t("statements.caption")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("statements.column.imported")}</th>
            <th scope="col">{t("statements.column.file")}</th>
            <th scope="col">{t("statements.column.account")}</th>
            <th scope="col">{t("statements.column.period")}</th>
            <th scope="col">{t("statements.column.lines")}</th>
            <th scope="col" className="num">
              {t("statements.column.closing")}
            </th>
            <th scope="col">{t("statements.column.check")}</th>
            <th scope="col">{t("statements.column.reconciled")}</th>
          </tr>
        </thead>
        <tbody>
          {statements.map((statement) => (
            <tr key={statement.id} className="table-row-h">
              <td>
                <time dateTime={statement.importedAt}>
                  {formatMoment(statement.importedAt, locale)}
                </time>
              </td>
              <td>
                <span className="statement-file">{statement.fileName}</span>
                <span className="muted statement-file">
                  {t("importStatement.format", {
                    format: t(`importStatement.format.${statement.format}` as const),
                  })}
                </span>
                {statement.document && (
                  <Link
                    to="/documents/all"
                    search={{ doc: statement.document.id }}
                    className="statement-file statement-kept"
                  >
                    <Icon name="paperclip" size={18} />
                    {t("statements.kept")}
                  </Link>
                )}
              </td>
              <td>
                <Link to="/account/$accountId" params={{ accountId: statement.account.id }}>
                  {statement.account.path}
                </Link>
              </td>
              <td>
                {statement.startsOn && statement.endsOn
                  ? t("importStatement.periodValue", {
                      from: formatDate(statement.startsOn, locale),
                      to: formatDate(statement.endsOn, locale),
                    })
                  : t("statements.notStated")}
              </td>
              <td>
                {t("statements.lines", {
                  waiting: statement.waiting,
                  done: statement.entered + statement.matched,
                  dismissed: statement.dismissed,
                })}
              </td>
              <td className="num">
                {statement.closing
                  ? formatDecimal(statement.closing, locale).text
                  : t("statements.notStated")}
              </td>
              <td className="col-words">
                <BalanceCheck statement={statement} t={t} locale={locale} />
              </td>
              <td>
                {statement.reconciled ? (
                  <span className="status status-positive">
                    <Icon name="checkCircle" size={18} />
                    {t("statements.reconciled")}
                  </span>
                ) : statement.reconcilable ? (
                  <Link
                    to="/account/$accountId/reconcile"
                    params={{ accountId: statement.account.id }}
                    search={{ statement: statement.id }}
                    className="btn"
                  >
                    {t("statements.reconcile")}
                  </Link>
                ) : (
                  <span className="muted">{t("statements.notReconciled")}</span>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableScroll>
  );
}

/** Whether the book, at the statement's closing date, agrees with the bank. */
function BalanceCheck(props: { statement: StatementView; t: Translate; locale: string }) {
  const { statement, t } = props;
  const check = statement.balanceCheck;
  if (!check) {
    return <span className="muted">{t("statements.check.none")}</span>;
  }
  if (check.agrees) {
    return (
      <span className="status status-positive">
        <Icon name="checkCircle" size={18} />
        {t("statements.check.agrees")}
      </span>
    );
  }
  if (statement.waiting > 0) {
    return (
      <span className="status">
        <Icon name="inbox" size={18} />
        {t("statements.check.waiting")}
      </span>
    );
  }
  return (
    <span className="status status-warning">
      <Icon name="warning" size={18} />
      {t("statements.check.differs", { book: formatDecimal(check.book, props.locale).text })}
    </span>
  );
}

/** The saved CSV layouts, each to rename or delete. */
function Layouts(props: { layouts: SavedLayoutView[]; onAnnounce: (text: string) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const problems = useProblems();
  const t = useT();
  const [renaming, setRenaming] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [deleting, setDeleting] = useState<SavedLayoutView | null>(null);

  async function rename(event: FormEvent, layout: SavedLayoutView) {
    event.preventDefault();
    try {
      await engine.dispatch({
        type: "saveCsvLayout",
        id: layout.id,
        name: name.trim(),
        // The header row as the layout recognises it, unchanged.
        signature: layout.columns.join("\u001f"),
        layout: layout.layout,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      setRenaming(null);
      props.onAnnounce(t("layout.savedAs", { name: name.trim() }));
    } catch (error) {
      problems.report(error);
    }
  }

  async function remove(layout: SavedLayoutView) {
    setDeleting(null);
    try {
      await engine.dispatch({ type: "deleteCsvLayout", id: layout.id });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onAnnounce(t("statements.layouts.deleted", { name: layout.name }));
    } catch (error) {
      problems.report(error);
    }
  }

  return (
    <section className="statements-layouts" aria-labelledby="layouts-title">
      <h2 id="layouts-title">{t("statements.layouts")}</h2>
      {props.layouts.length === 0 ? (
        <p className="muted">{t("statements.layouts.empty")}</p>
      ) : (
        <div className="table-scroll-narrow">
          <table className="table">
            <caption className="sr-only">{t("statements.layouts.caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("statements.layouts.name")}</th>
                <th scope="col">{t("statements.layouts.columns")}</th>
                <th scope="col" className="num">
                  {t("statements.layouts.used")}
                </th>
                <th scope="col">
                  <span className="sr-only">{t("rules.column.actions")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {props.layouts.map((layout) => (
                <tr key={layout.id} className="table-row-h">
                  <td>
                    {renaming === layout.id ? (
                      <form
                        className="layout-rename"
                        onSubmit={(event) => void rename(event, layout)}
                      >
                        <input
                          type="text"
                          aria-label={t("statements.layouts.renameLabel", { name: layout.name })}
                          // biome-ignore lint/a11y/noAutofocus: the person asked to rename this.
                          autoFocus
                          value={name}
                          onChange={(event) => setName(event.target.value)}
                          onKeyDown={(event) => {
                            if (event.key === "Escape") {
                              setRenaming(null);
                            }
                          }}
                        />
                        <button type="submit" className="btn" disabled={name.trim() === ""}>
                          {t("statements.layouts.saveName")}
                        </button>
                      </form>
                    ) : (
                      layout.name
                    )}
                  </td>
                  <td>
                    {layout.columns.length > 0 ? (
                      layout.columns.join(", ")
                    ) : (
                      <span className="muted">{t("statements.layouts.noHeader")}</span>
                    )}
                  </td>
                  <td className="num">{layout.used}</td>
                  <td>
                    <div className="row-actions">
                      {renaming !== layout.id && (
                        <button
                          type="button"
                          className="btn"
                          onClick={() => {
                            setName(layout.name);
                            setRenaming(layout.id);
                          }}
                        >
                          <Icon name="edit" />
                          {t("statements.layouts.rename")}
                        </button>
                      )}
                      <button type="button" className="btn" onClick={() => setDeleting(layout)}>
                        <Icon name="trash" />
                        {t("statements.layouts.delete")}
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <ConfirmDialog
        isOpen={deleting !== null}
        title={t("statements.layouts.confirm.title", { name: deleting?.name ?? "" })}
        body={t("statements.layouts.confirm.body")}
        confirmLabel={t("statements.layouts.confirm.delete")}
        cancelLabel={t("rule.cancel")}
        onConfirm={() => deleting && void remove(deleting)}
        onCancel={() => setDeleting(null)}
      />
    </section>
  );
}
