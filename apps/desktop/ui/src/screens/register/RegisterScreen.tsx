// One account's register: its figures first, then a filter, then every transaction in it,
// with a line at the bottom for the next one. The filter lives in the address, so a view
// survives a reload and can be returned to.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { ExportMenu } from "../../components/ExportMenu";
import { Figure } from "../../components/Figure";
import { focusIfLost } from "../../components/focus";
import { Icon } from "../../components/Icon";
import { Tile } from "../../components/Tile";
import { type AccountView, type RegisterView, toEngineError } from "../../engine";
import { formatDecimal, readerLocale } from "../../format/amount";
import { formatDate, today } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { AccountDrawer, type AccountTarget } from "../accounts/AccountDrawer";
import { useAnnouncement } from "../inbox/InboxFrame";
import { TradeDrawer, type TradeTarget } from "../investments/TradeDrawer";
import { fileName } from "../reports/print";
import { reportTitle } from "../reports/ReportsScreen";
import { type RegisterScope, useDebounced, useRegisterSummary } from "./data";
import { printedRegister } from "./print";
import { RegisterTable, type RegisterTableHandle } from "./RegisterTable";
import { TransactionDrawer } from "./TransactionDrawer";

const route = getRouteApi("/account/$accountId");

export function RegisterScreen() {
  const { accountId } = route.useParams();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const typed = search.q ?? "";
  // The engine is asked once typing pauses, not at every letter.
  const filter = useDebounced(typed.trim(), 250);

  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  // A report's figure can open an account with the accounts below it, and only the
  // transactions that also touch some others.
  const scope: RegisterScope = {
    subaccounts: search.sub === 1,
    withAccounts: search.with ?? "",
    // A converted figure opens its rows in the report's currency too.
    ...(search.in ? { currency: search.in } : {}),
    ...(search.in && search.on ? { on: search.on } : {}),
  };
  const summary = useRegisterSummary(accountId, filter, scope);
  const tableRef = useRef<RegisterTableHandle>(null);
  const [shown, setShown] = useState<string | null>(null);
  const [trade, setTrade] = useState<TradeTarget | null>(null);
  const [editing, setEditing] = useState<AccountTarget | null>(null);
  const [announcement, announce] = useAnnouncement(accountId);

  const reopen = useMutation({
    mutationFn: (account: AccountView) =>
      engine.dispatch({ type: "reopenAccount", account: account.id }),
    onSuccess: async (_outcome, account) => {
      announce(t("accountDrawer.done.reopened", { account: account.name }));
      await queryClient.invalidateQueries({ queryKey: keys.book });
      // The button goes with the note it was in.
      focusIfLost(() => editRef.current);
    },
  });
  const editRef = useRef<HTMLButtonElement>(null);

  function setQuery(query: string) {
    void navigate({
      // Typing replaces the address rather than adding to history: Back should leave
      // the screen, not undo the filter one letter at a time.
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

  // An undo can take an account away while its register is open.
  const failure = summary.isError ? toEngineError(summary.error) : null;
  const gone = failure?.code === "account.not_found" && failure.details.reference === accountId;
  const backRef = useRef<HTMLAnchorElement>(null);
  useEffect(() => {
    if (gone) {
      focusIfLost(() => backRef.current);
    }
  }, [gone]);

  const data = summary.data;
  const view = data?.view;
  const sub = view?.subaccounts === true;
  // An account holding a security keeps its trades: they are entered through the trade
  // drawer, and its figures are shares, what they cost and what they are worth.
  const trading = view !== undefined && view.account.commodity.kind !== "currency" && !sub;
  // Nothing new goes into a closed account. What is in it already can still be put right.
  const closed = view?.account.hidden === true && !sub;

  return (
    <>
      <aside className="sidebar register-sidebar">
        <div className="sidebar-head">
          <h2>{t("register.sidebar.label")}</h2>
        </div>
        {accounts.data && <AccountList accounts={accounts.data.accounts} current={accountId} />}
      </aside>

      <main className="main">
        <div className="page register-page">
          <ProblemBanner />

          {gone ? (
            <>
              <Link ref={backRef} to="/accounts" className="back-link">
                <Icon name="chevronLeft" />
                {t("register.backToAccounts")}
              </Link>
              <div className="banner banner-warning" role="status">
                <Icon name="warning" />
                <span>{t("register.gone")}</span>
              </div>
            </>
          ) : summary.isError ? (
            <div className="banner banner-negative" role="alert">
              <Icon name="error" />
              <span>{describeError(t, summary.error)}</span>
            </div>
          ) : !data || !view ? (
            <p className="sr-only" role="status">
              {t("app.loading")}
            </p>
          ) : (
            <>
              {search.report && (
                <p className="register-from">
                  <Icon name="question" size={18} />
                  <span>{t("register.fromReport", { report: reportTitle(t, search.report) })}</span>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => window.history.back()}
                  >
                    <Icon name="chevronLeft" size={18} />
                    {t("register.backToReport")}
                  </button>
                </p>
              )}
              <div className="page-head">
                <div>
                  <h1>
                    {sub
                      ? t("register.sub.title", { account: view.account.name })
                      : view.account.name}
                  </h1>
                  <p>
                    {sub
                      ? t("register.sub.subtitle")
                      : t("register.subtitle", {
                          path: view.account.path,
                          commodity: view.account.commodity.code,
                        })}
                  </p>
                </div>
                <div className="page-actions">
                  <ExportMenu
                    prepare={async (format) => {
                      const day = today();
                      return {
                        report: await printedRegister(
                          engine,
                          t,
                          readerLocale(),
                          {
                            account: accountId,
                            filter: data.filter,
                            subaccounts: scope.subaccounts,
                            with: scope.withAccounts === "" ? [] : scope.withAccounts.split(","),
                          },
                          view,
                          format,
                          day,
                        ),
                        name: fileName(view.account.name, null, day),
                      };
                    }}
                    onSaved={announce}
                  />
                  {!view.account.placeholder && !sub && (
                    <Link
                      to="/account/$accountId/reconcile"
                      params={{ accountId: view.account.id }}
                      className="btn"
                    >
                      <Icon name="checkCircle" />
                      {t("register.reconcile")}
                    </Link>
                  )}
                  {!sub && (
                    <button
                      ref={editRef}
                      type="button"
                      className="btn"
                      onClick={() => setEditing({ account: view.account.id })}
                    >
                      <Icon name="edit" />
                      {t("register.editAccount")}
                    </button>
                  )}
                </div>
              </div>

              {closed && (
                <div className="register-waiting">
                  <Icon name="none" size={18} />
                  <span>{t("register.closed")}</span>
                  <button
                    type="button"
                    className="btn"
                    disabled={reopen.isPending}
                    onClick={() => reopen.mutate(view.account)}
                  >
                    {t("accountDrawer.reopen")}
                  </button>
                </div>
              )}
              {reopen.isError && (
                <div className="banner banner-negative" role="alert">
                  <Icon name="error" />
                  <span>{describeError(t, reopen.error)}</span>
                </div>
              )}

              {view.with.length > 0 && (
                <p className="register-waiting">
                  <Icon name="link" size={18} />
                  {t("register.with", {
                    accounts: view.with.map((account) => account.path).join(", "),
                  })}
                </p>
              )}

              {view.waiting > 0 && !sub && (
                <p className="register-waiting">
                  <Icon name="inbox" size={18} />
                  <Link to="/inbox" search={{ account: view.account.id }}>
                    {t("inbox.waitingNote", { count: view.waiting })}
                  </Link>
                </p>
              )}

              {trading ? (
                <HoldingTiles view={view} />
              ) : (
                <div className="tiles tiles-fit">
                  <Tile
                    label={t("register.tile.balance")}
                    amount={view.balance}
                    commodity={view.account.commodity}
                    note={t("register.tile.count", { count: view.totalCount })}
                  />
                  <Tile
                    label={t("register.tile.cleared")}
                    amount={view.cleared}
                    commodity={view.account.commodity}
                    note={t("register.tile.clearedSub")}
                  />
                  <Tile
                    label={t("register.tile.reconciled")}
                    amount={view.reconciled}
                    commodity={view.account.commodity}
                  />
                </div>
              )}
              {view.converted && <ConvertedTiles view={view} />}

              <div className="control-strip">
                <input
                  type="search"
                  className="register-search"
                  aria-label={t("register.search.label")}
                  placeholder={t("register.search.placeholder")}
                  value={typed}
                  onChange={(event) => setQuery(event.target.value)}
                />
                {data.filter && (
                  <span className="label">
                    {t("register.showing", { shown: view.matchCount, total: view.totalCount })}
                  </span>
                )}
                {view.ignored.length > 0 && (
                  <span className="status status-warning">
                    <Icon name="warning" size={18} />
                    {t("register.ignored", { terms: view.ignored.join(", ") })}
                  </span>
                )}
                <span className="grow" />
                <span className="register-note" role="status">
                  {announcement}
                </span>
                {!view.account.placeholder &&
                  !sub &&
                  !closed &&
                  !view.converted &&
                  (trading ? (
                    <button
                      type="button"
                      className="btn"
                      onClick={() => setTrade({ account: view.account })}
                    >
                      <Icon name="plus" />
                      {t("register.enterTrade")}
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="btn"
                      onClick={() => tableRef.current?.startNew()}
                    >
                      <Icon name="plus" />
                      {t("register.new")}
                    </button>
                  ))}
              </div>

              <RegisterTable
                // Each account starts afresh: its own new line, nothing open.
                key={`${view.account.id}-${sub}`}
                ref={tableRef}
                view={view}
                filter={data.filter}
                scope={scope}
                accounts={accounts.data?.accounts ?? []}
                onAnnounce={announce}
                onShowTransaction={setShown}
                onOpenTrade={(id) => setTrade({ account: view.account, editing: id })}
              />
            </>
          )}
        </div>
      </main>

      <TransactionDrawer id={shown} onClose={() => setShown(null)} />
      <TradeDrawer
        target={trade}
        accounts={accounts.data?.accounts ?? []}
        onClose={() => setTrade(null)}
        onDone={announce}
      />
      <AccountDrawer
        target={editing}
        onClose={() => setEditing(null)}
        onDone={(said, { deleted }) => {
          if (deleted) {
            // Its register goes with it, so it is said where this leads.
            queryClient.setQueryData(keys.accountDeleted, said);
            void navigate({ to: "/accounts" });
          } else {
            announce(said);
          }
        }}
      />
    </>
  );
}

/**
 * What the rows come to in the currency of the report that opened them: those shown, each
 * converted on its own date, and the account's balance at the rate on the report's date.
 */
function ConvertedTiles({ view }: { view: RegisterView }) {
  const t = useT();
  const converted = view.converted;
  if (!converted) {
    return null;
  }
  const locale = readerLocale();
  const code = converted.currency.code;
  return (
    <>
      <div className="tiles tiles-fit">
        {converted.sum !== null && (
          <Tile
            label={t("register.tile.inRows", { code })}
            amount={converted.sum}
            commodity={converted.currency}
            note={t("register.tile.inRowsSub")}
          />
        )}
        {converted.balance !== null && (
          <Tile
            label={t("register.tile.inBalance", { code })}
            amount={converted.balance}
            commodity={converted.currency}
            note={t("register.tile.inBalanceSub", { date: formatDate(converted.on, locale) })}
          />
        )}
      </div>
      {converted.missing !== null && (
        <p className="register-waiting">
          <span className="status status-warning">
            <Icon name="warning" size={18} />
            {t("register.noRate", { code, date: formatDate(converted.missing, locale) })}
          </span>
        </p>
      )}
    </>
  );
}

/**
 * An account holding a security, as figures: the shares it holds, what they cost, what they
 * are worth at the latest price, and the gain not yet taken.
 */
function HoldingTiles({ view }: { view: RegisterView }) {
  const engine = useEngine();
  const t = useT();
  const locale = readerLocale();
  const holdings = useQuery({ queryKey: keys.holdings, queryFn: () => engine.holdings() });
  const holding = holdings.data?.holdings.find((found) => found.account.id === view.account.id);
  const price = holding?.price ?? null;
  return (
    <div className="tiles tiles-fit">
      <Tile
        label={t("register.tile.shares")}
        amount={view.balance}
        commodity={view.account.commodity}
        note={holding ? t("register.tile.lots", { count: holding.lots }) : undefined}
      />
      {holding?.cost && holding.currency && (
        <Tile label={t("register.tile.cost")} amount={holding.cost} commodity={holding.currency} />
      )}
      {price && holding?.value ? (
        <Tile
          label={t("register.tile.value")}
          amount={holding.value}
          commodity={price.currency}
          note={t("register.tile.valueAt", {
            price: `${formatDecimal(price.price, locale).text} ${price.currency.code}`,
            date: formatDate(price.date, locale),
          })}
        />
      ) : (
        holdings.data && (
          <div className="tile">
            <span className="label">{t("register.tile.value")}</span>
            <span className="value muted">{t("register.tile.noPrice")}</span>
          </div>
        )
      )}
      {holding?.gain && price && (
        <Tile label={t("register.tile.gain")} amount={holding.gain} commodity={price.currency} />
      )}
    </div>
  );
}

/** Every account, as in the chart, each leading to its own register. */
function AccountList(props: { accounts: readonly AccountView[]; current: string }) {
  const t = useT();
  const currentRef = useRef<HTMLAnchorElement>(null);

  // In a long chart the open account may be far down the list.
  // biome-ignore lint/correctness/useExhaustiveDependencies: again when the account changes.
  useEffect(() => {
    currentRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [props.current]);

  return (
    <nav aria-label={t("register.sidebar.label")} className="account-list">
      {props.accounts
        .filter((account) => account.listed || account.id === props.current)
        .map((account) => (
          <Link
            key={account.id}
            ref={account.id === props.current ? currentRef : undefined}
            to="/account/$accountId"
            params={{ accountId: account.id }}
            className="nav-item account-link"
            data-depth={account.depth}
            style={{ "--depth": account.depth } as CSSProperties}
          >
            <span className="account-link-name">
              {account.name}
              {account.hidden && (
                <span className="account-link-closed">{t("accounts.closed")}</span>
              )}
            </span>
            {!account.placeholder && (
              <span className="num">
                <Figure amount={account.balance} commodity={account.commodity} />
              </span>
            )}
          </Link>
        ))}
    </nav>
  );
}
