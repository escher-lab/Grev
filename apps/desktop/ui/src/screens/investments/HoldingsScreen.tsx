// The holdings on a day: what each account holds of each security, what it cost and is worth,
// what the financial year has made, and what needs looking at. Figures come first, as tiles;
// then the day and whether to show holdings sold; then the holdings, under the account each is
// in; then what needs attention. Every figure opens what lies behind it.

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { useEffect, useId, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon, type IconName } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import { Tile } from "../../components/Tile";
import type {
  CommodityView,
  InvestmentAttention,
  InvestmentGroup,
  InvestmentRow,
  InvestmentsView,
} from "../../engine";
import { formatAmount, formatDecimal, readerLocale } from "../../format/amount";
import { canonical, formatDate, today, toMinor } from "../../format/entry";
import { describeError, type Translate, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { InvestmentsHead, priceText } from "./InvestmentsHead";
import { SettingsDrawer } from "./SettingsDrawer";

/** What the Investments screen's address says: the day, and whether holdings sold show. */
export interface HoldingsSearch {
  asOf?: string;
  sold?: 1;
}

/** A whole day as a date box gives it and the address keeps it: year, month and day. */
const WHOLE_DAY = /^\d{4}-\d{2}-\d{2}$/;

export function readHoldingsSearch(search: Record<string, unknown>): HoldingsSearch {
  const read: HoldingsSearch = {};
  if (typeof search.asOf === "string" && WHOLE_DAY.test(search.asOf)) {
    read.asOf = search.asOf;
  }
  if (search.sold === 1 || search.sold === "1") {
    read.sold = 1;
  }
  return read;
}

const route = getRouteApi("/investments");

/** How many columns the holdings table has. */
const COLUMNS = 9;

export function HoldingsScreen() {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const ids = { asOf: useId(), sold: useId() };
  const asOf = search.asOf ?? today();
  // The day as it is being typed. The address follows it a moment later, and a date box
  // given back its old day in between forgets the digits typed so far, so the box shows this.
  const [typed, setTyped] = useState(asOf);
  useEffect(() => setTyped(asOf), [asOf]);
  const sold = search.sold === 1;
  const shown = useQuery({
    queryKey: keys.investments(asOf, sold),
    queryFn: () => engine.investments({ asOf, showSold: sold }),
    placeholderData: keepPreviousData,
  });
  const [announcement, announce] = useAnnouncement();
  const [settings, setSettings] = useState(false);
  const view = shown.data;

  return (
    <main className="main">
      <div className="page investments-page">
        <ProblemBanner />
        <InvestmentsHead
          actions={
            <button type="button" className="btn" onClick={() => setSettings(true)}>
              <Icon name="settings" />
              {t("investments.settings")}
            </button>
          }
        />
        <p className="register-note" role="status">
          {announcement}
        </p>

        {shown.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, shown.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <Tiles t={t} view={view} locale={locale} />
            <div className="control-strip holdings-strip">
              <label className="report-control" htmlFor={ids.asOf}>
                <span className="label">{t("holdings.asOf")}</span>
                <input
                  id={ids.asOf}
                  type="date"
                  className="report-date"
                  value={typed}
                  onChange={(event) => {
                    const day = event.target.value;
                    setTyped(day);
                    if (WHOLE_DAY.test(day)) {
                      navigate({
                        search: (current) => ({
                          ...current,
                          asOf: day === today() ? undefined : day,
                        }),
                      });
                    }
                  }}
                  onBlur={() => {
                    // A day left part typed, or one no calendar has, goes back to the day
                    // the figures are for.
                    if (!WHOLE_DAY.test(typed)) {
                      setTyped(asOf);
                    }
                  }}
                />
              </label>
              <label className="holdings-sold" htmlFor={ids.sold}>
                <input
                  id={ids.sold}
                  type="checkbox"
                  checked={sold}
                  onChange={(event) =>
                    navigate({
                      search: (current) => ({
                        ...current,
                        sold: event.target.checked ? 1 : undefined,
                      }),
                    })
                  }
                />
                {t("holdings.sold")}
              </label>
            </div>
            {view.groups.length === 0 ? (
              <div className="card pattern-blocks">
                <div className="empty">
                  <h2>{t("holdings.empty.title")}</h2>
                  <p>{t("holdings.empty.body")}</p>
                </div>
              </div>
            ) : (
              <HoldingsTable t={t} view={view} locale={locale} />
            )}
            {view.leftOut.length > 0 && (
              <ul className="report-notes">
                {view.leftOut.map((left) => (
                  <li key={left.commodity.code}>
                    <Icon name="warning" size={18} />
                    {t("holdings.leftOut", { count: left.accounts, code: left.commodity.code })}
                  </li>
                ))}
              </ul>
            )}
            <Attention t={t} view={view} locale={locale} />
          </>
        )}
      </div>
      <SettingsDrawer isOpen={settings} onClose={() => setSettings(false)} onDone={announce} />
    </main>
  );
}

/** A percentage as the reader writes figures: below nought in brackets, read as minus. */
export function Percent(props: { figure: string }) {
  const t = useT();
  const shown = formatDecimal(props.figure, readerLocale());
  const text = t("percent", { figure: shown.magnitude });
  if (!shown.negative) {
    return <>{text}</>;
  }
  return (
    <span className="neg">
      <span aria-hidden="true">({text})</span>
      <span className="sr-only">{t("amount.negative", { amount: text })}</span>
    </span>
  );
}

/** A percentage in words, for a sentence: below nought in brackets. */
export function percentText(t: Translate, figure: string, locale: string): string {
  const shown = formatDecimal(figure, locale);
  const text = t("percent", { figure: shown.magnitude });
  return shown.negative ? `(${text})` : text;
}

function Tiles(props: { t: Translate; view: InvestmentsView; locale: string }) {
  const { t, view, locale } = props;
  const tiles = view.tiles;
  const currency = view.currency;
  return (
    <div className="tiles tiles-fit holdings-tiles">
      <Tile
        label={t("holdings.tile.value")}
        amount={tiles.value}
        commodity={currency}
        note={changeWords(t, tiles.value, tiles.valueBefore, view.yearBegan, currency, locale)}
      />
      <Tile
        label={t("holdings.tile.cost")}
        amount={tiles.cost}
        commodity={currency}
        note={t("holdings.tile.cost.note")}
      />
      <Tile
        label={t("holdings.tile.unrealized")}
        amount={tiles.unrealized}
        commodity={currency}
        note={t("holdings.tile.unrealized.note")}
      />
      <Tile
        label={t("holdings.tile.realized")}
        amount={tiles.realized}
        commodity={currency}
        note={t("holdings.tile.realized.note")}
      />
      <Tile
        label={t("holdings.tile.income")}
        amount={tiles.income}
        commodity={currency}
        note={t("holdings.tile.income.note")}
      />
      <div className="tile">
        <span className="label">{t("holdings.tile.return")}</span>
        <span className="value">
          {tiles.timeWeighted ? <Percent figure={tiles.timeWeighted} /> : "–"}
        </span>
        <span className="sub">
          {tiles.moneyWeighted
            ? t("holdings.tile.return.own", {
                figure: percentText(t, tiles.moneyWeighted, locale),
              })
            : t("holdings.tile.return.none")}
        </span>
      </div>
    </div>
  );
}

/** How the value has moved since the financial year began, in words that carry the sign. */
function changeWords(
  t: Translate,
  value: string,
  before: string,
  yearBegan: string,
  currency: CommodityView,
  locale: string,
): string {
  const now = toMinor(value, currency.scale) ?? 0n;
  const then = toMinor(before, currency.scale) ?? 0n;
  const date = formatDate(yearBegan, locale);
  if (now === then) {
    return t("holdings.tile.value.same", { date });
  }
  const change = now > then ? now - then : then - now;
  const amount = formatAmount(canonical(change, currency.scale), currency, { locale }).text;
  return t(now > then ? "holdings.tile.value.up" : "holdings.tile.value.down", { amount, date });
}

function HoldingsTable(props: { t: Translate; view: InvestmentsView; locale: string }) {
  const { t, view } = props;
  return (
    <TableScroll>
      <table className="table holdings-table">
        <caption className="sr-only">{t("holdings.caption")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("holdings.column.security")}</th>
            <th scope="col">{t("holdings.column.account")}</th>
            <th scope="col" className="num">
              {t("holdings.column.shares")}
            </th>
            <th scope="col" className="num">
              {t("holdings.column.price")}
            </th>
            <th scope="col" className="num">
              {t("holdings.column.value")}
            </th>
            <th scope="col" className="num">
              {t("holdings.column.cost")}
            </th>
            <th scope="col" className="num">
              {t("holdings.column.gain")}
            </th>
            <th scope="col" className="num">
              {t("holdings.column.gainPercent")}
            </th>
            <th scope="col" className="num">
              {t("holdings.column.share")}
            </th>
          </tr>
        </thead>
        {view.groups.map((group) => (
          <Group
            key={group.account?.id ?? "top"}
            t={t}
            group={group}
            view={view}
            locale={props.locale}
          />
        ))}
        <tbody>
          <tr className="total">
            <th scope="row" colSpan={4} className="holding-name holdings-sum holdings-grand">
              {t("holdings.total")}
            </th>
            <td className="num holdings-sum holdings-grand">
              <Figure amount={view.total.value} commodity={view.currency} />
            </td>
            <td className="num holdings-sum holdings-grand">
              <Figure amount={view.total.cost} commodity={view.currency} />
            </td>
            <td className="num holdings-sum holdings-grand">
              <Figure amount={view.total.gain} commodity={view.currency} />
            </td>
            <td className="num holdings-sum holdings-grand">
              {view.total.gainPercent && <Percent figure={view.total.gainPercent} />}
            </td>
            <td className="holdings-sum holdings-grand" />
          </tr>
        </tbody>
      </table>
    </TableScroll>
  );
}

function Group(props: {
  t: Translate;
  group: InvestmentGroup;
  view: InvestmentsView;
  locale: string;
}) {
  const { t, group, view } = props;
  return (
    <tbody>
      <tr className="holdings-section">
        <th scope="rowgroup" colSpan={COLUMNS}>
          {group.account?.path ?? t("holdings.top")}
        </th>
      </tr>
      {group.cash && (
        <tr>
          <th scope="row" colSpan={4} className="holding-name">
            {t("holdings.cash")}
          </th>
          <td className="num">
            <Figure amount={group.cash} commodity={view.currency} />
          </td>
          <td colSpan={COLUMNS - 5} />
        </tr>
      )}
      {group.rows.map((row) => (
        <Holding key={row.account.id} t={t} row={row} view={view} locale={props.locale} />
      ))}
      {group.value && group.cost && group.gain && (
        <tr className="total">
          <th scope="row" colSpan={4} className="holding-name holdings-sum">
            {t("holdings.groupTotal")}
          </th>
          <td className="num holdings-sum">
            <Figure amount={group.value} commodity={view.currency} />
          </td>
          <td className="num holdings-sum">
            <Figure amount={group.cost} commodity={view.currency} />
          </td>
          <td className="num holdings-sum">
            <Figure amount={group.gain} commodity={view.currency} />
          </td>
          <td colSpan={2} className="holdings-sum" />
        </tr>
      )}
    </tbody>
  );
}

function Holding(props: {
  t: Translate;
  row: InvestmentRow;
  view: InvestmentsView;
  locale: string;
}) {
  const { t, row, view, locale } = props;
  const currency = row.currency;
  // A figure in another currency than the totals says which.
  const foreign = currency !== null && currency.id !== view.currency.id;
  const money = (amount: string | null) =>
    amount !== null && currency ? (
      <Figure amount={amount} commodity={currency} showCode={foreign} />
    ) : null;
  const name = row.account.path.split(":").pop() ?? row.account.path;
  return (
    <tr>
      <th scope="row" className="holding-name col-words">
        <Link to="/investments/security/$security" params={{ security: row.security.id }}>
          {row.security.name}
        </Link>
        <span className="muted"> {row.security.code}</span>
      </th>
      <td>
        <Link
          to="/account/$accountId"
          params={{ accountId: row.account.id }}
          aria-label={row.account.path}
        >
          {name}
        </Link>
      </td>
      <td className="num">
        <Figure amount={row.shares} commodity={row.security} />
      </td>
      <td className="num holdings-price">
        {row.price && (
          <>
            <span className="holdings-price-line">
              {priceText(row.price.price, locale)}
              {row.price.currency.id !== view.currency.id ? ` ${row.price.currency.code}` : ""}
            </span>
            <span className="holdings-price-line muted">{formatDate(row.price.date, locale)}</span>
          </>
        )}
        {row.priceStatus === "missing" && (
          <span className="status status-negative">
            <Icon name="error" size={18} />
            {t("holdings.price.missing")}
          </span>
        )}
        {row.priceStatus === "old" && (
          <span className="status status-warning">
            <Icon name="warning" size={18} />
            {t("holdings.price.old")}
          </span>
        )}
      </td>
      <td className="num">{money(row.value)}</td>
      <td className="num">{money(row.cost)}</td>
      <td className="num">{money(row.gain)}</td>
      <td className="num">{row.gainPercent && <Percent figure={row.gainPercent} />}</td>
      <td className="num">{row.share && <Percent figure={row.share} />}</td>
    </tr>
  );
}

const ATTENTION_ICONS: Record<string, IconName> = {
  "price.missing": "error",
  "price.old": "warning",
  "lots.short": "warning",
  "tax.wash_sale": "warning",
  "gains.differ": "question",
};

/** What needs looking at, each with an icon, words and a way there. */
function Attention(props: { t: Translate; view: InvestmentsView; locale: string }) {
  const { t, view, locale } = props;
  return (
    <section className="attention holdings-attention" aria-labelledby="holdings-attention">
      <h2 id="holdings-attention">{t("holdings.attention.title")}</h2>
      {view.attention.length === 0 ? (
        <p className="attention-none">
          <span className="status status-positive">
            <Icon name="checkCircle" />
            {t("holdings.attention.none")}
          </span>
        </p>
      ) : (
        <ul className="attention-list">
          {view.attention.map((item, at) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: the list is worked out afresh each time.
            <li key={at}>
              <Icon name={ATTENTION_ICONS[item.code] ?? "warning"} />
              <AttentionLink t={t} item={item} locale={locale} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function AttentionLink(props: { t: Translate; item: InvestmentAttention; locale: string }) {
  const { t, item, locale } = props;
  const security = item.security?.code ?? "";
  const account = item.account?.path ?? "";
  const date = item.date ? formatDate(item.date, locale) : "";
  const money = (amount: string | null) =>
    amount !== null && item.currency ? formatAmount(amount, item.currency, { locale }).text : "";
  let words: string;
  switch (item.code) {
    case "price.missing":
      words = t("holdings.attention.price.missing", { security, account });
      break;
    case "price.old":
      words = t("holdings.attention.price.old", { security, date });
      break;
    case "lots.short":
      words = t("holdings.attention.lots.short", { account, date });
      break;
    case "tax.wash_sale":
      words = t("holdings.attention.tax.wash_sale", { count: item.count, security });
      break;
    case "gains.differ":
      words = t("holdings.attention.gains.differ", {
        security,
        date,
        posted: money(item.posted),
        worked: money(item.worked),
      });
      break;
    default:
      words = item.code;
  }
  if (item.code === "lots.short" && item.account) {
    return (
      <Link to="/account/$accountId" params={{ accountId: item.account.id }}>
        {words}
      </Link>
    );
  }
  if (item.security) {
    return (
      <Link to="/investments/security/$security" params={{ security: item.security.id }}>
        {words}
      </Link>
    );
  }
  return <span>{words}</span>;
}
