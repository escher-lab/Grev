// Asks before something that cannot simply be taken back, or that undoes someone's
// earlier work. Focus starts on the way out, so a stray Enter changes nothing.

import { useEffect, useRef } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";

export function ConfirmDialog(props: {
  isOpen: boolean;
  title: string;
  body: string;
  confirmLabel: string;
  cancelLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
  /** How the confirming button looks: red for what destroys or undoes, plain for a step that
   * only commits, such as saying a document went out. Red unless said. */
  tone?: "danger" | "commit";
}) {
  return (
    <ModalOverlay
      className="dialog-backdrop"
      isOpen={props.isOpen}
      onOpenChange={(open) => {
        if (!open) {
          props.onCancel();
        }
      }}
    >
      <Modal className="dialog-modal">
        <Dialog role="alertdialog" className="dialog">
          <Heading slot="title" level={2}>
            {props.title}
          </Heading>
          <p>{props.body}</p>
          <div className="dialog-actions">
            <button
              type="button"
              className={props.tone === "commit" ? "btn btn-primary" : "btn btn-danger"}
              onClick={props.onConfirm}
            >
              {props.confirmLabel}
            </button>
            <WayOut label={props.cancelLabel} onChoose={props.onCancel} />
          </div>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/**
 * The safe choice. The person asked for this dialog, and within it this takes the focus, as the
 * alert dialog pattern asks. It does so once everything is in place: over a drawer, which holds the
 * focus while it is open, `autoFocus` comes too soon and the drawer takes the focus back.
 */
function WayOut(props: { label: string; onChoose: () => void }) {
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => button.current?.focus(), []);
  return (
    <button ref={button} type="button" className="btn" onClick={props.onChoose}>
      {props.label}
    </button>
  );
}
