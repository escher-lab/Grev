// What Grev is: its version and whether there is a later one, whose it is, what others made that it
// is built on, and the licence it is under, with that licence in full. The licence asks a program
// with a screen to show these, and to say that there is no warranty.

import { useId } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import cargo from "../../../../../../Cargo.toml?raw";
import licence from "../../../../../../LICENSE?raw";
import { Icon } from "../../components/Icon";
import { useT } from "../../i18n";
import { NewVersions } from "../updates/NewVersions";
import { OfOthers } from "./OfOthers";

/** Grev's version, taken when the interface is built from its one home, the workspace's own
 * Cargo.toml. */
const VERSION = /^\[workspace\.package\]\nversion = "([^"]+)"$/m.exec(cargo)?.[1] ?? "";

/** Where Grev's source code is, and where a fault in it is reported. */
export const SOURCE_ADDRESS = "github.com/escher-lab/Grev";

/** The licence's own paragraphs. Its file breaks every line for a page 72 letters wide; here the
 * lines run on, to fill whatever width there is. */
const PARAGRAPHS = licence.trimEnd().split(/\n{2,}/);
/** Its titles: set in the middle of the page, or a number and a name alone on a line. */
const TITLE = /^ {8}|^ {2}\d+\. [^\n]+$/;
/** Notices of copyright, which keep the lines they have. */
const NOTICE = /Copyright \(C\)/;
/** The points of a list, and the notices given as examples. */
const INSET = /^ {4}\S/;

function Paragraph({ text }: { text: string }) {
  if (TITLE.test(text)) {
    return <h4>{text}</h4>;
  }
  const shapes = [NOTICE.test(text) && "licence-notice", INSET.test(text) && "licence-inset"];
  return <p className={shapes.filter(Boolean).join(" ") || undefined}>{text}</p>;
}

export function AboutDrawer({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const t = useT();
  const licenceId = useId();
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={isOpen}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide">
          <header>
            <Heading slot="title" level={2}>
              {t("about.title")}
            </Heading>
            <button
              type="button"
              className="btn btn-ghost btn-icon"
              aria-label={t("about.close")}
              onClick={onClose}
            >
              <Icon name="close" />
            </button>
          </header>
          <div className="body about">
            <p>
              <strong>{t("about.version", { version: VERSION })}</strong>
              <br />
              {t("about.copyright")}
            </p>
            <p>{t("about.free")}</p>
            <p>{t("about.warranty")}</p>
            <p>{t("about.source", { address: SOURCE_ADDRESS })}</p>
            <NewVersions heading="h3" className="fetch-section" />
            <OfOthers />
            {/* biome-ignore lint/a11y/noNoninteractiveTabindex: a long text, scrolled by keyboard. */}
            <section className="fetch-section" aria-labelledby={licenceId} tabIndex={0}>
              <h3 id={licenceId}>{t("about.licence")}</h3>
              <div className="licence-text" lang="en">
                {PARAGRAPHS.map((text) => (
                  <Paragraph key={text} text={text} />
                ))}
              </div>
            </section>
          </div>
          <footer>
            <button type="button" className="btn btn-primary" onClick={onClose}>
              {t("about.close")}
            </button>
          </footer>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}
