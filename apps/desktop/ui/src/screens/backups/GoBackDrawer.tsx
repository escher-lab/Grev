// Taking the book back to one of its copies. The book as it is now is kept first, so that this too
// can be taken back, and the drawer says so before anything is done.
//
// The book is closed while its files change places, and nothing can be asked of it: so the drawer
// stays open, over everything else, until that is done.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import type { BackupView } from "../../engine";
import { readerLocale } from "../../format/amount";
import { describeError, useT } from "../../i18n";
import { CopyChoices } from "./CopyChoices";
import type { Returned } from "./ReturnedDrawer";
import { canChoose, copyName } from "./words";

export function GoBackDrawer(props: {
  isOpen: boolean;
  onClose: () => void;
  /** The book's copies, latest first. */
  copies: readonly BackupView[];
  /** Whether the book is one that did not open. */
  didNotOpen?: boolean;
}) {
  const [busy, setBusy] = useState(false);
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={props.isOpen}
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
          {props.isOpen && <GoBack {...props} onBusy={setBusy} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function GoBack(props: {
  onClose: () => void;
  copies: readonly BackupView[];
  didNotOpen?: boolean;
  onBusy: (busy: boolean) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const group = useId();
  const [chosen, setChosen] = useState(() => props.copies.find(canChoose));

  const go = useMutation({
    mutationFn: (copy: BackupView) => engine.goBack(copy.name),
    onMutate: () => props.onBusy(true),
    onSuccess: ({ session, ...came }, copy) => {
      queryClient.setQueryData<Returned>(keys.returned, { way: "back", copy, ...came });
      queryClient.setQueryData(keys.session, session);
      // What a check found was about the book as it was.
      void queryClient.resetQueries({ queryKey: keys.check });
      props.onClose();
    },
    onSettled: () => {
      props.onBusy(false);
      void queryClient.invalidateQueries({ queryKey: keys.book });
    },
    // It is then open as it was, unless it did not open before either.
    onError: () => queryClient.invalidateQueries({ queryKey: keys.session }),
  });
  const busy = go.isPending;

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("backups.goBack")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("goBack.close")}
          disabled={busy}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <div className="body">
        <p>{t(props.didNotOpen ? "goBack.body.didNotOpen" : "goBack.body")}</p>
        {props.copies.some(canChoose) ? (
          <CopyChoices
            legend={t("goBack.copies")}
            copies={props.copies}
            chosen={chosen?.name}
            onChoose={setChosen}
            group={group}
            isDisabled={busy}
          />
        ) : (
          <>
            <p className="status">
              <Icon name="none" />
              {t("goBack.none")}
            </p>
            {props.copies.length > 0 && (
              <CopyChoices
                legend={t("goBack.copies")}
                copies={props.copies}
                chosen={undefined}
                onChoose={setChosen}
                group={group}
                isDisabled
              />
            )}
          </>
        )}
      </div>
      <footer>
        {go.isError && (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, go.error)}</span>
          </div>
        )}
        <p role="status">{busy ? t("goBack.going") : ""}</p>
        <button
          type="button"
          className="btn btn-primary"
          disabled={chosen === undefined}
          {...oneAtATime(busy, () => chosen && go.mutate(chosen))}
        >
          {chosen
            ? t("goBack.confirm", { when: copyName(chosen, readerLocale()) })
            : t("goBack.confirm.none")}
        </button>
        <button type="button" className="btn" disabled={busy} onClick={props.onClose}>
          {t("goBack.cancel")}
        </button>
      </footer>
    </>
  );
}
