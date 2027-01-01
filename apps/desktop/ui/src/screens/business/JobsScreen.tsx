// Jobs: the work done for a customer, or by a supplier, each with what it earned less what it
// cost. Figures first, as tiles: how many jobs are open, and how many costs wait to be charged
// on. One control strip finds jobs by their words and shows closed ones too; the table lists
// them, and each opens on its own page.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { CommodityView, JobSummary } from "../../engine";
import { describeError, useT } from "../../i18n";
import { CountTile, useAnnouncement } from "../inbox/InboxFrame";
import { BusinessDrawer } from "./BusinessDrawer";
import { BusinessHead, useBusiness } from "./BusinessHead";
import { blankJob, type JobDraft, JobDrawer } from "./JobDrawer";
import { ActiveStatus, SetUpCard } from "./parts";

export interface JobsSearch {
  q?: string;
  closed?: 1;
}

export function readJobsSearch(search: Record<string, unknown>): JobsSearch {
  const read: JobsSearch = {};
  if (typeof search.q === "string" && search.q.trim() !== "") {
    read.q = search.q;
  }
  if (search.closed === 1 || search.closed === "1") {
    read.closed = 1;
  }
  return read;
}

const route = getRouteApi("/business/jobs");

export function JobsScreen() {
  const engine = useEngine();
  const t = useT();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const go = useNavigate();
  const business = useBusiness();
  const closed = search.closed === 1;
  const words = search.q ?? "";
  const jobs = useQuery({
    queryKey: keys.jobs("", closed, words),
    queryFn: () => engine.jobs({ closed, search: words }),
    // The list stays while another search's answer comes, so the search box is never taken
    // away from under the person typing in it.
    placeholderData: (previous) => previous,
  });
  const [announcement, announce] = useAnnouncement();
  const [editing, setEditing] = useState<JobDraft | null>(null);
  const [settingUp, setSettingUp] = useState(false);
  const view = jobs.data;
  const setUp = business.data?.setUp;
  return (
    <main className="main">
      <div className="page business-page">
        <ProblemBanner />
        <BusinessHead
          actions={
            setUp ? (
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => setEditing(blankJob())}
              >
                <Icon name="plus" />
                {t("jobs.new")}
              </button>
            ) : undefined
          }
        />
        <p className="register-note" role="status">
          {announcement}
        </p>
        {setUp === false ? (
          <SetUpCard onSetUp={() => setSettingUp(true)} />
        ) : jobs.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, jobs.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <div className="tiles tiles-fit">
              <CountTile
                label={t("jobs.tile.open")}
                count={view.tiles.open}
                note={t("jobs.tile.open.note")}
              />
              <CountTile
                label={t("jobs.tile.waiting")}
                count={view.tiles.costsWaiting}
                note={
                  view.tiles.costsWithoutJob === 0
                    ? t("jobs.tile.waiting.note")
                    : t("jobs.tile.waiting.noJob", { count: view.tiles.costsWithoutJob })
                }
              />
            </div>
            <div className="control-strip">
              <div className="field jobs-search">
                <label htmlFor="jobs-search">{t("jobs.search")}</label>
                <input
                  id="jobs-search"
                  type="search"
                  autoComplete="off"
                  spellCheck={false}
                  value={words}
                  onChange={(event) =>
                    navigate({
                      search: (current) => ({
                        ...current,
                        q: event.target.value === "" ? undefined : event.target.value,
                      }),
                      replace: true,
                    })
                  }
                />
              </div>
              <label className="check">
                <input
                  type="checkbox"
                  checked={closed}
                  onChange={(event) =>
                    navigate({
                      search: (current) => ({
                        ...current,
                        closed: event.target.checked ? 1 : undefined,
                      }),
                    })
                  }
                />
                <span>{t("jobs.closed")}</span>
              </label>
            </div>
            {view.jobs.length === 0 ? (
              view.tiles.open + view.tiles.closed === 0 ? (
                <div className="card pattern-blocks">
                  <div className="empty">
                    <h2>{t("jobs.empty.title")}</h2>
                    <p>{t("jobs.empty.body")}</p>
                    <button
                      type="button"
                      className="btn btn-primary"
                      onClick={() => setEditing(blankJob())}
                    >
                      <Icon name="plus" />
                      {t("jobs.new")}
                    </button>
                  </div>
                </div>
              ) : (
                <p>
                  {t(
                    closed
                      ? "jobs.none"
                      : words === "" && view.tiles.open === 0
                        ? "jobs.allClosed"
                        : "jobs.none.open",
                  )}
                </p>
              )
            ) : (
              <JobsTable jobs={view.jobs} currency={view.currency} />
            )}
          </>
        )}
      </div>
      <JobDrawer
        draft={editing}
        onClose={() => setEditing(null)}
        onDone={(text, id) => {
          announce(text);
          // A new job opens on its own page.
          if (editing && editing.id === undefined) {
            void go({ to: "/business/job/$id", params: { id } });
          }
        }}
      />
      <BusinessDrawer
        view={business.data ?? null}
        isOpen={settingUp}
        onClose={() => setSettingUp(false)}
        onDone={announce}
      />
    </main>
  );
}

/** Jobs, each opening on its own page, with what it earned less what it cost. */
export function JobsTable(props: {
  jobs: readonly JobSummary[];
  currency: CommodityView;
  /** Leave out the column of who each is for, where every one is for the same contact. */
  oneContact?: boolean;
}) {
  const t = useT();
  return (
    <TableScroll>
      <table className="table jobs-table">
        <caption className="sr-only">{t("jobs.caption")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("jobs.column.number")}</th>
            <th scope="col">{t("jobs.column.name")}</th>
            {!props.oneContact && <th scope="col">{t("jobs.column.contact")}</th>}
            <th scope="col">{t("jobs.column.reference")}</th>
            <th scope="col" className="num">
              {t("jobs.column.income")}
            </th>
            <th scope="col" className="num">
              {t("jobs.column.costs")}
            </th>
            <th scope="col" className="num">
              {t("jobs.column.margin")}
            </th>
            <th scope="col" className="num">
              {t("jobs.column.waiting")}
            </th>
            <th scope="col">{t("jobs.column.status")}</th>
          </tr>
        </thead>
        <tbody>
          {props.jobs.map((job) => (
            <tr key={job.id} className="table-row-h">
              <td>
                <Link to="/business/job/$id" params={{ id: job.id }} className="invoice-number">
                  {job.number === "" ? job.name : job.number}
                </Link>
              </td>
              <td>
                {job.name}
                {job.figures.otherCurrencies > 0 && (
                  <span className="job-left-out">
                    {t("jobs.otherCurrencies", { count: job.figures.otherCurrencies })}
                  </span>
                )}
              </td>
              {!props.oneContact && (
                <td className="col-words">
                  <Link to="/business/contact/$id" params={{ id: job.contact }}>
                    {job.contactName}
                  </Link>
                </td>
              )}
              <td>{job.reference}</td>
              <td className="num">
                <Figure amount={job.figures.income} commodity={props.currency} />
              </td>
              <td className="num">
                <Figure amount={job.figures.costs} commodity={props.currency} />
              </td>
              <td className="num">
                <Figure amount={job.figures.margin} commodity={props.currency} />
              </td>
              <td className="num">{job.costsWaiting === 0 ? "" : job.costsWaiting}</td>
              <td>
                <ActiveStatus
                  active={job.open}
                  activeWords={t("jobs.status.open")}
                  inactiveWords={t("jobs.status.closed")}
                />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </TableScroll>
  );
}
