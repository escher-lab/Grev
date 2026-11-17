// The chart of accounts: the book's headline figures, then every account with what it
// holds. The reader chooses a kind of account in the sidebar and can search by name.
// Both choices live in the address, so the view survives a reload and can be returned to.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi } from "@tanstack/react-router";
import { type CSSProperties, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { AccountKind, AccountView, CommodityView } from "../../engine";
import { formatAmount, readerLocale } from "../../format/amount";
import { describeError, type MessageId, useT } from "../../i18n";
import { ACCOUNT_KINDS, countByKind, visibleAccounts } from "./tree";

const route = getRouteApi("/");

const KIND_NAMES: Record<AccountKind, MessageId> = {
  asset: "accounts.kind.asset",
  liability: "accounts.kind.liability",
  equity: "accounts.kind.equity",
  income: "accounts.kind.income",
  expense: "accounts.kind.expense",
};

export function AccountsScreen() {
  const engine = useEngine();
  const t = useT();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(() => new Set());

  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const book = useQuery({ queryKey: keys.bookInfo, queryFn: () => engine.book() });

  if (accounts.isPending) {
    return (
      <main className="main" aria-busy="true">
        <p className="sr-only" role="status">
          {t("app.loading")}
        </p>
      </main>
    );
  }
  if (accounts.isError) {
    return (
      <main className="main">
        <div className="page">
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, accounts.error)}</span>
          </div>
        </div>
      </main>
    );
  }

  const view = accounts.data;
  const base = view.baseCurrency;
  const counts = countByKind(view.accounts);
  const countOfAll = ACCOUNT_KINDS.reduce((sum, kind) => sum + counts[kind], 0);
  const rows = visibleAccounts(view.accounts, { kind: search.kind, query: search.q, collapsed });
  const searching = Boolean(search.q);

  function chooseKind(kind: AccountKind | undefined) {
    void navigate({
      search: (previous) => {
        const next = { ...previous };
        if (kind) {
          next.kind = kind;
        } else {
          delete next.kind;
        }
        return next;
      },
    });
  }

  function setQuery(query: string) {
    void navigate({
      // Typing replaces the address rather than adding to history: Back should leave
      // the screen, not undo the search one letter at a time.
      replace: true,
      search: (previous) => {
        const next = { ...previous };
        if (query) {
          next.q = query;
        } else {
          delete next.q;
        }
        return next;
      },
    });
  }

  function toggle(id: string) {
    setCollapsed((current) => {
      const next = new Set(current);
      if (!next.delete(id)) {
        next.add(id);
      }
      return next;
    });
  }

  return (
    <>
      <aside className="sidebar">
        <div className="sidebar-head">
          <h2>{t("accounts.title")}</h2>
          {book.data && (
            <p>{t("accounts.subtitle", { book: book.data.name, currency: base.code })}</p>
          )}
        </div>
        <nav aria-label={t("accounts.sidebar.label")}>
          <KindChoice
            label={t("accounts.filter.all")}
            count={countOfAll}
            chosen={search.kind === undefined}
            onChoose={() => chooseKind(undefined)}
          />
          {ACCOUNT_KINDS.map((kind) => (
            <KindChoice
              key={kind}
              label={t(KIND_NAMES[kind])}
              count={counts[kind]}
              chosen={search.kind === kind}
              onChoose={() => chooseKind(kind)}
            />
          ))}
        </nav>
      </aside>

      <main className="main">
        <div className="page">
          <ProblemBanner />

          <div className="page-head">
            <div>
              <h1>{search.kind ? t(KIND_NAMES[search.kind]) : t("accounts.filter.all")}</h1>
              <p>
                {t("accounts.count", {
                  count: search.kind ? counts[search.kind] : countOfAll,
                })}
              </p>
            </div>
          </div>

          <div className="tiles tiles-fit">
            <Tile
              label={t("accounts.tile.netWorth")}
              amount={view.totals.netWorth}
              currency={base}
              note={t("accounts.tile.netWorth.sub")}
            />
            <Tile
              label={t("accounts.tile.assets")}
              amount={view.totals.assets}
              currency={base}
              note={t("accounts.count", { count: counts.asset })}
            />
            <Tile
              label={t("accounts.tile.liabilities")}
              amount={view.totals.liabilities}
              currency={base}
              note={t("accounts.count", { count: counts.liability })}
            />
          </div>

          {view.totals.accountsLeftOut > 0 && (
            <div className="banner banner-warning">
              <Icon name="warning" />
              <span>{t("accounts.leftOut", { count: view.totals.accountsLeftOut })}</span>
            </div>
          )}

          <div className="control-strip">
            <input
              type="search"
              className="accounts-search"
              aria-label={t("accounts.search.label")}
              placeholder={t("accounts.search.placeholder")}
              value={search.q ?? ""}
              onChange={(event) => setQuery(event.target.value)}
            />
          </div>

          {rows.length > 0 ? (
            <table className="table accounts-table">
              <caption className="sr-only">{t("accounts.table.caption")}</caption>
              <thead>
                <tr>
                  <th scope="col">{t("accounts.column.account")}</th>
                  <th scope="col" className="num">
                    {t("accounts.column.balance")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((account) => (
                  <AccountRow
                    key={account.id}
                    account={account}
                    base={base}
                    folded={collapsed.has(account.id)}
                    // While searching, every match is shown, so there is nothing to fold.
                    canFold={!searching}
                    onToggle={() => toggle(account.id)}
                  />
                ))}
              </tbody>
            </table>
          ) : searching ? (
            <div className="card">
              <div className="empty">
                <h3>{t("accounts.noMatch.title")}</h3>
                <p>{t("accounts.noMatch.body")}</p>
                <button type="button" className="btn" onClick={() => setQuery("")}>
                  {t("accounts.noMatch.clear")}
                </button>
              </div>
            </div>
          ) : (
            <div className="card pattern-blocks">
              <div className="empty">
                <h3>{t("accounts.empty.title")}</h3>
                {view.accounts.length === 0 && <p>{t("accounts.empty.body")}</p>}
              </div>
            </div>
          )}
        </div>
      </main>
    </>
  );
}

function KindChoice(props: {
  label: string;
  count: number;
  chosen: boolean;
  onChoose: () => void;
}) {
  const t = useT();
  return (
    <button
      type="button"
      className="nav-item"
      aria-current={props.chosen ? "true" : undefined}
      onClick={props.onChoose}
    >
      <span>{props.label}</span>
      <span className="num">
        <span aria-hidden="true">{props.count}</span>
        <span className="sr-only">{t("accounts.count", { count: props.count })}</span>
      </span>
    </button>
  );
}

function Tile(props: { label: string; amount: string; currency: CommodityView; note: string }) {
  return (
    <div className="tile">
      <span className="label">{props.label}</span>
      <span className="value">
        <Figure amount={props.amount} commodity={props.currency} withSymbol />
      </span>
      <span className="sub">{props.note}</span>
    </div>
  );
}

function AccountRow(props: {
  account: AccountView;
  base: CommodityView;
  folded: boolean;
  canFold: boolean;
  onToggle: () => void;
}) {
  const { account, base } = props;
  const t = useT();
  // A group shows what it and everything under it holds. Where that mixes currencies
  // there is no single figure to show.
  const amount = account.hasChildren ? account.total : account.balance;
  const foreign = account.commodity.id !== base.id;

  return (
    <tr className="table-row-h" data-depth={account.depth}>
      <td className="account-cell" style={{ "--depth": account.depth } as CSSProperties}>
        <div className="account-cell-inner">
          {account.hasChildren && props.canFold ? (
            <button
              type="button"
              className="tree-toggle"
              aria-expanded={!props.folded}
              aria-label={t(props.folded ? "accounts.expand" : "accounts.collapse", {
                name: account.name,
              })}
              onClick={props.onToggle}
            >
              <Icon name="chevron" />
            </button>
          ) : (
            <span className="tree-spacer" />
          )}
          <span className="account-name">{account.name}</span>
          {account.code && <span className="account-code muted">{account.code}</span>}
        </div>
      </td>
      <td className="num">
        {amount === null ? (
          <span className="muted">{t("accounts.mixed")}</span>
        ) : (
          <Figure amount={amount} commodity={account.commodity} showCode={foreign} />
        )}
      </td>
    </tr>
  );
}

/**
 * A figure. A negative one is printed in brackets and in the negative colour, and read
 * aloud as "minus", so its sign never rests on colour or on punctuation alone.
 */
function Figure(props: {
  amount: string;
  commodity: CommodityView;
  withSymbol?: boolean;
  showCode?: boolean;
}) {
  const t = useT();
  const shown = formatAmount(props.amount, props.commodity, {
    locale: readerLocale(),
    withSymbol: props.withSymbol ?? false,
  });
  const code = props.showCode ? ` ${props.commodity.code}` : "";
  if (!shown.negative) {
    return (
      <>
        {shown.text}
        {code}
      </>
    );
  }
  return (
    <span className="neg">
      <span aria-hidden="true">
        {shown.text}
        {code}
      </span>
      <span className="sr-only">
        {t("amount.negative", { amount: shown.magnitude })}
        {code}
      </span>
    </span>
  );
}
