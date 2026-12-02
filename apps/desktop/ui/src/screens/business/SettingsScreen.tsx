// How the business works: its own details and the accounts that hold what is owed to it and
// by it, its terms of payment, each with what it means for a document dated today, and the
// series its numbers come from, each with the next number it would give.

import { useQuery } from "@tanstack/react-query";
import { Fragment, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { BusinessView, SeriesView, TermsView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { type MessageId, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { addressLines } from "./AddressFields";
import { BusinessDrawer } from "./BusinessDrawer";
import { BusinessHead, useBusiness } from "./BusinessHead";
import { ActiveStatus, SetUpCard } from "./parts";
import { BLANK_SERIES, type SeriesDraft, SeriesDrawer } from "./SeriesDrawer";
import { BLANK_TERMS, type TermsDraft, TermsDrawer } from "./TermsDrawer";

export function SettingsScreen() {
  const engine = useEngine();
  const t = useT();
  const business = useBusiness();
  const terms = useQuery({ queryKey: keys.terms, queryFn: () => engine.terms() });
  const series = useQuery({ queryKey: keys.series, queryFn: () => engine.series() });
  const [announcement, announce] = useAnnouncement();
  const [settingUp, setSettingUp] = useState(false);
  const [editingTerms, setEditingTerms] = useState<TermsDraft | null>(null);
  const [editingSeries, setEditingSeries] = useState<SeriesDraft | null>(null);
  const view = business.data;

  return (
    <main className="main">
      <div className="page business-page">
        <ProblemBanner />
        <BusinessHead />
        <p className="register-note" role="status">
          {announcement}
        </p>
        {!view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : !view.setUp ? (
          <SetUpCard onSetUp={() => setSettingUp(true)} />
        ) : (
          <>
            <Details view={view} onChange={() => setSettingUp(true)} />
            <TermsTable
              terms={terms.data?.terms ?? []}
              defaultTerms={terms.data?.defaultTerms ?? null}
              onAdd={() => setEditingTerms({ terms: BLANK_TERMS })}
              onEdit={(one) =>
                setEditingTerms({ id: one.id, terms: one.terms, deletable: !one.inUse })
              }
            />
            <SeriesTable
              series={series.data?.series ?? []}
              onAdd={() => setEditingSeries({ series: BLANK_SERIES })}
              onEdit={(one) => setEditingSeries({ id: one.id, series: one.series })}
            />
          </>
        )}
      </div>
      <BusinessDrawer
        view={view ?? null}
        isOpen={settingUp}
        onClose={() => setSettingUp(false)}
        onDone={announce}
      />
      <TermsDrawer draft={editingTerms} onClose={() => setEditingTerms(null)} onDone={announce} />
      <SeriesDrawer
        draft={editingSeries}
        onClose={() => setEditingSeries(null)}
        onDone={announce}
      />
    </main>
  );
}

function Details(props: { view: BusinessView; onChange: () => void }) {
  const t = useT();
  const details = props.view.details;
  const paths = (accounts: BusinessView["receivable"]) =>
    accounts.length === 0 ? (
      <span className="muted">{t("businessSettings.noAccount")}</span>
    ) : (
      accounts.map((account) => account.path).join(", ")
    );
  // Everything given, in the order the drawer asks for it; what was left empty is left out.
  const given: [MessageId, string][] = [
    ["businessDetails.contact", details.contact],
    ["businessDetails.email", details.email],
    ["businessDetails.phone", details.phone],
    ["businessDetails.website", details.website],
    ["businessDetails.vatId", details.vatId],
    ["businessDetails.taxNumber", details.taxNumber],
    ["businessDetails.registration", details.registration],
    ["businessDetails.salesTaxPermit", details.salesTaxPermit],
    ["businessSettings.vat", details.smallBusiness ? t("businessDetails.smallBusiness") : ""],
    ["businessDetails.iban", details.iban],
    ["businessDetails.bic", details.bic],
    ["businessSettings.paymentWords", details.paymentWords],
  ];
  return (
    <section className="business-section" aria-labelledby="business-details">
      <div className="group-head business-group-head">
        <h2 id="business-details">{t("businessSettings.details")}</h2>
        <button type="button" className="btn" onClick={props.onChange}>
          <Icon name="edit" />
          {t("businessSettings.change")}
        </button>
      </div>
      <div className="card business-details">
        <p className="business-name">{details.name}</p>
        {addressLines(details.address).map((line) => (
          <p key={line}>{line}</p>
        ))}
        <dl className="business-facts">
          {given
            .filter(([, value]) => value.trim() !== "")
            .map(([label, value]) => (
              <Fragment key={label}>
                <dt>{t(label)}</dt>
                <dd className="business-fact">{value}</dd>
              </Fragment>
            ))}
          <dt>{t("businessDetails.language")}</dt>
          <dd>{t(details.language === "de" ? "language.de" : "language.en")}</dd>
          <dt>{t("businessSettings.receivable")}</dt>
          <dd>{paths(props.view.receivable)}</dd>
          <dt>{t("businessSettings.payable")}</dt>
          <dd>{paths(props.view.payable)}</dd>
        </dl>
      </div>
    </section>
  );
}

function TermsTable(props: {
  terms: TermsView[];
  defaultTerms: string | null;
  onAdd: () => void;
  onEdit: (terms: TermsView) => void;
}) {
  const t = useT();
  const locale = readerLocale();
  return (
    <section className="business-section" aria-labelledby="business-terms">
      <div className="group-head business-group-head">
        <h2 id="business-terms">{t("businessSettings.terms")}</h2>
        <button type="button" className="btn" onClick={props.onAdd}>
          <Icon name="plus" />
          {t("businessSettings.terms.add")}
        </button>
      </div>
      {props.terms.length === 0 ? (
        <p>{t("businessSettings.terms.empty")}</p>
      ) : (
        <div className="table-scroll">
          <table className="table">
            <caption className="sr-only">{t("businessSettings.terms.caption")}</caption>
            <thead>
              <tr>
                <th scope="col">{t("businessSettings.terms.column.name")}</th>
                <th scope="col">{t("businessSettings.terms.column.means")}</th>
                <th scope="col">{t("contacts.column.status")}</th>
                <th scope="col">
                  <span className="sr-only">{t("businessSettings.terms.column.actions")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {props.terms.map((one) => (
                <tr key={one.id} className="table-row-h">
                  <td>
                    <button type="button" className="link-button" onClick={() => props.onEdit(one)}>
                      {one.terms.name}
                    </button>
                    {one.id === props.defaultTerms && (
                      <span className="muted"> · {t("businessSettings.terms.default")}</span>
                    )}
                  </td>
                  <td>
                    {t("businessSettings.terms.means", {
                      date: formatDate(one.exampleDate, locale),
                      due: formatDate(one.exampleDue, locale),
                    })}
                    {one.exampleDiscount !== null && (
                      <>
                        {"; "}
                        {t("businessSettings.terms.discount", {
                          discount: one.terms.discount,
                          date: formatDate(one.exampleDiscount, locale),
                        })}
                      </>
                    )}
                  </td>
                  <td>
                    <ActiveStatus
                      active={one.terms.active}
                      activeWords={t("business.status.active")}
                      inactiveWords={t("business.status.inactive")}
                    />
                  </td>
                  <td>
                    <div className="row-actions">
                      <button
                        type="button"
                        className="btn btn-icon"
                        aria-label={t("businessSettings.terms.edit", { name: one.terms.name })}
                        title={t("businessSettings.terms.edit", { name: one.terms.name })}
                        onClick={() => props.onEdit(one)}
                      >
                        <Icon name="edit" />
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

function SeriesTable(props: {
  series: SeriesView[];
  onAdd: () => void;
  onEdit: (series: SeriesView) => void;
}) {
  const t = useT();
  return (
    <section className="business-section" aria-labelledby="business-series">
      <div className="group-head business-group-head">
        <h2 id="business-series">{t("businessSettings.series")}</h2>
        <button type="button" className="btn" onClick={props.onAdd}>
          <Icon name="plus" />
          {t("businessSettings.series.add")}
        </button>
      </div>
      <div className="table-scroll">
        <table className="table">
          <caption className="sr-only">{t("businessSettings.series.caption")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("businessSettings.series.column.kind")}</th>
              <th scope="col">{t("businessSettings.series.column.name")}</th>
              <th scope="col">{t("businessSettings.series.column.pattern")}</th>
              <th scope="col">{t("businessSettings.series.column.next")}</th>
              <th scope="col">{t("businessSettings.series.column.status")}</th>
              <th scope="col">
                <span className="sr-only">{t("businessSettings.series.column.actions")}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {props.series.map((one) => (
              <tr key={one.id} className="table-row-h">
                <td>{t(`seriesKind.${one.series.kind}` as MessageId)}</td>
                <td>
                  <button type="button" className="link-button" onClick={() => props.onEdit(one)}>
                    {one.series.name}
                  </button>
                </td>
                <td>
                  <code>{one.series.pattern}</code>
                </td>
                <td>{one.next}</td>
                <td>
                  <ActiveStatus
                    active={one.series.active}
                    activeWords={t("businessSettings.series.active")}
                    inactiveWords={t("businessSettings.series.closed")}
                  />
                </td>
                <td>
                  <div className="row-actions">
                    <button
                      type="button"
                      className="btn btn-icon"
                      aria-label={t("businessSettings.series.edit", { name: one.series.name })}
                      title={t("businessSettings.series.edit", { name: one.series.name })}
                      onClick={() => props.onEdit(one)}
                    >
                      <Icon name="edit" />
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}
