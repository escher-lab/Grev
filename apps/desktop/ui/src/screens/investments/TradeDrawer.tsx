// Entering a trade, or changing one: what happened, on which day, how many shares at what
// price, and where the money came from or went. The engine works out the transaction as
// the fields are filled in, and for a sale, which lots it takes and what it gains, so the
// person sees what will be entered before saving it.

import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useId, useMemo, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Figure } from "../../components/Figure";
import { Icon } from "../../components/Icon";
import type {
  AccountView,
  CommodityView,
  TradeInput,
  TradeKind,
  TradePreviewView,
} from "../../engine";
import { formatDecimal, readerLocale } from "../../format/amount";
import { evaluateFigure, formatDate, today } from "../../format/entry";
import { describeError, type MessageId, type Translate, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";
import { useDebounced } from "../register/data";

/** Every kind of trade, in the order they are offered. */
const KINDS: TradeKind[] = [
  "buy",
  "sell",
  "dividend",
  "reinvest",
  "return_of_capital",
  "opening",
  "move",
  "split",
  "merger",
  "spin_off",
];

/** The most decimal places a typed price keeps. */
const PRICE_PLACES = 12;

/** What the drawer is for: a new trade in an account, or changing one. */
export type TradeTarget = { account: AccountView } | { account: AccountView; editing: string };

/** The trade as the fields hold it: figures as typed, accounts by id. */
interface Fields {
  kind: TradeKind;
  date: string;
  acquired: string;
  shares: string;
  price: string;
  total: string;
  fees: string;
  cash: string;
  income: string;
  withheld: string;
  withheldAccount: string;
  toAccount: string;
  /** For a split: new shares for old, as whole numbers. */
  ratioNew: string;
  ratioOld: string;
  /** For a spin-off: the percentage of the cost that passes to the new shares. */
  costShare: string;
  description: string;
  memo: string;
  /** Shares to take from each lot, by the lot's id. */
  lots: Record<string, string>;
}

export function TradeDrawer(props: {
  target: TradeTarget | null;
  /** Every account in the book. */
  accounts: readonly AccountView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.target !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide">
          {props.target && <TradeLoader {...props} target={props.target} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/** Opens a trade being changed as it was entered, then the form. */
function TradeLoader(props: {
  target: TradeTarget;
  accounts: readonly AccountView[];
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const t = useT();
  const editing = "editing" in props.target ? props.target.editing : null;
  const draft = useQuery({
    queryKey: keys.tradeDraft(editing ?? ""),
    queryFn: () => engine.tradeDraft(editing ?? ""),
    enabled: editing !== null,
    // A draft is read once, as the drawer opens.
    staleTime: Number.POSITIVE_INFINITY,
  });
  if (editing === null) {
    return <TradeForm {...props} editing={null} initial={null} edited={false} />;
  }
  if (draft.isError) {
    return (
      <>
        <DrawerHead t={t} title={t("trade.title.edit")} onClose={props.onClose} />
        <div className="body">
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, draft.error)}</span>
          </div>
        </div>
      </>
    );
  }
  if (!draft.data) {
    // The heading is there from the start: the dialog takes its name from it as it opens.
    return (
      <>
        <DrawerHead t={t} title={t("trade.title.edit")} onClose={props.onClose} />
        <p className="sr-only" role="status">
          {t("app.loading")}
        </p>
      </>
    );
  }
  return (
    <TradeForm {...props} editing={editing} initial={draft.data.trade} edited={draft.data.edited} />
  );
}

function DrawerHead(props: { t: Translate; title: string; sub?: string; onClose: () => void }) {
  return (
    <header>
      <div>
        <Heading slot="title" level={2}>
          {props.title}
        </Heading>
        {props.sub && <p className="drawer-sub">{props.sub}</p>}
      </div>
      <button
        type="button"
        className="btn btn-ghost btn-icon"
        aria-label={props.t("trade.close")}
        onClick={props.onClose}
      >
        <Icon name="close" />
      </button>
    </header>
  );
}

function TradeForm(props: {
  target: TradeTarget;
  accounts: readonly AccountView[];
  editing: string | null;
  initial: TradeInput | null;
  edited: boolean;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  // A trade is changed in the account it was entered in, wherever its row was opened: a
  // merger's or a move's opens from the account its shares went to as well.
  const entered = props.initial?.account;
  const account =
    props.accounts.find((candidate) => candidate.id === entered) ?? props.target.account;
  const security = account.commodity;
  const choices = useMemo(
    () => accountChoices(props.accounts, account, props.initial),
    [props.accounts, account, props.initial],
  );
  const [fields, setFields] = useState<Fields>(() =>
    startingFields(props.initial, choices, props.accounts, t, security),
  );
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const change = (patch: Partial<Fields>) => setFields((current) => ({ ...current, ...patch }));
  const cash = props.accounts.find((candidate) => candidate.id === fields.cash);
  const money = moneyOf(fields, props.accounts) ?? cash?.commodity ?? null;
  // A merger or spin-off brings shares of another security, counted in its own places.
  const into = props.accounts.find((candidate) => candidate.id === fields.toAccount)?.commodity;
  const received = receivesOther(fields.kind) ? (into ?? null) : null;

  // The figures as the engine wants them, or what could not be read.
  const read = readFields(fields, received ?? security, money, locale);
  const input =
    read.unreadable.length === 0 ? inputOf(fields, read, account, t, security, received) : null;
  const asked = useDebounced(input === null ? "" : JSON.stringify(input), 300);
  const preview = useQuery({
    queryKey: keys.tradePreview(asked),
    queryFn: () =>
      engine.tradePreview({
        trade: JSON.parse(asked) as TradeInput,
        ...(props.editing ? { editing: props.editing } : {}),
      }),
    enabled: asked !== "",
    retry: false,
    // What was worked out last stays in view while the next is worked out.
    placeholderData: keepPreviousData,
  });
  const shown = preview.data;
  const blocked = shown?.warnings.some(
    (warning) =>
      warning === "trade.more_than_held" ||
      warning === "trade.choices_unmet" ||
      warning === "trade.lots_too_many",
  );

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    if (input === null) {
      return;
    }
    setBusy(true);
    try {
      if (props.editing) {
        await engine.dispatch({ type: "editTrade", id: props.editing, trade: input });
      } else {
        await engine.dispatch({ type: "enterTrade", ...input });
      }
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onDone(t("trade.saved", { description: input.description ?? "" }));
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const kind = fields.kind;
  const takesShares =
    kind === "buy" ||
    kind === "sell" ||
    kind === "reinvest" ||
    kind === "opening" ||
    kind === "move";
  const priced = kind === "buy" || kind === "sell" || kind === "reinvest" || kind === "opening";
  const ids = {
    kind: useId(),
    date: useId(),
    acquired: useId(),
    shares: useId(),
    price: useId(),
    total: useId(),
    fees: useId(),
    cash: useId(),
    income: useId(),
    withheld: useId(),
    withheldAccount: useId(),
    toAccount: useId(),
    ratioNew: useId(),
    ratioOld: useId(),
    ratioHint: useId(),
    costShare: useId(),
    description: useId(),
    memo: useId(),
  };
  const unreadable = (name: keyof Fields) => read.unreadable.includes(name);
  const figure = (
    name: "shares" | "price" | "total" | "fees" | "withheld" | "costShare",
    label: string,
    hint?: string,
  ) => (
    <div className="field">
      <label htmlFor={ids[name]}>{label}</label>
      <input
        id={ids[name]}
        type="text"
        inputMode="decimal"
        autoComplete="off"
        aria-invalid={unreadable(name) || undefined}
        aria-describedby={
          unreadable(name) ? `${ids[name]}-error` : hint ? `${ids[name]}-hint` : undefined
        }
        value={fields[name]}
        onChange={(event) => change({ [name]: event.target.value })}
      />
      {unreadable(name) ? (
        <span id={`${ids[name]}-error`} className="field-error">
          {t("trade.unreadable")}
        </span>
      ) : (
        hint && (
          <span id={`${ids[name]}-hint`} className="field-hint">
            {hint}
          </span>
        )
      )}
    </div>
  );
  const accountField = (
    name: "cash" | "income" | "withheldAccount" | "toAccount",
    label: string,
    options: readonly AccountView[],
  ) => (
    <div className="field">
      <label htmlFor={ids[name]}>{label}</label>
      <select
        id={ids[name]}
        value={fields[name]}
        onChange={(event) => change({ [name]: event.target.value })}
      >
        {options.length === 0 && <option value="">{t("trade.noAccounts")}</option>}
        {options.map((option) => (
          <option key={option.id} value={option.id}>
            {option.path}
          </option>
        ))}
      </select>
    </div>
  );
  const made = madeDescription(t, describing(fields, read.shares, into), security, locale);
  // Whole numbers of shares, new for old: typed as they are, and read by the engine.
  const ratioField = (name: "ratioNew" | "ratioOld", label: string) => (
    <div className="field">
      <label htmlFor={ids[name]}>{label}</label>
      <input
        id={ids[name]}
        type="text"
        inputMode="numeric"
        autoComplete="off"
        aria-describedby={ids.ratioHint}
        value={fields[name]}
        onChange={(event) => change({ [name]: event.target.value })}
      />
    </div>
  );

  return (
    <>
      <DrawerHead
        t={t}
        title={t(props.editing ? "trade.title.edit" : "trade.title.new")}
        sub={t("trade.subtitle", { account: account.path })}
        onClose={props.onClose}
      />

      <form id={formId} className="body trade-form" onSubmit={save}>
        {props.edited && (
          <div className="banner banner-warning" role="status">
            <Icon name="warning" />
            <span>{t("trade.edited")}</span>
          </div>
        )}

        <div className="trade-row">
          <div className="field">
            <label htmlFor={ids.kind}>{t("trade.kind")}</label>
            <select
              id={ids.kind}
              value={kind}
              onChange={(event) =>
                change(withKind(fields, event.target.value as TradeKind, choices))
              }
            >
              {KINDS.map((option) => (
                <option key={option} value={option}>
                  {t(`trade.kind.${option}` as MessageId)}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label htmlFor={ids.date}>{t("trade.date")}</label>
            <input
              id={ids.date}
              type="date"
              required
              value={fields.date}
              onChange={(event) => change({ date: event.target.value })}
            />
          </div>
        </div>

        {kind === "opening" && (
          <div className="field">
            <label htmlFor={ids.acquired}>{t("trade.acquired")}</label>
            <input
              id={ids.acquired}
              type="date"
              aria-describedby={`${ids.acquired}-hint`}
              value={fields.acquired}
              onChange={(event) => change({ acquired: event.target.value })}
            />
            <span id={`${ids.acquired}-hint`} className="field-hint">
              {t("trade.acquired.hint")}
            </span>
          </div>
        )}

        {takesShares &&
          figure(
            "shares",
            t("trade.shares"),
            kind === "move" ? t("trade.shares.hint.move") : undefined,
          )}

        {priced && (
          <div className="trade-row">
            {figure("price", t("trade.price"))}
            {figure("total", totalLabel(t, kind), t("trade.total.or"))}
          </div>
        )}
        {(kind === "dividend" || kind === "return_of_capital") &&
          figure("total", totalLabel(t, kind))}

        {(kind === "buy" || kind === "sell") &&
          figure(
            "fees",
            t("trade.fees"),
            t(kind === "buy" ? "trade.fees.hint.buy" : "trade.fees.hint.sell"),
          )}

        {(kind === "buy" || kind === "sell" || kind === "return_of_capital") &&
          accountField("cash", t("trade.cash"), choices.money)}
        {kind === "dividend" && accountField("cash", t("trade.cash.dividend"), choices.money)}
        {kind === "opening" && accountField("cash", t("trade.equity"), choices.equity)}
        {(kind === "dividend" || kind === "reinvest") && (
          <>
            {accountField("income", t("trade.income"), choices.income)}
            <div className="trade-row">
              {figure("withheld", t("trade.withheld"))}
              {accountField("withheldAccount", t("trade.withheldAccount"), choices.expense)}
            </div>
          </>
        )}
        {kind === "move" && accountField("toAccount", t("trade.toAccount"), choices.sameSecurity)}

        {kind === "split" && (
          <>
            <div className="trade-row">
              {ratioField("ratioNew", t("trade.ratioNew"))}
              {ratioField("ratioOld", t("trade.ratioOld"))}
            </div>
            <p id={ids.ratioHint} className="field-hint">
              {t("trade.ratio.hint")}
            </p>
            <div className="trade-row">
              {figure("total", t("trade.cashInLieu"), t("trade.cashInLieu.hint"))}
              {accountField("cash", t("trade.cash.lieu"), choices.money)}
            </div>
          </>
        )}

        {receivesOther(kind) && (
          <>
            {accountField("toAccount", t("trade.toAccount.new"), choices.otherSecurity)}
            {figure("shares", t("trade.received"))}
          </>
        )}
        {kind === "merger" && (
          <>
            {figure("price", t("trade.merger.price"), t("trade.merger.price.hint"))}
            <div className="trade-row">
              {figure("total", t("trade.merger.cash"), t("trade.merger.cash.hint"))}
              {accountField("cash", t("trade.cash.lieu"), choices.money)}
            </div>
          </>
        )}
        {kind === "spin_off" &&
          figure("costShare", t("trade.costShare"), t("trade.costShare.hint"))}

        {(kind === "sell" || kind === "move") && shown?.method === "chosen" && (
          <LotChooser
            t={t}
            locale={locale}
            preview={shown}
            security={security}
            taken={fields.lots}
            onChange={(lots) => change({ lots })}
          />
        )}

        <div className="trade-row">
          <div className="field">
            <label htmlFor={ids.description}>{t("trade.description")}</label>
            <input
              id={ids.description}
              type="text"
              autoComplete="off"
              aria-describedby={`${ids.description}-hint`}
              value={fields.description}
              onChange={(event) => change({ description: event.target.value })}
            />
            <span id={`${ids.description}-hint`} className="field-hint">
              {t("trade.description.hint", { made })}
            </span>
          </div>
          <div className="field">
            <label htmlFor={ids.memo}>{t("trade.memo")}</label>
            <input
              id={ids.memo}
              type="text"
              autoComplete="off"
              value={fields.memo}
              onChange={(event) => change({ memo: event.target.value })}
            />
          </div>
        </div>

        <TradePreview
          t={t}
          locale={locale}
          preview={shown}
          waiting={preview.isFetching && !preview.isError}
          error={preview.isError ? preview.error : null}
          kind={kind}
        />

        {problem !== null && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, problem)}</span>
          </div>
        )}
      </form>

      <footer>
        <button
          type="submit"
          form={formId}
          className="btn btn-primary"
          disabled={busy || input === null || blocked === true}
        >
          {t("trade.save")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("trade.cancel")}
        </button>
      </footer>
    </>
  );
}

/** What the engine would make of the trade: the transaction, and the lots it takes from. */
function TradePreview(props: {
  t: Translate;
  locale: string;
  preview: TradePreviewView | undefined;
  waiting: boolean;
  error: unknown;
  kind: TradeKind;
}) {
  const { t, preview, locale } = props;
  let content: ReactNode;
  if (props.error !== null) {
    content = (
      <p className="trade-needs">
        <Icon name="question" size={18} />
        <span>{describeError(t, props.error)}</span>
      </p>
    );
  } else if (!preview) {
    content = props.waiting ? <p className="muted">{t("trade.preview.waiting")}</p> : null;
  } else {
    const currency = preview.currency;
    content = (
      <>
        <table className="table trade-splits">
          <caption className="sr-only">{t("trade.preview.caption")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("trade.preview.account")}</th>
              <th scope="col" className="num">
                {t("trade.preview.shares")}
              </th>
              <th scope="col" className="num">
                {t("trade.preview.amount")}
              </th>
            </tr>
          </thead>
          <tbody>
            {preview.splits.map((split, at) => (
              // The same account may appear twice in one transaction.
              // biome-ignore lint/suspicious/noArrayIndexKey: splits have no id until saved.
              <tr key={at}>
                <td>{split.account.path}</td>
                <td className="num">
                  {split.shares !== null && (
                    <Figure amount={split.shares} commodity={split.account.commodity} />
                  )}
                </td>
                <td className="num">
                  <Figure amount={split.amount} commodity={currency} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <p>
          {t("trade.preview.held", {
            security: preview.security.code,
            before: shareCount(preview.heldBefore, locale),
            after: shareCount(preview.heldAfter, locale),
          })}{" "}
          {(props.kind === "sell" || props.kind === "move") &&
            t("trade.preview.method", { method: preview.method })}
        </p>
        {preview.parts.length > 0 && (
          <Parts t={t} locale={locale} preview={preview} kind={props.kind} />
        )}
        {preview.carried.length > 0 && preview.into && (
          <Carried t={t} locale={locale} preview={preview} into={preview.into} />
        )}
        {preview.warnings.map((warning) => (
          <div key={warning} className="banner banner-warning" role="status">
            <Icon name="warning" />
            <span>{t(`trade.warning.${warning.replace("trade.", "")}` as MessageId)}</span>
          </div>
        ))}
      </>
    );
  }
  return (
    <section className="trade-preview" aria-live="polite">
      <h3>{t("trade.preview.title")}</h3>
      {content}
    </section>
  );
}

/**
 * The lots a sale takes shares from, with what they cost and brought. A split's cash in lieu
 * sells a fraction of a share, and a merger's cash a part of each lot's cost, and no shares.
 */
function Parts(props: {
  t: Translate;
  locale: string;
  preview: TradePreviewView;
  kind: TradeKind;
}) {
  const { t, preview, locale } = props;
  const currency = preview.currency;
  const sale = preview.proceeds !== null;
  const forCash = props.kind === "split" || props.kind === "merger";
  const counted = props.kind !== "merger";
  const termed = preview.parts.some((part) => part.term !== null);
  return (
    <>
      <h4>{t(forCash ? "trade.parts.title.cash" : "trade.parts.title")}</h4>
      <table className="table trade-parts">
        <caption className="sr-only">{t("trade.parts.caption")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("trade.parts.acquired")}</th>
            {counted && (
              <th scope="col" className="num">
                {t("trade.parts.shares")}
              </th>
            )}
            <th scope="col" className="num">
              {t("trade.parts.cost")}
            </th>
            {sale && (
              <>
                <th scope="col" className="num">
                  {t("trade.parts.proceeds")}
                </th>
                <th scope="col" className="num">
                  {t("trade.parts.gain")}
                </th>
              </>
            )}
            {termed && <th scope="col">{t("trade.parts.term")}</th>}
          </tr>
        </thead>
        <tbody>
          {preview.parts.map((part, at) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: a lot may be taken from in parts.
            <tr key={at}>
              <td>{part.acquired ? formatDate(part.acquired, locale) : t("trade.parts.noLot")}</td>
              {counted && (
                <td className="num">
                  {forCash && isZero(part.shares) ? (
                    t("trade.parts.fraction")
                  ) : (
                    <Figure amount={part.shares} commodity={preview.security} />
                  )}
                </td>
              )}
              <td className="num">
                <Figure amount={part.cost} commodity={currency} />
              </td>
              {sale && (
                <>
                  <td className="num">
                    {part.proceeds !== null && (
                      <Figure amount={part.proceeds} commodity={currency} />
                    )}
                  </td>
                  <td className="num">
                    {part.gain !== null && <Figure amount={part.gain} commodity={currency} />}
                  </td>
                </>
              )}
              {termed && <td>{part.term ? t(`trade.term.${part.term}`) : ""}</td>}
            </tr>
          ))}
          {sale && (
            <tr className="total">
              <th scope="row" colSpan={counted ? 2 : 1} className="row-name">
                {t("trade.parts.total")}
              </th>
              <td className="num">
                {preview.cost !== null && <Figure amount={preview.cost} commodity={currency} />}
              </td>
              <td className="num">
                {preview.proceeds !== null && (
                  <Figure amount={preview.proceeds} commodity={currency} />
                )}
              </td>
              <td className="num">
                {preview.gain !== null && <Figure amount={preview.gain} commodity={currency} />}
              </td>
              {termed && <td />}
            </tr>
          )}
        </tbody>
      </table>
    </>
  );
}

/** The lots a move, merger or spin-off brings into the other account, dates and cost kept. */
function Carried(props: {
  t: Translate;
  locale: string;
  preview: TradePreviewView;
  into: CommodityView;
}) {
  const { t, preview, locale, into } = props;
  return (
    <>
      <h4>{t("trade.carried.title")}</h4>
      <table className="table trade-parts">
        <caption className="sr-only">{t("trade.carried.caption")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("trade.carried.acquired")}</th>
            <th scope="col" className="num">
              {t("trade.carried.shares", { code: into.code })}
            </th>
            <th scope="col" className="num">
              {t("trade.carried.cost")}
            </th>
          </tr>
        </thead>
        <tbody>
          {preview.carried.map((lot, at) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: lots have no id until saved.
            <tr key={at}>
              <td>{lot.acquired ? formatDate(lot.acquired, locale) : ""}</td>
              <td className="num">
                <Figure amount={lot.shares} commodity={into} />
              </td>
              <td className="num">
                <Figure amount={lot.cost} commodity={preview.currency} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** Whether decimal text is nought, as 0.0000 is. */
function isZero(text: string): boolean {
  return /^-?0*\.?0*$/.test(text);
}

/** Whether a kind brings shares of another security into another account. */
function receivesOther(kind: TradeKind): boolean {
  return kind === "merger" || kind === "spin_off";
}

/** For an account that chooses its lots: each lot held, and how many shares to take. */
function LotChooser(props: {
  t: Translate;
  locale: string;
  preview: TradePreviewView;
  security: CommodityView;
  taken: Record<string, string>;
  onChange: (lots: Record<string, string>) => void;
}) {
  const { t, locale, preview } = props;
  if (preview.openLots.length === 0) {
    return null;
  }
  return (
    <section className="trade-lots">
      <h3>{t("trade.lots.title")}</h3>
      <p className="field-hint">{t("trade.lots.hint")}</p>
      <table className="table">
        <caption className="sr-only">{t("trade.lots.caption")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("trade.lots.acquired")}</th>
            <th scope="col" className="num">
              {t("trade.lots.left")}
            </th>
            <th scope="col" className="num">
              {t("trade.lots.cost")}
            </th>
            <th scope="col" className="num">
              {t("trade.lots.take")}
            </th>
          </tr>
        </thead>
        <tbody>
          {preview.openLots.map((lot) => (
            <tr key={lot.lot}>
              <td>{formatDate(lot.acquired, locale)}</td>
              <td className="num">
                <Figure amount={lot.shares} commodity={props.security} />
              </td>
              <td className="num">
                <Figure amount={lot.cost} commodity={lot.currency} />
              </td>
              <td className="num">
                <input
                  type="text"
                  inputMode="decimal"
                  autoComplete="off"
                  className="trade-take"
                  aria-label={t("trade.lots.takeFrom", {
                    date: formatDate(lot.acquired, locale),
                  })}
                  value={props.taken[lot.lot] ?? ""}
                  onChange={(event) =>
                    props.onChange({ ...props.taken, [lot.lot]: event.target.value })
                  }
                />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function totalLabel(t: Translate, kind: TradeKind): string {
  switch (kind) {
    case "dividend":
      return t("trade.amount.dividend");
    case "return_of_capital":
      return t("trade.amount.capital");
    case "opening":
      return t("trade.amount.opening");
    case "reinvest":
      return t("trade.amount.reinvest");
    default:
      return t("trade.total");
  }
}

/** The accounts each field offers. */
interface Choices {
  /** Accounts holding money: where a trade's money comes from or goes to. */
  money: AccountView[];
  income: AccountView[];
  expense: AccountView[];
  equity: AccountView[];
  /** Other accounts holding the same security: where shares can move to. */
  sameSecurity: AccountView[];
  /** Accounts holding another security: where a merger's or spin-off's new shares go. */
  otherSecurity: AccountView[];
  /** The money account beside the security's, where there is one. */
  nearby: string;
}

function accountChoices(
  accounts: readonly AccountView[],
  account: AccountView,
  initial: TradeInput | null,
): Choices {
  // A trade being changed keeps the accounts it has, one closed since among them.
  const postable = offeredAccounts(accounts, {
    chosen: [initial?.cash, initial?.income, initial?.withheldAccount, initial?.toAccount].flatMap(
      (id) => id ?? [],
    ),
  });
  const holdsMoney = (candidate: AccountView) => candidate.commodity.kind === "currency";
  const money = postable.filter(
    (candidate) =>
      holdsMoney(candidate) && (candidate.kind === "asset" || candidate.kind === "liability"),
  );
  // The money nearest the security's account: beside it, or beside the group it is in, and
  // so on up, as a brokerage's cash usually sits beside its holdings.
  const parentOf = new Map(accounts.map((candidate) => [candidate.id, candidate.parentId]));
  let nearby = "";
  let parent = account.parentId;
  while (parent !== null && nearby === "") {
    const above = parent;
    nearby = money.find((candidate) => candidate.parentId === above)?.id ?? "";
    parent = parentOf.get(above) ?? null;
  }
  if (nearby === "") {
    nearby = money[0]?.id ?? "";
  }
  return {
    money,
    income: postable.filter((candidate) => holdsMoney(candidate) && candidate.kind === "income"),
    expense: postable.filter((candidate) => holdsMoney(candidate) && candidate.kind === "expense"),
    equity: postable.filter((candidate) => holdsMoney(candidate) && candidate.kind === "equity"),
    sameSecurity: postable.filter(
      (candidate) => candidate.commodity.id === account.commodity.id && candidate.id !== account.id,
    ),
    otherSecurity: postable.filter(
      (candidate) =>
        !holdsMoney(candidate) &&
        candidate.commodity.id !== account.commodity.id &&
        (candidate.kind === "asset" || candidate.kind === "liability"),
    ),
    nearby,
  };
}

/** The first of the accounts whose name says it is the one, or else the first. */
function likely(options: readonly AccountView[], words: RegExp): string {
  return options.find((option) => words.test(option.name))?.id ?? options[0]?.id ?? "";
}

function startingFields(
  initial: TradeInput | null,
  choices: Choices,
  accounts: readonly AccountView[],
  t: Translate,
  security: CommodityView,
): Fields {
  const locale = readerLocale();
  // A field the trade did not use may come as null as well as absent.
  const plain = (text: string | null | undefined) =>
    text == null ? "" : formatDecimal(text, locale).magnitude;
  const fresh: Fields = {
    kind: "buy",
    date: today(),
    acquired: "",
    shares: "",
    price: "",
    total: "",
    fees: "",
    cash: choices.nearby,
    income: likely(choices.income, /dividend/i),
    withheld: "",
    withheldAccount: likely(choices.expense, /tax/i),
    toAccount: choices.sameSecurity[0]?.id ?? "",
    ratioNew: "",
    ratioOld: "",
    costShare: "",
    description: "",
    memo: "",
    lots: {},
  };
  if (initial === null) {
    return fresh;
  }
  const fields: Fields = {
    ...fresh,
    kind: initial.kind,
    date: initial.date,
    acquired: initial.acquired ?? "",
    shares: plain(initial.shares),
    price: plain(initial.price),
    total: plain(initial.total),
    fees: plain(initial.fees),
    cash: initial.cash ?? fresh.cash,
    income: initial.income ?? fresh.income,
    withheld: plain(initial.withheld),
    withheldAccount: initial.withheldAccount ?? fresh.withheldAccount,
    toAccount: initial.toAccount ?? fresh.toAccount,
    ratioNew: initial.ratioNew ?? "",
    ratioOld: initial.ratioOld ?? "",
    costShare: plain(initial.costShare),
    memo: initial.memo ?? "",
    lots: Object.fromEntries(initial.lots.map((choice) => [choice.lot, plain(choice.shares)])),
  };
  // A description made for the trade is made again as its figures change; one typed stays.
  const into = accounts.find((candidate) => candidate.id === fields.toAccount)?.commodity;
  const made = madeDescription(
    t,
    describing(fields, initial.shares ?? null, into),
    security,
    locale,
  );
  fields.description = initial.description === made ? "" : (initial.description ?? "");
  return fields;
}

/**
 * A change of kind keeps what still applies. An opening position is set against equity; a
 * move's shares go to an account holding the same security, a merger's or spin-off's to one
 * holding another.
 */
function withKind(fields: Fields, kind: TradeKind, choices: Choices): Partial<Fields> {
  const cash =
    kind === "opening"
      ? likely(choices.equity, /opening/i)
      : fields.kind === "opening"
        ? choices.nearby
        : fields.cash;
  const options = kind === "move" ? choices.sameSecurity : choices.otherSecurity;
  const toAccount = options.some((option) => option.id === fields.toAccount)
    ? fields.toAccount
    : (options[0]?.id ?? "");
  // Shares of one security are not shares of another.
  const shares = receivesOther(kind) === receivesOther(fields.kind) ? fields.shares : "";
  return { kind, cash, toAccount, shares, lots: {} };
}

/** The currency of the trade's money: that of the account it comes from or goes to. */
function moneyOf(fields: Fields, accounts: readonly AccountView[]): CommodityView | null {
  const id = fields.kind === "reinvest" ? fields.income : fields.cash;
  return accounts.find((candidate) => candidate.id === id)?.commodity ?? null;
}

interface Read {
  shares: string | null;
  price: string | null;
  total: string | null;
  fees: string | null;
  withheld: string | null;
  costShare: string | null;
  lots: { lot: string; shares: string }[];
  /** The fields whose figures could not be read. */
  unreadable: (keyof Fields)[];
}

/**
 * The typed figures in the engine's canonical form. Empty fields are left out. Shares are
 * counted in the places of the security they are of: for a merger or spin-off, the new one.
 */
function readFields(
  fields: Fields,
  security: CommodityView,
  money: CommodityView | null,
  locale: string,
): Read {
  const unreadable: (keyof Fields)[] = [];
  const places = money?.scale ?? 2;
  const one = (name: keyof Fields, text: string, scale: number): string | null => {
    if (text.trim() === "") {
      return null;
    }
    const value = evaluateFigure(text, scale, locale);
    if (value === null) {
      unreadable.push(name);
    }
    return value;
  };
  const lots: { lot: string; shares: string }[] = [];
  for (const [lot, text] of Object.entries(fields.lots)) {
    const shares = one("lots", text, security.scale);
    if (shares !== null) {
      lots.push({ lot, shares });
    }
  }
  const price = one("price", fields.price, PRICE_PLACES);
  const costShare = one("costShare", fields.costShare, PRICE_PLACES);
  return {
    costShare: costShare === null ? null : withoutTrailingZeros(costShare),
    shares: one("shares", fields.shares, security.scale),
    // A price keeps the places it was given with, not the twelve it may have.
    price: price === null ? null : withoutTrailingZeros(price),
    total: one("total", fields.total, places),
    fees: one("fees", fields.fees, places),
    withheld: one("withheld", fields.withheld, places),
    lots,
    unreadable,
  };
}

/** The trade as the engine takes it: only what its kind uses. */
function inputOf(
  fields: Fields,
  read: Read,
  account: AccountView,
  t: Translate,
  security: CommodityView,
  received: CommodityView | null,
): TradeInput {
  const kind = fields.kind;
  const locale = readerLocale();
  const input: TradeInput = {
    kind,
    date: fields.date,
    account: account.id,
    lots: [],
    description:
      fields.description.trim() ||
      madeDescription(t, describing(fields, read.shares, received ?? undefined), security, locale),
  };
  const set = <Key extends keyof TradeInput>(key: Key, value: TradeInput[Key] | null | "") => {
    if (value !== null && value !== "" && value !== undefined) {
      input[key] = value;
    }
  };
  if (kind !== "dividend" && kind !== "return_of_capital" && kind !== "split") {
    set("shares", read.shares);
  }
  if (kind === "buy" || kind === "sell" || kind === "reinvest" || kind === "opening") {
    // A total, where given, is the figure; the price is then only for show.
    if (read.total !== null) {
      set("total", read.total);
    } else {
      set("price", read.price);
    }
  } else if (kind === "merger") {
    // The new shares' price sets the part of the cost any cash takes.
    set("price", read.price);
    set("total", read.total);
  } else if (kind !== "move" && kind !== "spin_off") {
    set("total", read.total);
  }
  if (kind === "buy" || kind === "sell") {
    set("fees", read.fees);
  }
  // A split or merger pays money only where it pays cash.
  const paying = kind === "split" || kind === "merger" ? read.total !== null : true;
  if (kind !== "move" && kind !== "reinvest" && kind !== "spin_off" && paying) {
    set("cash", fields.cash);
  }
  if (kind === "dividend" || kind === "reinvest") {
    set("income", fields.income);
    if (read.withheld !== null && !/^0*\.?0*$/.test(read.withheld)) {
      set("withheld", read.withheld);
      set("withheldAccount", fields.withheldAccount);
    }
  }
  if (kind === "move" || receivesOther(kind)) {
    set("toAccount", fields.toAccount);
  }
  if (kind === "split") {
    set("ratioNew", fields.ratioNew.trim());
    set("ratioOld", fields.ratioOld.trim());
  }
  if (kind === "spin_off") {
    set("costShare", read.costShare);
  }
  if (kind === "opening") {
    set("acquired", fields.acquired);
  }
  if (kind === "sell" || kind === "move") {
    input.lots = read.lots.filter((choice) => !/^0*\.?0*$/.test(choice.shares));
  }
  set("memo", fields.memo.trim());
  return input;
}

/** Canonical decimal text without the zeros that end its decimals: 187.450000 is 187.45. */
function withoutTrailingZeros(text: string): string {
  return text.includes(".") ? text.replace(/0+$/, "").replace(/\.$/, "") : text;
}

/** What a made description says: the kind, the shares, a split's ratio, the new security. */
interface Describing {
  kind: TradeKind;
  shares: string | null;
  ratioNew: string;
  ratioOld: string;
  /** The code of the security a merger or spin-off brings. */
  into: string;
}

function describing(
  fields: Fields,
  shares: string | null,
  into: CommodityView | undefined,
): Describing {
  return {
    kind: fields.kind,
    shares,
    ratioNew: fields.ratioNew.trim(),
    ratioOld: fields.ratioOld.trim(),
    into: into?.code ?? "",
  };
}

/** The description a trade gets when none is typed. */
function madeDescription(
  t: Translate,
  made: Describing,
  security: CommodityView,
  locale: string,
): string {
  const count =
    made.shares === null ? "" : trimmed(formatDecimal(made.shares, locale).magnitude, locale);
  return t(`trade.made.${made.kind}` as MessageId, {
    shares: count,
    code: security.code,
    new: made.ratioNew,
    old: made.ratioOld,
    into: made.into,
  });
}

/** A number of shares as a person reads it: 10, not 10.0000; below nought in brackets. */
function shareCount(text: string, locale: string): string {
  const shown = formatDecimal(text, locale);
  const count = trimmed(shown.magnitude, locale);
  return shown.negative ? `(${count})` : count;
}

/** A figure without the zeros that end its decimals. */
function trimmed(text: string, locale: string): string {
  const decimal = new Intl.NumberFormat(locale).format(1.5).charAt(1);
  if (!text.includes(decimal)) {
    return text;
  }
  const cut = text.replace(/0+$/, "");
  return cut.endsWith(decimal) ? cut.slice(0, -1) : cut;
}

/** The kind's own words, for the register. */
export function tradeWord(t: Translate, kind: TradeKind): string {
  return t(`trade.kind.${kind}` as MessageId);
}
