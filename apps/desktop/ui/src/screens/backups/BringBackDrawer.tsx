// Making a book from a copy, as after a computer was lost: where the book is to go, and the books
// whose copies were found in the folder that was chosen, each with its copies. The copies are only
// read.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { ProgressBar } from "../../components/ProgressBar";
import { WithPath } from "../../components/Words";
import type { BackupView, FoundBackups, FoundBook, Progress } from "../../engine";
import { describeError, useT } from "../../i18n";
import { PlaceForBook, useWhereItGoes } from "../places/WhereItGoes";
import { CopyChoices } from "./CopyChoices";
import type { Returned } from "./ReturnedDrawer";
import { canChoose } from "./words";

interface Chosen {
  book: FoundBook;
  copy: BackupView;
}

/** The latest copy that can be used, of the first book that has one. */
function firstChoice(books: readonly FoundBook[]): Chosen | undefined {
  for (const book of books) {
    const copy = book.copies.find(canChoose);
    if (copy) {
      return { book, copy };
    }
  }
  return undefined;
}

export function BringBackDrawer(props: {
  /** What was found, or null while nothing has been looked for. */
  found: FoundBackups | null;
  onClose: () => void;
  /** Asks for another folder to look in. */
  onLookAgain: () => void;
  isLooking: boolean;
  /** Why the last folder could not be looked in, if it could not. */
  failure: unknown;
}) {
  const [busy, setBusy] = useState(false);
  const { found } = props;
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={found !== null}
      isDismissable={!busy}
      isKeyboardDismissDisabled={busy}
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer copies-drawer">
          {found && <BringBack key={found.folder} {...props} found={found} onBusy={setBusy} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function BringBack(props: {
  found: FoundBackups;
  onClose: () => void;
  onLookAgain: () => void;
  isLooking: boolean;
  failure: unknown;
  onBusy: (busy: boolean) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const group = useId();
  const saying = useId();
  const { found } = props;
  const [chosen, setChosen] = useState(() => firstChoice(found.books));
  const [progress, setProgress] = useState<Progress | null>(null);
  const where = useWhereItGoes(true);
  const { place } = where;

  const bring = useMutation({
    mutationFn: ({ book, copy, to }: Chosen & { to: string }) =>
      engine.bringBackBook({ folder: book.folder, name: copy.name }, to),
    onMutate: () => {
      setProgress(null);
      props.onBusy(true);
    },
    onSuccess: ({ session, ...came }, { book, copy }) => {
      const returned: Returned = { way: "brought", name: book.name, copy, ...came };
      queryClient.setQueryData(keys.returned, returned);
      queryClient.removeQueries({ queryKey: keys.book });
      queryClient.setQueryData(keys.session, session);
      props.onClose();
    },
    onSettled: () => props.onBusy(false),
  });
  const bringing = bring.isPending;
  useEffect(() => (bringing ? engine.onBringingBack(setProgress) : undefined), [engine, bringing]);
  const busy = bringing || props.isLooking || where.isChoosing;
  const failure = bring.error ?? props.failure;

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("welcome.bringBack")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("bringBack.close")}
          disabled={bringing}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <div className="body">
        {found.books.length === 0 ? (
          <>
            <p className="status keeping-folder">
              <Icon name="none" />
              <span>
                <WithPath text={t("bringBack.none", { folder: found.folder })} />
              </span>
            </p>
            <p>{t("bringBack.none.hint")}</p>
          </>
        ) : (
          <>
            <p className="status keeping-folder">
              <Icon name="folder" />
              <span>
                <WithPath text={t("bringBack.found", { folder: found.folder })} />
              </span>
            </p>
            <div className="keeping-actions">
              <button type="button" className="btn" {...oneAtATime(busy, props.onLookAgain)}>
                {t("bringBack.look")}
              </button>
            </div>
            {/* Before the copies, as there may be many, and a warning is to be seen. */}
            <PlaceForBook where={where} isBusy={bringing || props.isLooking} />
            <p>{t("bringBack.hint")}</p>
            {found.books.map((book) => (
              <CopyChoices
                key={book.folder}
                legend={t("bringBack.book", { name: book.name, count: book.documents })}
                copies={book.copies}
                chosen={chosen?.book.folder === book.folder ? chosen.copy.name : undefined}
                onChoose={(copy) => setChosen({ book, copy })}
                group={group}
                isDisabled={busy}
              />
            ))}
          </>
        )}
      </div>
      <footer>
        {failure ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, failure)}</span>
          </div>
        ) : null}
        <p id={saying} role="status">
          {bringing
            ? t(progress === null || progress.all === 0 ? "bringBack.going" : "bringBack.documents")
            : ""}
        </p>
        {bringing && <ProgressBar labelledBy={saying} progress={progress} />}
        {found.books.length > 0 ? (
          <button
            type="button"
            className="btn btn-primary"
            disabled={chosen === undefined || place === null}
            {...oneAtATime(busy, () => {
              if (chosen && place) {
                bring.mutate({ ...chosen, to: place.folder });
              }
            })}
          >
            {t("bringBack.start")}
          </button>
        ) : (
          <button
            type="button"
            className="btn btn-primary"
            {...oneAtATime(busy, props.onLookAgain)}
          >
            {t("bringBack.look")}
          </button>
        )}
        <button type="button" className="btn" disabled={bringing} onClick={props.onClose}>
          {t("bringBack.cancel")}
        </button>
      </footer>
    </>
  );
}
