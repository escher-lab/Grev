// One job on a page of its own. Figures first, as tiles: what it earned, what it cost, the one
// less the other, and how many costs wait to be charged on. Then its details, the costs
// waiting, and its documents. A new invoice for the job starts from here, and the job is
// changed, closed or opened again.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { keys, ProblemBanner, useEngine, useProblems } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { PageProblem } from "../../components/PageProblem";
import { TableScroll } from "../../components/TableScroll";
import { Tile } from "../../components/Tile";
import type { CommodityView, CostView, JobPage } from "../../engine";
import { toEngineError } from "../../engine";
import { formatDecimal, formatQuantity, readerLocale, withUnit } from "../../format/amount";
import { formatDate, numberMarks, today } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { CountTile, useAnnouncement, useSayOnward } from "../inbox/InboxFrame";
import { InvoiceTable } from "./InvoicesScreen";
import { type JobDraft, JobDrawer } from "./JobDrawer";
import { ActiveStatus } from "./parts";

const route = getRouteApi("/business/job/$id");

/** A job as its drawer changes it, its rate written the reader's way. */
function draftOf(view: JobPage, locale: string): JobDraft {
  return {
    id: view.id,
    contact: view.contact.id,
    number: view.number,
    name: view.name,
    reference: view.reference,
    rate: view.rate.replace(".", numberMarks(locale).decimal),
    notes: view.notes,
    open: view.open,
    uses: view.uses,
  };
}

export function JobScreen() {
  const { id } = route.useParams();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const problems = useProblems();
  const t = useT();
  const locale = readerLocale();
  // It cannot be asked for once it is deleted, and it is here until the list of jobs has opened.
  const [going, setGoing] = useState(false);
  const page = useQuery({
    queryKey: keys.job(id),
    queryFn: () => engine.job(id),
    enabled: !going,
  });
  const [announcement, announce] = useAnnouncement(id);
  const sayOnward = useSayOnward();
  const [editing, setEditing] = useState<JobDraft | null>(null);
  const [busy, setBusy] = useState(false);
  const view = page.data;

  /** Closes the job, or opens it again, keeping all else as it is. */
  async function setOpen(open: boolean) {
    if (!view) {
      return;
    }
    try {
      await engine.dispatch({
        type: "saveJob",
        id: view.id,
        contact: view.contact.id,
        number: view.number,
        name: view.name,
        reference: view.reference,
        rate: view.rate,
        notes: view.notes,
        open,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      announce(t(open ? "jobPage.reopened" : "jobPage.closed", { name: view.name }));
    } catch (error) {
      problems.report(error);
    }
  }

  /** Starts a draft invoice for the job's customer, naming the job, and opens it. */
  async function newInvoice() {
    if (!view) {
      return;
    }
    setBusy(true);
    try {
      const outcome = await engine.dispatch({
        type: "saveInvoice",
        kind: "invoice",
        contact: view.contact.id,
        date: today(),
        theirNumber: "",
        orderRef: view.reference,
        buyerRef: "",
        notes: "",
        memo: "",
        job: view.id,
        lines: [],
        costs: [],
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      if (outcome.result.type === "invoiceSaved") {
        await navigate({ to: "/business/invoice/$id", params: { id: outcome.result.id } });
      }
    } catch (error) {
      problems.report(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="main">
      <div className="page business-page job-page">
        <ProblemBanner />
        <Link to="/business/jobs" className="back-link">
          <Icon name="chevronLeft" />
          {t("jobPage.back")}
        </Link>
        <p className="register-note" role="status">
          {announcement}
        </p>
        {page.isError && toEngineError(page.error).code === "job.not_found" ? (
          <PageProblem title={t("jobPage.gone.title")} gone>
            {t("jobPage.gone")}
          </PageProblem>
        ) : page.isError ? (
          <PageProblem title={t("jobPage.gone.title")}>{describeError(t, page.error)}</PageProblem>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <div className="page-head">
              <div>
                <h1>{view.name}</h1>
                <p>
                  {view.number !== "" && `${view.number} · `}
                  <Link to="/business/contact/$id" params={{ id: view.contact.id }}>
                    {view.contact.name}
                  </Link>
                </p>
              </div>
              <div className="page-actions">
                {view.open && view.contact.customer && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    disabled={busy}
                    onClick={() => void newInvoice()}
                  >
                    <Icon name="plus" />
                    {t("jobPage.newInvoice")}
                  </button>
                )}
                <button
                  type="button"
                  className="btn"
                  onClick={() => setEditing(draftOf(view, locale))}
                >
                  <Icon name="edit" />
                  {t("jobPage.edit")}
                </button>
                <button type="button" className="btn" onClick={() => void setOpen(!view.open)}>
                  <Icon name={view.open ? "pause" : "restore"} />
                  {t(view.open ? "jobPage.close" : "jobPage.reopen")}
                </button>
              </div>
            </div>

            <div className="tiles tiles-fit">
              <Tile
                label={t("jobPage.tile.income")}
                amount={view.figures.income}
                commodity={view.currency}
                note={t("jobPage.tile.income.note")}
              />
              <Tile
                label={t("jobPage.tile.costs")}
                amount={view.figures.costs}
                commodity={view.currency}
                note={t("jobPage.tile.costs.note")}
              />
              <Tile
                label={t("jobPage.tile.margin")}
                amount={view.figures.margin}
                commodity={view.currency}
              />
              <CountTile
                label={t("jobPage.tile.waiting")}
                count={view.costsWaiting.length}
                note={t("jobPage.tile.waiting.note", { name: view.contact.name })}
              />
            </div>
            {view.figures.otherCurrencies > 0 && (
              <p className="field-hint">
                {t("jobs.otherCurrencies", { count: view.figures.otherCurrencies })}
              </p>
            )}

            <dl className="business-facts job-facts">
              <dt>{t("jobPage.status")}</dt>
              <dd>
                <ActiveStatus
                  active={view.open}
                  activeWords={t("jobs.status.open")}
                  inactiveWords={t("jobs.status.closed")}
                />
              </dd>
              {view.reference !== "" && (
                <>
                  <dt>{t("jobPage.reference")}</dt>
                  <dd>{view.reference}</dd>
                </>
              )}
              {view.rate !== "" && (
                <>
                  <dt>{t("jobPage.rate")}</dt>
                  <dd>{formatDecimal(view.rate, locale).text}</dd>
                </>
              )}
              {view.notes !== "" && (
                <>
                  <dt>{t("jobPage.notes")}</dt>
                  <dd className="job-notes">{view.notes}</dd>
                </>
              )}
            </dl>

            <section className="business-section" aria-labelledby="job-costs">
              <h2 id="job-costs">{t("jobPage.costs")}</h2>
              {view.costsWaiting.length === 0 ? (
                <p className="muted">{t("jobPage.costs.none")}</p>
              ) : (
                <>
                  <CostsTable costs={view.costsWaiting} currency={view.currency} />
                  {view.contact.customer && (
                    <p className="field-hint">
                      {t("jobPage.costs.hint", { name: view.contact.name })}
                    </p>
                  )}
                </>
              )}
            </section>

            <section className="business-section" aria-labelledby="job-documents">
              <h2 id="job-documents">{t("jobPage.documents")}</h2>
              {view.documents.length === 0 ? (
                <p className="muted">{t("jobPage.documents.none")}</p>
              ) : (
                <InvoiceTable
                  invoices={view.documents}
                  currency={view.currency}
                  caption={t("jobPage.documents")}
                />
              )}
            </section>
          </>
        )}
      </div>
      <JobDrawer
        draft={editing}
        onClose={() => setEditing(null)}
        onDone={announce}
        onDeleting={setGoing}
        onDeleted={(said) => {
          sayOnward(said);
          void navigate({ to: "/business/jobs" });
        }}
      />
    </main>
  );
}

/** Costs waiting to be charged on, each with the bill or voucher it is on. */
function CostsTable(props: {
  costs: readonly CostView[];
  /** What the figures over the table are in: a cost in any other currency says which. */
  currency: CommodityView;
}) {
  const t = useT();
  const locale = readerLocale();
  return (
    <TableScroll>
      <table className="table invoices-table">
        <caption className="sr-only">{t("jobPage.costs")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("costs.column.from")}</th>
            <th scope="col">{t("invoices.column.date")}</th>
            <th scope="col">{t("costs.column.description")}</th>
            <th scope="col" className="num">
              {t("costs.column.quantity")}
            </th>
            <th scope="col" className="num">
              {t("costs.column.cost")}
            </th>
          </tr>
        </thead>
        <tbody>
          {props.costs.map((cost) => (
            <tr key={cost.line} className="table-row-h">
              <td>
                <Link
                  to="/business/invoice/$id"
                  params={{ id: cost.bill.id }}
                  className="invoice-number"
                >
                  {cost.bill.number}
                </Link>
                <span className="muted costs-supplier">{cost.supplierName}</span>
              </td>
              <td className="invoice-date">{formatDate(cost.bill.date, locale)}</td>
              <td>{cost.description}</td>
              <td className="num">{withUnit(formatQuantity(cost.quantity, locale), cost.unit)}</td>
              <td className="num">
                <Figure
                  amount={cost.net}
                  commodity={cost.currency}
                  showCode={cost.currency.id !== props.currency.id}
                />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableScroll>
  );
}
