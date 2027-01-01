// Tax codes and the rates they add up, as they stand on a day. Codes come first, since a
// document's lines are taxed under them; the rates below say what each authority charges and
// where its tax is kept. Packs install a country's codes and rates; a file brings in rates.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import { WithPath } from "../../components/Words";
import type { TaxCodeView, TaxRateView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { describeError, type MessageId, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { BusinessDrawer } from "./BusinessDrawer";
import { BusinessHead, useBusiness } from "./BusinessHead";
import { ImportRatesDrawer } from "./ImportRatesDrawer";
import { SetUpCard } from "./parts";
import { BLANK_CODE, type CodeDraft, TaxCodeDrawer } from "./TaxCodeDrawer";
import { TaxPackDrawer } from "./TaxPackDrawer";
import { BLANK_RATE, type RateDraft, TaxRateDrawer } from "./TaxRateDrawer";

export interface TaxSearch {
  on?: string;
}

/** A whole day as a date box gives it and the address keeps it: year, month and day. */
const WHOLE_DAY = /^\d{4}-\d{2}-\d{2}$/;

export function readTaxSearch(search: Record<string, unknown>): TaxSearch {
  return typeof search.on === "string" && WHOLE_DAY.test(search.on) ? { on: search.on } : {};
}

const route = getRouteApi("/business/tax");

/** A percentage the engine gave, as the reader writes it, with its sign. */
export function percentText(t: ReturnType<typeof useT>, rate: string, locale: string): string {
  const figure = Number(rate);
  return t("tax.percent", {
    rate: Number.isFinite(figure)
      ? figure.toLocaleString(locale, { maximumFractionDigits: 10 })
      : rate,
  });
}

export function TaxScreen() {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const business = useBusiness();
  const on = search.on ?? "";
  // The day as it is being typed, whole, part typed or with a part cleared, kept with the day
  // the address held as it was typed. The address follows a whole day a moment later, and a
  // date box given back its old day in between forgets the digits typed so far, so the box
  // shows what is typed until the address moves on.
  const [typing, setTyping] = useState<{ from: string; day: string } | null>(null);
  const typed = typing !== null && typing.from === on ? typing.day : null;
  const tax = useQuery({
    queryKey: keys.taxCodes(on),
    queryFn: () => engine.taxCodes(on === "" ? {} : { on }),
    // The codes stay while another day's rates come, so the date being typed stays in place.
    placeholderData: (previous) => previous,
  });
  const [announcement, announce] = useAnnouncement();
  const [code, setCode] = useState<CodeDraft | null>(null);
  const [rate, setRate] = useState<RateDraft | null>(null);
  const [packing, setPacking] = useState(false);
  const [importing, setImporting] = useState(false);
  const [settingUp, setSettingUp] = useState(false);
  const view = tax.data;
  const setUp = business.data?.setUp;

  return (
    <main className="main">
      <div className="page business-page">
        <ProblemBanner />
        <BusinessHead />
        <p className="register-note" role="status">
          {announcement}
        </p>
        {setUp === false ? (
          <SetUpCard onSetUp={() => setSettingUp(true)} />
        ) : tax.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, tax.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <div className="control-strip">
              <div className="field">
                <label htmlFor="tax-on">{t("tax.on")}</label>
                <input
                  id="tax-on"
                  type="date"
                  value={typed ?? (on === "" ? view.on : on)}
                  onChange={(event) => {
                    const day = event.target.value;
                    setTyping({ from: on, day });
                    if (WHOLE_DAY.test(day)) {
                      navigate({ search: { on: day } });
                    }
                  }}
                  onBlur={() => {
                    // A day left part typed, or one no calendar has, goes back to the day the
                    // rates are shown on.
                    if (typed !== null && !WHOLE_DAY.test(typed)) {
                      setTyping(null);
                    }
                  }}
                />
              </div>
              <span className="grow" />
              <div className="strip-actions">
                <button type="button" className="btn" onClick={() => setImporting(true)}>
                  <Icon name="upload" />
                  {t("tax.import")}
                </button>
                <button type="button" className="btn" onClick={() => setRate({ rate: BLANK_RATE })}>
                  <Icon name="plus" />
                  {t("tax.addRate")}
                </button>
                <button type="button" className="btn" onClick={() => setCode({ code: BLANK_CODE })}>
                  <Icon name="plus" />
                  {t("tax.addCode")}
                </button>
                <button type="button" className="btn btn-primary" onClick={() => setPacking(true)}>
                  <Icon name="percent" />
                  {t("tax.addPack")}
                </button>
              </div>
            </div>
            {view.codes.length === 0 && view.rates.length === 0 ? (
              <div className="card pattern-blocks">
                <div className="empty">
                  <h2>{t("tax.empty.title")}</h2>
                  <p>{t("tax.empty.body")}</p>
                </div>
              </div>
            ) : (
              <>
                <h2 className="group-head">{t("tax.codes.title")}</h2>
                <TableScroll>
                  <table className="table">
                    <caption className="sr-only">{t("tax.codes.caption")}</caption>
                    <thead>
                      <tr>
                        <th scope="col">{t("tax.codes.column.code")}</th>
                        <th scope="col">{t("tax.codes.column.name")}</th>
                        <th scope="col">{t("tax.codes.column.rates")}</th>
                        <th scope="col" className="num">
                          {t("tax.codes.column.rate")}
                        </th>
                        <th scope="col">{t("tax.codes.column.category")}</th>
                        <th scope="col">
                          <span className="sr-only">{t("tax.codes.column.actions")}</span>
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {view.codes.map((one) => (
                        <CodeRow
                          key={one.id}
                          code={one}
                          locale={locale}
                          onEdit={() =>
                            setCode({ id: one.id, code: one.code, deletable: !one.inUse })
                          }
                        />
                      ))}
                    </tbody>
                  </table>
                </TableScroll>
                <h2 className="group-head">{t("tax.rates.title")}</h2>
                <TableScroll>
                  <table className="table">
                    <caption className="sr-only">{t("tax.rates.caption")}</caption>
                    <thead>
                      <tr>
                        <th scope="col">{t("tax.rates.column.code")}</th>
                        <th scope="col">{t("tax.rates.column.name")}</th>
                        <th scope="col" className="num">
                          {t("tax.rates.column.rate")}
                        </th>
                        <th scope="col">{t("tax.rates.column.since")}</th>
                        <th scope="col">{t("tax.rates.column.account")}</th>
                        <th scope="col">{t("tax.rates.column.usedBy")}</th>
                        <th scope="col">
                          <span className="sr-only">{t("tax.rates.column.actions")}</span>
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {view.rates.map((one) => (
                        <RateRow
                          key={one.id}
                          rate={one}
                          on={view.on}
                          locale={locale}
                          onEdit={() =>
                            setRate({
                              id: one.id,
                              rate: one.rate,
                              deletable: one.usedBy.length === 0,
                              fixed: one.fixed,
                            })
                          }
                        />
                      ))}
                    </tbody>
                  </table>
                </TableScroll>
              </>
            )}
          </>
        )}
      </div>
      <TaxCodeDrawer
        draft={code}
        rates={view?.rates ?? []}
        onClose={() => setCode(null)}
        onDone={announce}
      />
      <TaxRateDrawer draft={rate} onClose={() => setRate(null)} onDone={announce} />
      <TaxPackDrawer isOpen={packing} onClose={() => setPacking(false)} onDone={announce} />
      <ImportRatesDrawer isOpen={importing} onClose={() => setImporting(false)} onDone={announce} />
      <BusinessDrawer
        view={business.data ?? null}
        isOpen={settingUp}
        onClose={() => setSettingUp(false)}
        onDone={announce}
      />
    </main>
  );
}

/** Why there is no rate to show: none is given yet, which is to be put right; or the tax is a
 * fixed amount from GnuCash, which only past documents charge. */
function NoRate(props: { fixed: boolean }) {
  const t = useT();
  return props.fixed ? (
    <span className="status">
      <Icon name="history" size={18} />
      {t("tax.fixed")}
    </span>
  ) : (
    <span className="status status-warning">
      <Icon name="warning" size={18} />
      {t("tax.noRate")}
    </span>
  );
}

function CodeRow(props: { code: TaxCodeView; locale: string; onEdit: () => void }) {
  const t = useT();
  const { code } = props;
  return (
    <tr className="table-row-h">
      <td className="whole">
        <button type="button" className="link-button" onClick={props.onEdit}>
          {code.code.code}
        </button>
      </td>
      <td className="col-words">{code.code.name}</td>
      <td>
        {code.rates.length === 0
          ? t("tax.nothing")
          : code.rates.map((rate) => rate.code).join(" + ")}
      </td>
      <td className="num">
        {code.rate === null ? (
          <NoRate fixed={code.fixed} />
        ) : (
          percentText(t, code.rate, props.locale)
        )}
      </td>
      <td>{t(`taxCategory.${code.code.category || "none"}` as MessageId)}</td>
      <td>
        <div className="row-actions">
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("tax.code.edit", { code: code.code.code })}
            title={t("tax.code.edit", { code: code.code.code })}
            onClick={props.onEdit}
          >
            <Icon name="edit" />
          </button>
        </div>
      </td>
    </tr>
  );
}

function RateRow(props: { rate: TaxRateView; on: string; locale: string; onEdit: () => void }) {
  const t = useT();
  const { rate } = props;
  // The value in force on the day: the latest from on or before it.
  const since = rate.rate.values
    .filter((value) => value.from <= props.on)
    .map((value) => value.from)
    .sort()
    .pop();
  return (
    <tr className="table-row-h">
      <td className="whole">
        <button type="button" className="link-button" onClick={props.onEdit}>
          {rate.rate.code}
        </button>
      </td>
      <td className="col-words">{rate.rate.name}</td>
      <td className="num">
        {rate.today === null ? (
          <NoRate fixed={rate.fixed} />
        ) : (
          percentText(t, rate.today, props.locale)
        )}
      </td>
      <td>{since ? formatDate(since, props.locale) : ""}</td>
      <td>
        {rate.salesAccount ? (
          <WithPath text={rate.salesAccount.path} />
        ) : (
          <span className="muted">{t("tax.noAccount")}</span>
        )}
      </td>
      <td>{rate.usedBy.join(", ")}</td>
      <td>
        <div className="row-actions">
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("tax.rate.edit", { code: rate.rate.code })}
            title={t("tax.rate.edit", { code: rate.rate.code })}
            onClick={props.onEdit}
          >
            <Icon name="edit" />
          </button>
        </div>
      </td>
    </tr>
  );
}
