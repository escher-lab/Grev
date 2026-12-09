// Saving a business document as a file. The file of an issued invoice, credit note or quote is the
// copy that goes to the customer: the book keeps it as the one sent, and undo asks before taking
// that back. A draft's file, marked as a draft, and an expense claim's are only saved. An issued
// invoice or credit note can also be saved as an e-invoice, Factur-X or XRechnung, and the format
// the contact takes comes first. The engine makes the file; the desktop app asks where to save
// it, and a browser downloads it.

import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Button, Menu, MenuItem, MenuTrigger, Popover, Text } from "react-aria-components";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import type { InvoiceFormat, InvoiceKind, InvoicePage } from "../../engine";
import { useT } from "../../i18n";
import { issuedKind } from "./InvoiceStatus";

const FORMATS: readonly InvoiceFormat[] = ["pdf", "factur_x", "xrechnung"];

/** The formats a document can be saved as, the one its contact takes first. Only an issued
 * invoice or credit note is an e-invoice. */
export function formatsFor(view: InvoicePage): InvoiceFormat[] {
  if (view.state === "draft" || (view.kind !== "invoice" && view.kind !== "credit_note")) {
    return ["pdf"];
  }
  const preferred = FORMATS.find((format) => format === view.documentFormat) ?? "pdf";
  return [preferred, ...FORMATS.filter((format) => format !== preferred)];
}

/** Whether the business prints a kind of document: what it issues, and its expense claims. A
 * supplier's bill or credit is their paper, not the business's, and a repeating invoice's
 * template is printed only as each invoice it makes. */
export function printable(kind: InvoiceKind): boolean {
  return kind === "invoice" || kind === "credit_note" || kind === "quote" || kind === "voucher";
}

export function InvoiceFileMenu(props: {
  view: InvoicePage;
  /** The name to offer the file under, without its ending. */
  name: string;
  /** Readies the document first, such as saving a draft's changes; false stops the saving. */
  prepare?: () => Promise<boolean>;
  /** Says, in words, where the file went. */
  onSaved: (message: string) => void;
  onProblem: (error: unknown) => void;
}) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const [busy, setBusy] = useState(false);
  const { view } = props;
  // What goes to a customer is kept as the copy sent.
  const record = view.state !== "draft" && issuedKind(view.kind);

  async function save(format: InvoiceFormat) {
    if (props.prepare && !(await props.prepare())) {
      return;
    }
    setBusy(true);
    try {
      const place = await engine.saveInvoiceFile(
        { id: view.id, format },
        props.name,
        t(`invoiceFile.${format}`),
        record,
      );
      if (place !== null) {
        if (record) {
          await queryClient.invalidateQueries({ queryKey: keys.book });
        }
        props.onSaved(t(record ? "invoiceFile.savedKept" : "invoiceFile.saved", { place }));
      }
    } catch (error) {
      props.onProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <MenuTrigger>
      {/* Pending rather than disabled while the file is made, so the menu gives focus back to
          the button, and keyboard users keep their place. */}
      <Button className="btn" isPending={busy}>
        <Icon name="export" />
        {busy ? t("invoiceFile.making") : t("invoiceFile.button")}
      </Button>
      <Popover className="menu-popover" placement="bottom end">
        <Menu
          className="menu"
          aria-label={t("invoiceFile.menu")}
          onAction={(format) => void save(format as InvoiceFormat)}
        >
          {formatsFor(view).map((format) => (
            <MenuItem
              key={format}
              id={format}
              className="menu-item"
              textValue={t(`invoiceFile.${format}`)}
            >
              <span className="menu-item-text">
                <Text slot="label">{t(`invoiceFile.${format}`)}</Text>
                <Text slot="description" className="menu-item-hint">
                  {record && format === view.documentFormat && format !== "pdf"
                    ? t("invoiceFile.hint.preferred", { name: view.contact.name })
                    : t(
                        record
                          ? "invoiceFile.hint.kept"
                          : view.state === "draft"
                            ? "invoiceFile.hint.draft"
                            : "invoiceFile.hint.saved",
                      )}
                </Text>
              </span>
            </MenuItem>
          ))}
        </Menu>
      </Popover>
    </MenuTrigger>
  );
}
