// What an import brought across, shown once the imported book opens: how much came,
// that every balance was checked against the file, and anything that was adjusted or
// left behind, so nothing is changed silently.

import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { Icon } from "../../components/Icon";
import { useScrollStop } from "../../components/useScrollStop";
import type { ImportNote, ImportReport } from "../../engine";
import { type Translate, translateOr, useT } from "../../i18n";

export function ImportReportDrawer(props: { report: ImportReport | null; onClose: () => void }) {
  const t = useT();
  const { report } = props;
  const title = t("import.title", { source: report?.source ?? "" });
  const scrollStop = useScrollStop(title);
  return (
    <ModalOverlay
      className="drawer-backdrop"
      isOpen={report !== null}
      isDismissable
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
    >
      <Modal className="drawer-modal">
        <Dialog className="drawer drawer-wide">
          {report && (
            <>
              <header>
                <Heading slot="title" level={2}>
                  {title}
                </Heading>
                <button
                  type="button"
                  className="btn btn-ghost btn-icon"
                  aria-label={t("import.close")}
                  onClick={props.onClose}
                >
                  <Icon name="close" />
                </button>
              </header>
              <div className="body" {...scrollStop}>
                <p>
                  {t("import.summary", {
                    accounts: report.accounts,
                    transactions: report.transactions,
                  })}
                </p>
                {report.schedules > 0 && (
                  <p>{t("import.schedules", { count: report.schedules })}</p>
                )}
                {report.budgets > 0 && <p>{t("import.budgets", { count: report.budgets })}</p>}
                {report.prices > 0 && <p>{t("import.prices", { count: report.prices })}</p>}
                {report.lots > 0 && <p>{t("import.lots", { count: report.lots })}</p>}
                {report.contacts > 0 && <p>{t("import.contacts", { count: report.contacts })}</p>}
                {report.invoices > 0 && <p>{t("import.invoices", { count: report.invoices })}</p>}
                <div className="banner banner-positive">
                  <Icon name="check" />
                  <span>{t("import.checked", { count: report.balancesChecked })}</span>
                </div>
                <section aria-labelledby="import-notes">
                  <h3 id="import-notes">{t("import.notes")}</h3>
                  {report.notes.length === 0 ? (
                    <p className="muted">{t("import.none")}</p>
                  ) : (
                    <ul className="import-notes">
                      {report.notes.map((note) => (
                        <li key={note.code}>
                          <span>{describeNote(t, note)}</span>
                          {note.detail && <span className="muted">{note.detail}</span>}
                        </li>
                      ))}
                    </ul>
                  )}
                </section>
              </div>
              <footer>
                <button type="button" className="btn btn-primary" onClick={props.onClose}>
                  {t("import.close")}
                </button>
              </footer>
            </>
          )}
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/** A note in words. The engine's codes are `import.<what>`; their sentences `import.note.<what>`. */
function describeNote(t: Translate, note: ImportNote): string {
  return translateOr(t, note.code.replace(/^import\./, "import.note."), note.detail, {
    count: note.count,
  });
}
