// Adding an account, and changing one: its name, what it is inside, its type and what it holds,
// and what is in it to begin with. What it is inside suggests its type and currency, and its type
// suggests what it is inside, so a new one usually needs a name and nothing more.
//
// One the book has already can be closed, opened again or deleted at the foot. Where something
// stands in the way, the drawer says what, and what to do about it.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useEffect, useId, useRef, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Icon } from "../../components/Icon";
import { RateField } from "../../components/RateField";
import type {
  AccountKind,
  AccountsView,
  AccountUsesView,
  AccountView,
  Command,
  CommodityView,
  CurrencyChoice,
  OpeningBalance,
} from "../../engine";
import { EngineError } from "../../engine";
import { formatAmount, readerLocale, withUnit } from "../../format/amount";
import { currencyName } from "../../format/currency";
import { entryText, evaluateFigure, listOf, rateFrom, today, tooLarge } from "../../format/entry";
import { describeUses, useT } from "../../i18n";
import { SelectField, TextArea, TextField } from "../business/ContactDrawer";
import { DrawerHead, ProblemNote, SideDrawer } from "../business/parts";
import {
  type AccountStart,
  childrenOf,
  goTogether,
  heldAs,
  lastShown,
  reportsLosing,
  standsAfter,
  startFrom,
  usualParent,
  withThoseInside,
} from "./account";
import { MONEY_KINDS, offeredAccounts } from "./offered";
import { ACCOUNT_KINDS } from "./tree";

/** What the drawer is open for: an account to change, or a new one, with what was typed where it
 * was wanted and the type it probably has. */
export type AccountTarget = { account: string } | { typed: string; likely: AccountKind };

/** What came of it: the account made, where one was, or that the account is gone. */
export interface AccountOutcome {
  made?: AccountView;
  deleted?: boolean;
}

interface Ends {
  onClose: () => void;
  /** Once something is done: what, in words, and what came of it. */
  onDone: (said: string, outcome: AccountOutcome) => void;
}

export function AccountDrawer(props: Ends & { target: AccountTarget | null }) {
  return (
    <SideDrawer isOpen={props.target !== null} onClose={props.onClose} wide>
      {props.target && <AccountPanel {...props} target={props.target} />}
    </SideDrawer>
  );
}

/** Asks for what the form needs, and draws it once that has come. */
function AccountPanel(props: Ends & { target: AccountTarget }) {
  const { target } = props;
  const engine = useEngine();
  const t = useT();
  const id = "account" in target ? target.account : "";
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const currencies = useQuery({ queryKey: keys.currencies, queryFn: () => engine.currencies() });
  const securities = useQuery({ queryKey: keys.securities, queryFn: () => engine.securities() });
  // What uses an account cannot be asked once it is deleted, and the book says that it has changed
  // before the drawer hears that this is done.
  const [going, setGoing] = useState(false);
  const uses = useQuery({
    queryKey: keys.accountUses(id),
    queryFn: () => engine.accountUses(id),
    enabled: id !== "" && !going,
    // Asked for afresh each time, since what uses an account says what can be done to it.
    gcTime: 0,
  });

  // The account as it was when the drawer opened, which what is typed is measured against. Once
  // it is deleted the book has it no more, but its drawer is there until it has closed.
  const found = accounts.data?.accounts.find((account) => account.id === id);
  const [account, setAccount] = useState(found);
  if (account === undefined && found !== undefined) {
    setAccount(found);
  }

  const failed = [accounts, currencies, securities, uses].find(
    (answer) => answer.isError && answer.data === undefined,
  );
  let form: ReactNode = (
    <p className="sr-only" role="status">
      {t("app.loading")}
    </p>
  );
  if (failed) {
    form = (
      <div className="body">
        <ProblemNote problem={failed.error} />
      </div>
    );
  } else if (accounts.data && currencies.data && securities.data) {
    const known = {
      accounts: accounts.data.accounts,
      base: accounts.data.baseCurrency,
      currencies: currencies.data,
      securities: securities.data.securities.map((security) => security.commodity),
      onClose: props.onClose,
      onDone: props.onDone,
      onDeleting: setGoing,
    };
    if (!("account" in target)) {
      const start = startFrom(target.typed, target.likely, known.accounts);
      form = <AccountForm {...known} start={start} editing={null} />;
    } else if (account && uses.data) {
      const start = { name: account.name, parent: account.parentId ?? "", kind: account.kind };
      form = <AccountForm {...known} start={start} editing={{ account, uses: uses.data }} />;
    }
  }
  return (
    <>
      <DrawerHead
        title={
          id === ""
            ? t("accountDrawer.title.new")
            : t("accountDrawer.title.edit", { account: account?.name ?? "" })
        }
        onClose={props.onClose}
      />
      {form}
    </>
  );
}

function AccountForm(
  props: Ends & {
    start: AccountStart;
    /** The account being changed, as it was when the drawer opened, and what uses it now. */
    editing: { account: AccountView; uses: AccountUsesView } | null;
    accounts: readonly AccountView[];
    base: CommodityView;
    currencies: readonly CurrencyChoice[];
    securities: readonly CommodityView[];
    /** Hears that the account is being deleted, or is to stay after all. */
    onDeleting(deleting: boolean): void;
  },
) {
  const { accounts, base, editing, securities, start } = props;
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const groupHintId = useId();

  const [name, setName] = useState(start.name);
  const [parent, setParent] = useState(start.parent);
  const [kind, setKind] = useState(start.kind);
  // What a person chose stays as it is; what they did not follows what they did.
  const [byHand, setByHand] = useState({ parent: editing !== null, kind: editing !== null });
  const [holding, setHolding] = useState(editing ? heldAs(editing.account.commodity) : null);
  const [groups, setGroups] = useState(editing?.account.placeholder ?? false);
  const [opening, setOpening] = useState("");
  const [openingDate, setOpeningDate] = useState(today);
  const [rateText, setRateText] = useState<string | null>(null);
  const [code, setCode] = useState(editing?.account.code ?? "");
  const [place, setPlace] = useState<string | null>(null);
  const [description, setDescription] = useState(editing?.uses.description ?? "");
  const [notes, setNotes] = useState(editing?.uses.notes ?? "");
  const [before] = useState({ code, description, notes });
  const [inside] = useState(() =>
    editing
      ? accounts.filter((one) => withThoseInside(accounts, editing.account.id).has(one.id))
      : [],
  );

  const [problem, setProblem] = useState<unknown>(null);
  const [told, setTold] = useState<"closing" | "deleting" | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);

  // --- what it is inside, its type and what it holds ---------------------------------------

  const fixed = editing?.uses.fixed ?? false;
  const above = accounts.find((account) => account.id === parent);
  const parents = offeredAccounts(accounts, {
    groups: true,
    // One in use keeps its type, so it stays among accounts that type can be inside.
    kinds: fixed ? ACCOUNT_KINDS.filter((other) => goTogether(other, kind)) : undefined,
    chosen: [start.parent],
  }).filter((account) => !inside.some((one) => one.id === account.id));

  function chooseParent(id: string) {
    const next = accounts.find((account) => account.id === id);
    setParent(id);
    setPlace(null);
    setByHand((current) => ({ ...current, parent: true }));
    if (next && (!byHand.kind || !goTogether(kind, next.kind))) {
      takeKind(next.kind);
    }
  }

  function chooseKind(next: AccountKind) {
    takeKind(next);
    setByHand((current) => ({ ...current, kind: true }));
    if (!byHand.parent || (above && !goTogether(next, above.kind))) {
      setParent(usualParent(next, accounts));
      setPlace(null);
    }
  }

  function takeKind(next: AccountKind) {
    setKind(next);
    // Only something held or owed can be shares.
    if (!MONEY_KINDS.includes(next) && securities.some((security) => security.id === holding)) {
      setHolding(null);
    }
  }

  const held = holding ?? (above?.commodity.kind === "currency" ? above.commodity.code : base.code);
  const inBook = [
    ...new Map(
      [base, ...accounts.map((account) => account.commodity)]
        .filter((commodity) => commodity.kind !== "security")
        .map((commodity) => [heldAs(commodity), commodity]),
    ).values(),
  ];
  const others = props.currencies.filter(
    (choice) => !inBook.some((commodity) => commodity.code === choice.code),
  );
  const currency: CurrencyChoice | undefined =
    inBook.find((commodity) => commodity.kind === "currency" && commodity.code === held) ??
    others.find((choice) => choice.code === held);
  const shares = MONEY_KINDS.includes(kind) ? securities : [];
  const nameOf = (commodity: CommodityView) =>
    `${commodity.code} · ${
      commodity.kind === "currency" ? currencyName(locale, commodity) : commodity.name
    }`;

  // --- what is in it to begin with -----------------------------------------------------------

  const opens = !editing && !groups && MONEY_KINDS.includes(kind) && currency !== undefined;
  const foreign = opens && opening.trim() !== "" && held !== base.code;
  const rate = useQuery({
    queryKey: keys.dayRate(held, openingDate),
    queryFn: () => engine.dayRate({ currency: held, date: openingDate }),
    enabled: foreign && openingDate !== "",
  });
  // Empty for the day's own rate, and null where it cannot be read.
  const typedRate = foreign && rateText !== null ? rateFrom(rateText, locale) : "";

  function openingBalance(): OpeningBalance | null {
    if (!opens || !currency || opening.trim() === "") {
      return null;
    }
    const amount = evaluateFigure(opening, currency.scale, locale);
    if (amount === null || tooLarge(amount, currency.scale)) {
      throw new EngineError({
        code: amount === null ? "amount.invalid" : "amount.overflow",
        message: "the opening balance cannot be kept",
        details: { text: opening.trim() },
      });
    }
    return { amount, date: openingDate, ...(typedRate ? { rate: typedRate } : {}) };
  }

  // --- where it stands -----------------------------------------------------------------------

  const beside = childrenOf(accounts, parent).filter(
    (account) => account.id !== editing?.account.id,
  );
  // One that is new here goes last, as the engine puts it.
  const stands =
    editing && parent === start.parent ? standsAfter(editing.account, accounts) : lastShown(beside);
  const after = place ?? stands;

  // --- what another name would do to saved reports -------------------------------------------

  const path = `${above ? `${above.path}:` : ""}${name.trim()}`;
  const losing =
    editing && name.trim() !== "" && path !== editing.account.path
      ? reportsLosing(
          editing.uses.reports,
          inside.map((account) => account.path),
          editing.account.path,
          path,
        )
      : [];

  // --- saving, closing, opening again and deleting -------------------------------------------

  /** What the form asks for, or nothing where it changes nothing. */
  function asked(): Command | null {
    const position =
      after === stands ? {} : { position: beside.findIndex((account) => account.id === after) + 1 };
    if (!editing) {
      const balance = openingBalance();
      return {
        type: "createAccount",
        name: name.trim(),
        ...(parent === "" ? {} : { parent }),
        kind,
        commodity: held,
        ...(code.trim() === "" ? {} : { code: code.trim() }),
        placeholder: groups,
        ...(description.trim() === "" ? {} : { description: description.trim() }),
        ...(notes.trim() === "" ? {} : { notes }),
        ...position,
        ...(balance ? { opening: balance } : {}),
      };
    }
    const { account } = editing;
    const where = { ...(parent === start.parent ? {} : { parent }), ...position };
    const what = {
      ...(name.trim() === account.name ? {} : { name: name.trim() }),
      ...(code === before.code ? {} : { code: code.trim() }),
      ...(description === before.description ? {} : { description: description.trim() }),
      ...(notes === before.notes ? {} : { notes }),
      ...(groups === account.placeholder ? {} : { placeholder: groups }),
      ...(kind === account.kind ? {} : { kind }),
      ...(held === heldAs(account.commodity) ? {} : { commodity: held }),
    };
    if (Object.keys(what).length > 0) {
      return { type: "editAccount", account: account.id, ...what, ...where };
    }
    return Object.keys(where).length > 0
      ? { type: "moveAccount", account: account.id, ...where }
      : null;
  }

  /** Saves what was changed, then does what else is asked, so that nothing typed is lost. */
  async function carryOut(then: Command | null, said: string) {
    setProblem(null);
    setTold(null);
    setBusy(true);
    try {
      const commands = [asked(), then].filter((command) => command !== null);
      let made = "";
      for (const command of commands) {
        const { result } = await engine.dispatch(command);
        if (result.type === "accountCreated") {
          made = result.id;
        }
      }
      if (commands.length > 0) {
        await queryClient.invalidateQueries({ queryKey: keys.book });
        const view = queryClient
          .getQueryData<AccountsView>(keys.accounts)
          ?.accounts.find((account) => account.id === made);
        props.onDone(said, view ? { made: view } : {});
      }
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  function save(event: FormEvent) {
    event.preventDefault();
    const said = editing ? "accountDrawer.saved" : "accountDrawer.added";
    void carryOut(null, t(said, { account: name.trim() }));
  }

  /** What stands in the way of closing it, a sentence for each. */
  const obstacles: string[] = [];
  if (editing && editing.uses.holds !== null) {
    const { commodity } = editing.account;
    const amount = formatAmount(editing.uses.holds, commodity, { locale, withSymbol: true }).text;
    obstacles.push(
      t("accountDrawer.close.holds", {
        amount: commodity.kind === "currency" ? amount : withUnit(amount, commodity.code),
      }),
    );
  }
  if (editing && editing.uses.blocks.length > 0) {
    obstacles.push(t("accountDrawer.close.needed", { uses: describeUses(t, editing.uses.blocks) }));
  }

  function close(id: string) {
    if (obstacles.length > 0) {
      setTold("closing");
      return;
    }
    const said = t("accountDrawer.done.closed", { account: name.trim() });
    void carryOut({ type: "closeAccount", account: id }, said);
  }

  async function remove(account: AccountView) {
    setConfirming(false);
    setProblem(null);
    setBusy(true);
    props.onDeleting(true);
    try {
      await engine.dispatch({ type: "deleteAccount", account: account.id });
      // The page behind may be this account's own, so it hears before anything is asked again.
      props.onDone(t("accountDrawer.done.deleted", { account: account.name }), { deleted: true });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      props.onClose();
    } catch (error) {
      props.onDeleting(false);
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  const closed = editing?.account.hidden ?? false;
  const canGroup = editing?.uses.canGroup ?? true;

  return (
    <>
      <form id={formId} className="body" onSubmit={save}>
        {closed && (
          <p className="account-closed-note">
            <Icon name="none" />
            <span>{t("accountDrawer.closed")}</span>
          </p>
        )}
        <TextField
          label={t("accountDrawer.name")}
          value={name}
          onChange={setName}
          required
          autoFocus
        />
        <SelectField label={t("accountDrawer.inside")} value={parent} onChange={chooseParent}>
          <option value="">{t("accountDrawer.inside.top")}</option>
          {parents.map((account) => (
            <option key={account.id} value={account.id}>
              {account.path}
            </option>
          ))}
        </SelectField>
        {losing.length > 0 && (
          <div className="banner banner-warning" role="status">
            <Icon name="warning" />
            <span>
              {t("accountDrawer.reports", {
                count: losing.length,
                reports: listOf(
                  losing.map((report) => report.name),
                  locale,
                ),
              })}
            </span>
          </div>
        )}

        {editing && fixed ? (
          <>
            <div className="trade-row">
              <Fact label={t("accountDrawer.kind")}>
                {t(`accountDrawer.kind.${kind}` as const)}
              </Fact>
              <Fact
                label={t(
                  editing.account.commodity.kind === "security"
                    ? "accountDrawer.security"
                    : "accountDrawer.currency",
                )}
              >
                {nameOf(editing.account.commodity)}
              </Fact>
            </div>
            <p className="field-hint">
              {t("accountDrawer.fixed", { uses: describeUses(t, editing.uses.uses) })}
            </p>
          </>
        ) : (
          <div className="trade-row">
            <SelectField
              label={t("accountDrawer.kind")}
              value={kind}
              onChange={(next) => chooseKind(next as AccountKind)}
              hint={t(`accountDrawer.kind.${kind}.hint` as const)}
            >
              {ACCOUNT_KINDS.map((one) => (
                <option key={one} value={one}>
                  {t(`accountDrawer.kind.${one}` as const)}
                </option>
              ))}
            </SelectField>
            <SelectField
              label={t(shares.length > 0 ? "accountDrawer.holds" : "accountDrawer.currency")}
              value={held}
              onChange={setHolding}
            >
              <optgroup label={t("accountDrawer.holds.book")}>
                {inBook.map((commodity) => (
                  <option key={heldAs(commodity)} value={heldAs(commodity)}>
                    {nameOf(commodity)}
                  </option>
                ))}
              </optgroup>
              {shares.length > 0 && (
                <optgroup label={t("accountDrawer.holds.securities")}>
                  {shares.map((security) => (
                    <option key={security.id} value={security.id}>
                      {nameOf(security)}
                    </option>
                  ))}
                </optgroup>
              )}
              <optgroup label={t("accountDrawer.holds.other")}>
                {others.map((choice) => (
                  <option key={choice.code} value={choice.code}>
                    {choice.code} · {currencyName(locale, choice)}
                  </option>
                ))}
              </optgroup>
            </SelectField>
          </div>
        )}

        <div>
          <label className="check">
            <input
              type="checkbox"
              checked={groups}
              disabled={!canGroup}
              aria-describedby={groupHintId}
              onChange={(event) => setGroups(event.target.checked)}
            />
            <span>{t("accountDrawer.group")}</span>
          </label>
          <p id={groupHintId} className="field-hint check-hint">
            {t(canGroup ? "accountDrawer.group.hint" : "accountDrawer.group.cannot")}
          </p>
        </div>

        {opens && (
          <div className="trade-row">
            <TextField
              label={t("accountDrawer.opening")}
              value={opening}
              onChange={setOpening}
              inputMode="decimal"
              hint={t(
                kind === "liability"
                  ? "accountDrawer.opening.liability"
                  : "accountDrawer.opening.asset",
              )}
            />
            <TextField
              label={t("accountDrawer.opening.date")}
              type="date"
              value={openingDate}
              onChange={setOpeningDate}
              required={opening.trim() !== ""}
            />
          </div>
        )}
        {foreign && (
          <RateField
            from={held}
            to={base.code}
            value={rateText ?? (rate.data?.rate ? entryText(rate.data.rate, locale) : "")}
            onChange={setRateText}
          />
        )}

        <details
          className="drawer-more"
          // Unfolded from the start where something is written there already.
          open={before.code !== "" || before.description !== "" || before.notes !== ""}
        >
          <summary>
            <span className="drawer-more-mark">
              <Icon name="chevron" />
            </span>
            {t("accountDrawer.more")}
          </summary>
          <div className="drawer-more-body">
            <div className="trade-row">
              <TextField
                label={t("accountDrawer.code")}
                value={code}
                onChange={setCode}
                hint={t("accountDrawer.code.hint")}
              />
              {beside.some((account) => account.listed) && (
                <SelectField label={t("accountDrawer.place")} value={after} onChange={setPlace}>
                  <option value="">{t("accountDrawer.place.first")}</option>
                  {beside
                    .filter((account) => account.listed)
                    .map((account) => (
                      <option key={account.id} value={account.id}>
                        {t("accountDrawer.place.after", { account: account.name })}
                      </option>
                    ))}
                </SelectField>
              )}
            </div>
            <TextField
              label={t("accountDrawer.description")}
              value={description}
              onChange={setDescription}
            />
            <TextArea label={t("accountDrawer.notes")} value={notes} onChange={setNotes} />
          </div>
        </details>

        {editing && told !== null && (
          <Told key={told}>
            {told === "deleting" && (
              <p>{t("accountDrawer.delete.used", { uses: describeUses(t, editing.uses.uses) })}</p>
            )}
            {told === "deleting" && closed ? (
              <p>{t("accountDrawer.delete.closed")}</p>
            ) : obstacles.length > 0 ? (
              obstacles.map((obstacle) => <p key={obstacle}>{obstacle}</p>)
            ) : (
              <>
                <p>{t("accountDrawer.delete.instead")}</p>
                <button
                  type="button"
                  className="btn"
                  disabled={busy}
                  onClick={() => close(editing.account.id)}
                >
                  {t("accountDrawer.delete.close")}
                </button>
              </>
            )}
          </Told>
        )}
        <ProblemNote problem={problem} />
      </form>

      <footer className="line-drawer-actions">
        <button
          type="submit"
          form={formId}
          className="btn btn-primary"
          disabled={busy || typedRate === null}
        >
          {t(editing ? "accountDrawer.save" : "accountDrawer.add")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("accountDrawer.cancel")}
        </button>
        {editing && (
          <>
            <span className="grow" />
            <button
              type="button"
              className="btn"
              disabled={busy}
              onClick={() => {
                const { id } = editing.account;
                if (closed) {
                  const said = t("accountDrawer.done.reopened", { account: name.trim() });
                  void carryOut({ type: "reopenAccount", account: id }, said);
                } else {
                  close(id);
                }
              }}
            >
              {t(closed ? "accountDrawer.reopen" : "accountDrawer.close")}
            </button>
            <button
              type="button"
              className="btn btn-danger"
              disabled={busy}
              onClick={() => {
                if (editing.uses.uses.length > 0) {
                  setTold("deleting");
                } else {
                  setConfirming(true);
                }
              }}
            >
              {t("accountDrawer.delete")}
            </button>
          </>
        )}
      </footer>
      {editing && (
        <ConfirmDialog
          isOpen={confirming}
          title={t("accountDrawer.confirm.title", { account: editing.account.name })}
          body={t("accountDrawer.confirm.body")}
          confirmLabel={t("accountDrawer.delete")}
          cancelLabel={t("accountDrawer.confirm.keep")}
          onConfirm={() => void remove(editing.account)}
          onCancel={() => setConfirming(false)}
        />
      )}
    </>
  );
}

/** Something that cannot be changed, where its field would be: read, not greyed out. */
function Fact(props: { label: string; children: ReactNode }) {
  return (
    <div className="field">
      <span className="field-label">{props.label}</span>
      <span>{props.children}</span>
    </div>
  );
}

/** Why something cannot be done yet, at the foot of the form and brought into view. */
function Told(props: { children: ReactNode }) {
  const note = useRef<HTMLDivElement>(null);
  useEffect(() => {
    note.current?.scrollIntoView?.({ block: "nearest" });
  }, []);
  return (
    <div ref={note} className="banner banner-warning" role="alert">
      <Icon name="warning" />
      <div className="account-told">{props.children}</div>
    </div>
  );
}
