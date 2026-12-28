// Pieces the Business screens share: the drawer every form opens in, its head, a field for an
// account named by its path, and the card that asks for the business to be set up.

import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useEffect, useId, useRef } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { AccountKind, AccountRef } from "../../engine";
import { evaluateFigure } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { offeredAccounts } from "../accounts/offered";

/** A drawer at the side of the window, holding one form. */
export function SideDrawer(props: {
  isOpen: boolean;
  onClose: () => void;
  wide?: boolean;
  /** For a drawer whose table has figures typed in its rows. */
  widest?: boolean;
  children: ReactNode;
}) {
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.isOpen}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog
          className={
            props.widest ? "drawer drawer-widest" : props.wide ? "drawer drawer-wide" : "drawer"
          }
        >
          {props.isOpen && props.children}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/**
 * A drawer's head: its title, which names the dialog, and a button to close it. It is drawn
 * as soon as the drawer opens, so the dialog always has its name.
 */
export function DrawerHead(props: { title: string; onClose: () => void }) {
  const t = useT();
  return (
    <header>
      <Heading slot="title" level={2}>
        {props.title}
      </Heading>
      <button
        type="button"
        className="btn btn-ghost btn-icon"
        aria-label={t("business.close")}
        onClick={props.onClose}
      >
        <Icon name="close" />
      </button>
    </header>
  );
}

/** What went wrong, in words, with an icon. */
export function ProblemNote(props: { problem: unknown }) {
  const t = useT();
  const note = useRef<HTMLDivElement>(null);
  const { problem } = props;
  // The note sits at the foot of a long form, far below the field being looked at, so it is
  // brought into view as each problem appears: a save that was refused never seems to do
  // nothing.
  useEffect(() => {
    if (problem !== null && problem !== undefined) {
      note.current?.scrollIntoView?.({ block: "nearest" });
    }
  }, [problem]);
  if (problem === null || problem === undefined) {
    return null;
  }
  return (
    <div ref={note} className="banner banner-negative" role="alert">
      <Icon name="error" />
      <span>{describeError(t, problem)}</span>
    </div>
  );
}

/** The account that will be made for what is owed in a currency the book has none for yet: by
 * what is about to be done, or by the first invoice issued of those that repeat. */
export function NewAccountNote(props: { account: AccountRef; byTheFirst?: boolean }) {
  const t = useT();
  const { account } = props;
  return (
    <p className="banner" role="note">
      <Icon name="plus" />
      <span>
        {t(props.byTheFirst ? "owed.makes.first" : "owed.makes", {
          currency: account.commodity.code,
          account: account.path,
        })}
      </span>
    </p>
  );
}

/**
 * A field for an account, named by its full path. The book's accounts of the kinds given are
 * offered as the path is typed; a path the book does not have is made when the form is saved.
 */
export function AccountField(props: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  kinds: AccountKind[];
  example: string;
  /** Words under the field in place of the usual ones. */
  hint?: string;
}) {
  const engine = useEngine();
  const t = useT();
  const id = useId();
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  const offered = offeredAccounts(accounts.data?.accounts ?? [], { kinds: props.kinds });
  return (
    <div className="field">
      <label htmlFor={id}>{props.label}</label>
      <input
        id={id}
        type="text"
        autoComplete="off"
        spellCheck={false}
        list={`${id}-accounts`}
        aria-describedby={`${id}-hint`}
        value={props.value}
        onChange={(event) => props.onChange(event.target.value)}
      />
      <datalist id={`${id}-accounts`}>
        {offered.map((account) => (
          <option key={account.id} value={account.path} />
        ))}
      </datalist>
      <span id={`${id}-hint`} className="field-hint">
        {props.hint ?? t("business.account.hint", { example: props.example })}
      </span>
    </div>
  );
}

/** The path of an account the book has, by its id; the id itself where it is a path already. */
export function useAccountPath(): (reference: string) => string {
  const engine = useEngine();
  const accounts = useQuery({ queryKey: keys.accounts, queryFn: () => engine.accounts() });
  return (reference: string) =>
    accounts.data?.accounts.find((account) => account.id === reference)?.path ?? reference;
}

/** Shown in place of a Business tab until the business's details are given. */
export function SetUpCard(props: { onSetUp: () => void }) {
  const t = useT();
  return (
    <div className="card pattern-blocks">
      <div className="empty">
        <h3>{t("business.setUp.title")}</h3>
        <p>{t("business.setUp.body")}</p>
        <button type="button" className="btn btn-primary" onClick={props.onSetUp}>
          <Icon name="settings" />
          {t("business.setUp.action")}
        </button>
      </div>
    </div>
  );
}

/** Whether a status is active, as an icon and a word. */
export function ActiveStatus(props: {
  active: boolean;
  inactiveWords: string;
  activeWords: string;
}) {
  return props.active ? (
    <span className="status status-positive">
      <Icon name="checkCircle" size={18} />
      {props.activeWords}
    </span>
  ) : (
    <span className="status">
      <Icon name="pause" size={18} />
      {props.inactiveWords}
    </span>
  );
}

/**
 * A figure as typed, as canonical decimal text with no needless noughts: a rate, a markup.
 * Empty stays empty; null where it cannot be read.
 */
export function decimalOf(text: string, locale: string): string | null {
  if (text.trim() === "") {
    return "";
  }
  const evaluated = evaluateFigure(text, 10, locale);
  if (evaluated === null) {
    return null;
  }
  return evaluated.includes(".") ? evaluated.replace(/\.?0+$/, "") : evaluated;
}
