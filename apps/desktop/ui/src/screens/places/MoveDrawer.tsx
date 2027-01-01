// Moving the open book to another folder, with its documents and its copies: where it is, where it is
// to go, how far that has got, and in the end what became of the old folder.
//
// The book is closed for a moment at the end, and nothing can be asked of it then: so the drawer
// stays open, over everything else, until that is done. Until it comes to that, the move can be
// stopped, as it may take a while where files have to come from the cloud first.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useEffect, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { ProgressBar } from "../../components/ProgressBar";
import { useScrollStop } from "../../components/useScrollStop";
import { WithPath } from "../../components/Words";
import type { MovedBookView, Progress } from "../../engine";
import { readerLocale } from "../../format/amount";
import { describeError, useT } from "../../i18n";
import { fileSize } from "../documents/words";
import { PlaceForBook, useWhereItGoes } from "./WhereItGoes";

export function MoveDrawer(props: { isOpen: boolean; onClose: () => void }) {
  const [busy, setBusy] = useState(false);
  const [moved, setMoved] = useState<MovedBookView | null>(null);
  const { isOpen } = props;
  // The next time it is about another move.
  useEffect(() => {
    if (isOpen) {
      setMoved(null);
    }
  }, [isOpen]);
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={isOpen}
      isDismissable={!busy}
      isKeyboardDismissDisabled={busy}
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        {/* What came of it is a dialog of its own, so that it is read out as one. */}
        {moved ? (
          <Dialog key="moved" className="drawer copies-drawer">
            <Moved moved={moved} onClose={props.onClose} />
          </Dialog>
        ) : (
          <Dialog key="move" className="drawer copies-drawer">
            <Move onClose={props.onClose} onBusy={setBusy} onMoved={setMoved} />
          </Dialog>
        )}
      </Modal>
    </ModalOverlay>
  );
}

function Move(props: {
  onClose: () => void;
  onBusy: (busy: boolean) => void;
  onMoved: (moved: MovedBookView) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const saying = useId();
  const now = useQuery({ queryKey: keys.whereabouts, queryFn: () => engine.whereabouts() });
  const where = useWhereItGoes(true, true);
  const [progress, setProgress] = useState<Progress | null>(null);

  const stop = useMutation({ mutationFn: () => engine.stopMove() });
  const move = useMutation({
    mutationFn: (folder: string) => engine.moveBook(folder),
    onMutate: () => {
      setProgress(null);
      stop.reset();
      props.onBusy(true);
    },
    onSuccess: (moved) => {
      if (moved !== null) {
        queryClient.setQueryData(keys.session, moved.session);
        props.onMoved(moved);
      }
    },
    onSettled: () => {
      props.onBusy(false);
      void queryClient.invalidateQueries({ queryKey: keys.book });
    },
    // It is then open as it was, unless something is wrong with its folder.
    onError: () => queryClient.invalidateQueries({ queryKey: keys.session }),
  });
  const moving = move.isPending;
  useEffect(() => (moving ? engine.onMovingBook(setProgress) : undefined), [engine, moving]);
  // The book itself comes last, and is then seen through.
  const isLast = progress !== null && progress.done === progress.all;
  const { place } = where;
  const size = (kilobytes: number) => fileSize(t, kilobytes * 1024, locale);
  const scrollStop = useScrollStop(t("move.title"));

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("move.title")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("move.close")}
          disabled={moving}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <div className="body" {...scrollStop}>
        <p>{t("move.hint")}</p>
        {now.data && (
          <section className="book-place" aria-labelledby={`${saying}-now`}>
            <h3 id={`${saying}-now`}>{t("move.from")}</h3>
            <p className="status keeping-folder">
              <Icon name="folder" />
              <span>
                <WithPath text={now.data.place.folder} />
              </span>
            </p>
          </section>
        )}
        <PlaceForBook where={where} isBusy={moving} />
      </div>
      <footer>
        {move.isError && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, move.error)}</span>
          </div>
        )}
        <p id={saying} role="status">
          {moving
            ? t(isLast ? "move.last" : stop.isIdle ? "move.files" : "move.stopping")
            : move.data === null
              ? t("move.stopped")
              : ""}
        </p>
        {moving && (
          <ProgressBar
            labelledBy={saying}
            progress={isLast ? null : progress}
            {...(progress && {
              said: t("move.size", { done: size(progress.done), all: size(progress.all) }),
            })}
          />
        )}
        {moving ? (
          <button
            type="button"
            className="btn"
            {...oneAtATime(isLast || !stop.isIdle, () => stop.mutate())}
          >
            {t("move.stop")}
          </button>
        ) : (
          <button
            type="button"
            className="btn btn-primary"
            disabled={place === null}
            {...oneAtATime(where.isChoosing, () => place && move.mutate(place.folder))}
          >
            {t("move.start")}
          </button>
        )}
        <button type="button" className="btn" disabled={moving} onClick={props.onClose}>
          {t("move.cancel")}
        </button>
      </footer>
    </>
  );
}

/** What came of it: where the book is, and what became of the folder it was in. */
function Moved(props: { moved: MovedBookView; onClose: () => void }) {
  const t = useT();
  const scrollStop = useScrollStop(t("moved.title"));
  const { folder, documents, missing, damaged, old } = props.moved;
  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("moved.title")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("moved.close")}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <div className="body" {...scrollStop}>
        <div className="banner banner-positive">
          <Icon name="check" />
          <span>{t("moved.done")}</span>
        </div>
        <p className="status keeping-folder">
          <Icon name="folder" />
          <span>
            <WithPath text={folder} />
          </span>
        </p>
        {documents > 0 && <p>{t("returned.brought.documents", { count: documents, missing })}</p>}
        {missing + damaged > 0 && (
          <div className="banner banner-warning">
            <Icon name="warning" />
            <span>
              {missing > 0 && `${t("moved.missing", { count: missing })} `}
              {damaged > 0 && `${t("moved.damaged", { count: damaged })} `}
              <Link to="/settings" onClick={props.onClose}>
                {t("moved.faults.see")}
              </Link>
            </span>
          </div>
        )}
        <section className="book-place" aria-labelledby="moved-old">
          <h3 id="moved-old">{t("moved.old")}</h3>
          <p className="status keeping-folder">
            <Icon name="folder" />
            <span>
              <WithPath text={old.path} />
            </span>
          </p>
          {old.kind === "as_it_was" ? (
            <div className="banner banner-warning">
              <Icon name="warning" />
              <span>{t("moved.old.as_it_was")}</span>
            </div>
          ) : (
            <p>{t(`moved.old.${old.kind}` as const)}</p>
          )}
        </section>
      </div>
      <footer>
        <button type="button" className="btn btn-primary" onClick={props.onClose}>
          {t("moved.close")}
        </button>
      </footer>
    </>
  );
}
