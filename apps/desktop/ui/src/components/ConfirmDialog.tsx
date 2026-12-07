// Asks before something that cannot simply be taken back, or that undoes someone's
// earlier work. Focus starts on the way out, so a stray Enter changes nothing.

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
            {/* The person asked for this dialog; within it, the safe choice takes focus, as
                the alert dialog pattern asks. */}
            {/* biome-ignore lint/a11y/noAutofocus: focus starts on the least harmful choice. */}
            <button type="button" className="btn" autoFocus onClick={props.onCancel}>
              {props.cancelLabel}
            </button>
          </div>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}
