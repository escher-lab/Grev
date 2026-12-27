// Making a book from a GnuCash file: the file that was chosen, and where the book is to go. What
// came across is told once the book is open: see ImportReportDrawer.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useId, useState } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { oneAtATime } from "../../components/oneAtATime";
import type { ImportFileView } from "../../engine";
import { describeError, useT } from "../../i18n";
import { PlaceForBook, useWhereItGoes } from "../places/WhereItGoes";

interface Props {
  onClose: () => void;
  /** Asks for another file. */
  onChooseAgain: () => void;
  isChoosing: boolean;
  /** Why another file could not be asked for, if it could not. */
  failure: unknown;
}

export function ImportDrawer(
  props: Props & {
    /** The file, or null while none has been chosen. */
    file: ImportFileView | null;
  },
) {
  const [busy, setBusy] = useState(false);
  const { file } = props;
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={file !== null}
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
          {file && <ImportFile {...props} file={file} onBusy={setBusy} />}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function ImportFile(props: Props & { file: ImportFileView; onBusy: (busy: boolean) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const chosen = useId();
  const where = useWhereItGoes(true);
  const { file } = props;
  const { place } = where;

  const bring = useMutation({
    mutationFn: (folder: string) => engine.importBook(file.path, folder),
    onMutate: () => props.onBusy(true),
    onSuccess: ({ session, report }) => {
      // The report waits in the cache for the book's own screens to show it.
      queryClient.setQueryData(keys.importReport, report);
      queryClient.setQueryData(keys.session, session);
      props.onClose();
    },
    onSettled: () => props.onBusy(false),
  });
  const importing = bring.isPending;
  const failure = bring.error ?? props.failure;

  return (
    <>
      <header>
        <Heading slot="title" level={2}>
          {t("welcome.import")}
        </Heading>
        <button
          type="button"
          className="btn btn-ghost btn-icon"
          aria-label={t("importBook.close")}
          disabled={importing}
          onClick={props.onClose}
        >
          <Icon name="close" />
        </button>
      </header>
      <div className="body">
        <fieldset className="book-place">
          <legend>{t("importBook.file")}</legend>
          <div role="status">
            <p id={chosen} className="status keeping-folder">
              <Icon name="file" />
              <span>{file.name}</span>
            </p>
          </div>
          <p className="field-hint">{t("importBook.file.hint")}</p>
          <button
            type="button"
            className="btn"
            aria-describedby={chosen}
            disabled={importing}
            {...oneAtATime(props.isChoosing, () => {
              bring.reset();
              props.onChooseAgain();
            })}
          >
            {t("importBook.another")}
          </button>
        </fieldset>
        <PlaceForBook where={where} isBusy={importing} />
      </div>
      <footer>
        {failure ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, failure)}</span>
          </div>
        ) : null}
        <p role="status">{importing ? t("welcome.importing") : ""}</p>
        <button
          type="button"
          className="btn btn-primary"
          disabled={place === null}
          {...oneAtATime(
            importing || props.isChoosing || where.isChoosing,
            () => place && bring.mutate(place.folder),
          )}
        >
          {t("importBook.start")}
        </button>
        <button type="button" className="btn" disabled={importing} onClick={props.onClose}>
          {t("importBook.cancel")}
        </button>
      </footer>
    </>
  );
}
