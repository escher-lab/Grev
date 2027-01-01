// The chart of accounts: the book's headline figures, then every account with what it
// holds. The reader chooses a kind of account in the sidebar, can search by name, and can have
// the closed ones shown too. These choices live in the address, so the view survives a reload
// and can be returned to. Accounts are added here, and each is changed from its own row.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { type CSSProperties, type MouseEvent, useRef, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { focusIfLost } from "../../components/focus";
import { Icon } from "../../components/Icon";
import { PageProblem } from "../../components/PageProblem";
import { Tile } from "../../components/Tile";
import type { AccountKind, AccountView, CommodityView } from "../../engine";
import { toMinor } from "../../format/entry";
import { describeError, type MessageId, useT } from "../../i18n";
import { useAnnouncement } from "../inbox/InboxFrame";
import { AccountDrawer, type AccountTarget } from "./AccountDrawer";
import {
  ACCOUNT_KINDS,
  type AccountsSearch,
  countByKind,
  countMatches,
  listedAccounts,
  readAccountsSearch,
  visibleAccounts,
} from "./tree";

const route = getRouteApi("/accounts");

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
  const [target, setTarget] = useState<AccountTarget | null>(null);
  const opener = useRef<Opener>({ button: null, place: 0 });
  const [announcement, announce] = useAnnouncement("accounts");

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
          <PageProblem title={t("accounts.title")}>{describeError(t, accounts.error)}</PageProblem>
        </div>
      </main>
    );
  }

  const view = accounts.data;
  const base = view.baseCurrency;
  // Accounts in other commodities show what they are worth in the book's currency too.
  const converting = view.accounts.some((account) => account.worth !== null);
  const closed = search.closed === 1;
  const listed = listedAccounts(view.accounts, closed);
  const counts = countByKind(listed);
  const countOfAll = ACCOUNT_KINDS.reduce((sum, kind) => sum + counts[kind], 0);
  const rows = visibleAccounts(listed, { kind: search.kind, query: search.q, collapsed });
  const searching = Boolean(search.q);
  const ofKind = (account: AccountView) => !search.kind || account.kind === search.kind;
  // Only what holds an account that is listed has anything to fold.
  const holders = new Set(listed.filter(ofKind).map((account) => account.parentId));
  // The closed accounts that are left out unless they are asked for.
  const away = view.accounts.filter((account) => !account.listed && ofKind(account));
  const awayFound = !closed && search.q ? countMatches(away, search.q) : 0;

  /** Changes what the address says of the list. What is not chosen is left out of it. */
  function choose(
    change: { [Choice in keyof AccountsSearch]: AccountsSearch[Choice] | undefined },
  ) {
    void navigate({
      // Typing replaces the address rather than adding to history: Back should leave
      // the screen, not undo the search one letter at a time.
      replace: "q" in change,
      search: (previous) => readAccountsSearch({ ...previous, ...change }),
    });
  }

  function add(event: MouseEvent<HTMLElement>) {
    opener.current = { button: event.currentTarget, place: 0 };
    setTarget({ typed: "", likely: search.kind ?? "asset" });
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
      <aside className="sidebar accounts-sidebar">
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
            onChoose={() => choose({ kind: undefined })}
          />
          {ACCOUNT_KINDS.map((kind) => (
            <KindChoice
              key={kind}
              label={t(KIND_NAMES[kind])}
              count={counts[kind]}
              chosen={search.kind === kind}
              onChoose={() => choose({ kind })}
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
            <div className="page-actions">
              <button type="button" className="btn btn-primary" onClick={add}>
                <Icon name="plus" />
                {t("accounts.add")}
              </button>
            </div>
          </div>

          <div className="tiles tiles-fit">
            <Tile
              label={t("accounts.tile.netWorth")}
              amount={view.totals.netWorth}
              commodity={base}
              note={t("accounts.tile.netWorth.sub")}
            />
            <Tile
              label={t("accounts.tile.assets")}
              amount={view.totals.assets}
              commodity={base}
              note={t("accounts.count", { count: counts.asset })}
            />
            <Tile
              label={t("accounts.tile.liabilities")}
              amount={view.totals.liabilities}
              commodity={base}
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
            {/* In a window too narrow for the sidebar, the same choice of kind. */}
            <select
              className="accounts-kind-choice"
              aria-label={t("accounts.sidebar.label")}
              value={search.kind ?? ""}
              onChange={(event) =>
                choose({ kind: ACCOUNT_KINDS.find((kind) => kind === event.target.value) })
              }
            >
              <option value="">
                {t("accounts.choice", { kind: t("accounts.filter.all"), count: countOfAll })}
              </option>
              {ACCOUNT_KINDS.map((kind) => (
                <option key={kind} value={kind}>
                  {t("accounts.choice", { kind: t(KIND_NAMES[kind]), count: counts[kind] })}
                </option>
              ))}
            </select>
            <input
              type="search"
              className="accounts-search"
              aria-label={t("accounts.search.label")}
              placeholder={t("accounts.search.placeholder")}
              value={search.q ?? ""}
              onChange={(event) => choose({ q: event.target.value })}
            />
            {away.length > 0 && (
              <label className="check">
                <input
                  type="checkbox"
                  checked={closed}
                  onChange={(event) => choose({ closed: event.target.checked ? 1 : undefined })}
                />
                <span>{t("accounts.showClosed", { count: away.length })}</span>
              </label>
            )}
            <span className="grow" />
            <span className="register-note" role="status">
              {announcement}
            </span>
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
                  {converting && (
                    <th scope="col" className="num">
                      {t("accounts.column.worth", { code: base.code })}
                    </th>
                  )}
                  <th scope="col" className="account-action">
                    <span className="sr-only">{t("accounts.column.action")}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((account, index) => (
                  <AccountRow
                    key={account.id}
                    account={account}
                    base={base}
                    converting={converting}
                    folded={collapsed.has(account.id)}
                    // While searching, every match is shown, so there is nothing to fold.
                    canFold={!searching && holders.has(account.id)}
                    onToggle={() => toggle(account.id)}
                    onEdit={(button) => {
                      opener.current = { button, place: index };
                      setTarget({ account: account.id });
                    }}
                  />
                ))}
              </tbody>
            </table>
          ) : searching ? (
            <div className="card">
              <div className="empty">
                <h2>{t("accounts.noMatch.title")}</h2>
                <p>
                  {awayFound > 0
                    ? t("accounts.noMatch.closed", { count: awayFound })
                    : t("accounts.noMatch.body")}
                </p>
                <div className="empty-actions">
                  {awayFound > 0 && (
                    <button type="button" className="btn" onClick={() => choose({ closed: 1 })}>
                      {t("accounts.showClosed", { count: away.length })}
                    </button>
                  )}
                  <button type="button" className="btn" onClick={() => choose({ q: undefined })}>
                    {t("accounts.noMatch.clear")}
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <div className="card pattern-blocks">
              <div className="empty">
                <h2>{t(away.length > 0 ? "accounts.empty.open" : "accounts.empty.title")}</h2>
                {view.accounts.length === 0 ? (
                  <p>{t("accounts.empty.body")}</p>
                ) : (
                  away.length === 0 && <p>{t("accounts.empty.kind")}</p>
                )}
                <div className="empty-actions">
                  <button type="button" className="btn" onClick={add}>
                    {t("accounts.add")}
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* Closed or not, what went through an account is in the totals above it. */}
          {rows.length > 0 &&
            !searching &&
            !closed &&
            away.some((account) => toMinor(account.balance, account.commodity.scale) !== 0n) && (
              <p className="accounts-away">{t("accounts.closedLeft", { count: away.length })}</p>
            )}
        </div>
      </main>

      <AccountDrawer
        target={target}
        onClose={() => {
          setTarget(null);
          backToTheList(opener.current);
        }}
        onDone={(said) => announce(said)}
      />
    </>
  );
}

/** The button that opened the drawer, and which row of the list it was in. */
interface Opener {
  button: HTMLElement | null;
  place: number;
}

/**
 * Where focus goes once an account's drawer closes: to the button that opened it. Where that is
 * gone with its row, because the account was closed or deleted, or was moved out of sight, it goes
 * to the row now in its place, or to "Add account" where none is left.
 */
function backToTheList({ button, place }: Opener) {
  focusIfLost(() => {
    if (button?.isConnected) {
      return button;
    }
    const rows = document.querySelectorAll<HTMLElement>(".accounts-table .account-action button");
    return (
      rows[Math.min(place, rows.length - 1)] ??
      document.querySelector<HTMLElement>(".page-actions button")
    );
  });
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

function AccountRow(props: {
  account: AccountView;
  base: CommodityView;
  /** Whether a column shows what accounts in other commodities are worth in the book's. */
  converting: boolean;
  folded: boolean;
  canFold: boolean;
  onToggle: () => void;
  onEdit: (button: HTMLElement) => void;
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
          {props.canFold ? (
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
          {/* Every account opens its register, a group too: it may hold postings of its own. */}
          <Link
            to="/account/$accountId"
            params={{ accountId: account.id }}
            className="account-name"
          >
            {account.name}
          </Link>
          {account.code && <span className="account-code muted">{account.code}</span>}
          {account.hidden && (
            <span className="account-closed">
              <Icon name="none" size={16} />
              {t("accounts.closed")}
            </span>
          )}
        </div>
      </td>
      <td className="num">
        {amount === null ? (
          <span className="muted">{t("accounts.mixed")}</span>
        ) : (
          <Figure amount={amount} commodity={account.commodity} showCode={foreign} />
        )}
      </td>
      {props.converting && (
        <td className="num">
          {account.worth !== null && <Figure amount={account.worth} commodity={base} />}
        </td>
      )}
      <td className="account-action">
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          aria-label={t("accounts.editNamed", { account: account.path })}
          onClick={(event) => props.onEdit(event.currentTarget)}
        >
          {t("accounts.edit")}
        </button>
      </td>
    </tr>
  );
}
