// A version that came out after the one that is running: what changed in it, and installing it.
//
// Grev closes itself once the installer is there. So from "Install" until then the drawer stays open
// over everything else, and nobody is typing somewhere when that comes. Until then it can be stopped.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Blocks } from "../../components/Blocks";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import { ProgressBar } from "../../components/ProgressBar";
import type { Progress, UpdateOffer } from "../../engine";
import { readerLocale } from "../../format/amount";
import { blocksOf } from "../../format/blocks";
import { formatDate } from "../../format/entry";
import { describeError, useT } from "../../i18n";
import { fileSize } from "../documents/words";

export function UpdateDrawer(props: {
  /** The version, and none while the drawer is closed. */
  offer: UpdateOffer | null;
  running: string;
  onClose: () => void;
}) {
  const { offer } = props;
  const [busy, setBusy] = useState(false);
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={offer !== null}
      isDismissable={!busy}
      isKeyboardDismissDisabled={busy}
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide copies-drawer">
          {offer && <Offer {...props} offer={offer} onBusy={setBusy} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function Offer(props: {
  offer: UpdateOffer;
  running: string;
  onClose: () => void;
  onBusy: (busy: boolean) => void;
}) {
  const { offer, running, onClose, onBusy } = props;
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const changed = useId();
  const how = useId();
  const saying = useId();
  const [progress, setProgress] = useState<Progress | null>(null);

  const stop = useMutation({ mutationFn: () => engine.stopUpdate() });
  // It ends Grev. So this comes back only if it was stopped, or could not be done.
  const install = useMutation({
    mutationFn: () => engine.installUpdate(),
    onMutate: () => {
      setProgress(null);
      stop.reset();
      onBusy(true);
    },
    onSettled: () => onBusy(false),
    // The book was closed for it, and is open again.
    onError: async () => {
      await queryClient.invalidateQueries({ queryKey: keys.session });
      await queryClient.invalidateQueries({ queryKey: keys.book });
    },
  });
  const going = install.isPending;
  useEffect(() => (going ? engine.onUpdateProgress(setProgress) : undefined), [engine, going]);
  const isHere = progress !== null && progress.all > 0 && progress.done === progress.all;
  const size = (kilobytes: number) => fileSize(t, kilobytes * 1024, locale);

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("update.title", { version: offer.version })}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("update.close")}
          disabled={going}
          onClick={onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <div className="body">
        <p>
          {offer.date && `${t("update.date", { date: formatDate(offer.date, locale) })} `}
          {t("versions.now", { version: running })}
        </p>
        {/* biome-ignore lint/a11y/noNoninteractiveTabindex: a long text, scrolled by keyboard. */}
        <section className="fetch-section" aria-labelledby={changed} tabIndex={0}>
          <h3 id={changed}>{t("update.changed")}</h3>
          {offer.notes.trim() === "" ? (
            <p>{t("update.changed.none")}</p>
          ) : (
            <Blocks blocks={blocksOf(offer.notes)} />
          )}
        </section>
        <section className="fetch-section" aria-labelledby={how}>
          <h3 id={how}>{t("update.how")}</h3>
          <ol className="steps">
            <li>{t("update.how.fetch")}</li>
            <li>{t("update.how.check")}</li>
            <li>{t("update.how.close")}</li>
          </ol>
          <p className="status">
            <Icon name="warning" />
            <span>{t("update.how.lost")}</span>
          </p>
        </section>
      </div>
      <footer>
        {install.isError && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, install.error)}</span>
          </div>
        )}
        <p id={saying} role="status">
          {going
            ? t(isHere ? "update.last" : stop.isIdle ? "update.fetching" : "update.stopping")
            : install.isSuccess
              ? t("update.stopped")
              : ""}
        </p>
        {going && (
          <ProgressBar
            labelledBy={saying}
            progress={isHere ? null : progress}
            {...(progress && {
              said: t("update.size", { done: size(progress.done), all: size(progress.all) }),
            })}
          />
        )}
        {going ? (
          <button
            type="button"
            className="btn"
            {...oneAtATime(isHere || !stop.isIdle, () => stop.mutate())}
          >
            {t("update.stop")}
          </button>
        ) : (
          <button type="button" className="btn btn-primary" onClick={() => install.mutate()}>
            {t("update.install")}
          </button>
        )}
        <button type="button" className="btn" disabled={going} onClick={onClose}>
          {t("update.close")}
        </button>
      </footer>
    </>
  );
}
