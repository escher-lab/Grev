// What came of taking a book back to a copy, or of bringing one back from a copy: told once the
// book is open, as the screen it was asked on may have gone. It says where the book as it was
// before is, and which documents have no file, so that nothing is found missing by surprise.

import { Link } from "@tanstack/react-router";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { Icon } from "../../components/Icon";
import { WithPath } from "../../components/Words";
import type { BackupView, BroughtBackView, GoneBackView, MissingDocument } from "../../engine";
import { readerLocale } from "../../format/amount";
import { useT } from "../../i18n";
import { copyName } from "./words";

/** What there is to tell: the answer, but for the session it opened, and the copy it is from. */
export type Returned =
  | ({ way: "back"; copy: BackupView } & Omit<GoneBackView, "session">)
  | ({ way: "brought"; name: string; copy: BackupView } & Omit<BroughtBackView, "session">);

/** How many missing documents are named. There may be thousands. */
const NAMED = 50;

export function ReturnedDrawer(props: { returned: Returned | null; onClose: () => void }) {
  const t = useT();
  const { returned } = props;
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={returned !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer copies-drawer">
          {returned && (
            <>
              <header>
                <Heading slot="title" level={2}>
                  {returned.way === "back"
                    ? t("returned.back.title")
                    : t("returned.brought.title", { name: returned.name })}
                </Heading>
                <button
                  type="button"
                  className="btn btn-ghost btn-icon"
                  aria-label={t("returned.close")}
                  onClick={props.onClose}
                >
                  <Icon name="close" />
                </button>
              </header>
              <div className="body">
                {returned.way === "back" ? (
                  <GoneBack returned={returned} onLeave={props.onClose} />
                ) : (
                  <BroughtBack returned={returned} onLeave={props.onClose} />
                )}
                {returned.missing.length > 0 && (
                  <Missing way={returned.way} missing={returned.missing} />
                )}
              </div>
              <footer>
                <button type="button" className="btn btn-primary" onClick={props.onClose}>
                  {t("returned.close")}
                </button>
              </footer>
            </>
          )}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function GoneBack(props: {
  returned: Extract<Returned, { way: "back" }>;
  /** Called as a link to another page is followed. */
  onLeave: () => void;
}) {
  const t = useT();
  const locale = readerLocale();
  const { copy, kept, aside, loose } = props.returned;
  return (
    <>
      <div className="banner banner-positive">
        <Icon name="check" />
        <span>
          {t("returned.asItWas", {
            when: copyName(copy, locale),
            count: copy.transactions ?? 0,
          })}
        </span>
      </div>
      {kept && <p>{t("returned.back.kept", { when: copyName(kept, locale) })}</p>}
      {aside !== null && (
        <p className="keeping-folder">
          <WithPath text={t("returned.back.aside", { folder: aside })} />
        </p>
      )}
      {loose > 0 && (
        <p>
          {t("returned.back.loose", { count: loose })}{" "}
          <Link to="/documents/keeping" onClick={props.onLeave}>
            {t("returned.back.loose.see")}
          </Link>
        </p>
      )}
    </>
  );
}

function BroughtBack(props: {
  returned: Extract<Returned, { way: "brought" }>;
  onLeave: () => void;
}) {
  const t = useT();
  const { copy, folder, documents, missing } = props.returned;
  return (
    <>
      <div className="banner banner-positive">
        <Icon name="check" />
        <span>
          {t("returned.asItWas", {
            when: copyName(copy, readerLocale()),
            count: copy.transactions ?? 0,
          })}
        </span>
      </div>
      <p className="status keeping-folder">
        <Icon name="folder" />
        <span>
          <WithPath text={folder} />
        </span>
      </p>
      {documents > 0 && (
        <p>{t("returned.brought.documents", { count: documents, missing: missing.length })}</p>
      )}
      <p>
        {t("returned.brought.place")}{" "}
        <Link to="/settings" onClick={props.onLeave}>
          {t("returned.brought.place.choose")}
        </Link>
      </p>
    </>
  );
}

/** The documents the book names whose files are not there, by name. */
function Missing(props: { way: Returned["way"]; missing: readonly MissingDocument[] }) {
  const t = useT();
  const { missing } = props;
  const more = missing.length - NAMED;
  return (
    <section aria-labelledby="returned-missing">
      <h3 id="returned-missing">{t("returned.missing.title", { count: missing.length })}</h3>
      <p>{t("returned.missing.body", { way: props.way, count: missing.length })}</p>
      <ul className="import-notes">
        {missing.slice(0, NAMED).map((document, index) => (
          // Two documents may have the same title and file name.
          // biome-ignore lint/suspicious/noArrayIndexKey: the list never changes while it shows.
          <li key={index}>
            <span>{document.title || document.fileName}</span>
            {document.title && document.title !== document.fileName && (
              <span className="muted">{document.fileName}</span>
            )}
          </li>
        ))}
      </ul>
      {more > 0 && <p className="muted">{t("list.more", { count: more })}</p>}
    </section>
  );
}
