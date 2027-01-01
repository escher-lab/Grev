// One contact on a page of their own. Figures first, as tiles: what they owe the business or
// are owed, what of it is overdue, any credit of theirs waiting to be set against something,
// and this year's sales or purchases. Then what is open with them, their documents and their
// payments. A payment is recorded, a credit applied or their details changed from here.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { PageProblem } from "../../components/PageProblem";
import { Tile } from "../../components/Tile";
import type { ContactPageView, ContactSummary } from "../../engine";
import { toEngineError } from "../../engine";
import { describeError, type Translate, useT } from "../../i18n";
import { useAnnouncement, useSayOnward } from "../inbox/InboxFrame";
import { ApplyCreditDrawer } from "./ApplyCreditDrawer";
import { type ContactDraft, ContactDrawer } from "./ContactDrawer";
import { InvoiceTable } from "./InvoicesScreen";
import { isNought, OpenItemsTable } from "./openItems";
import { PaymentDrawer, type PaymentStart } from "./PaymentDrawer";
import { PaymentsTable } from "./PaymentsScreen";

const route = getRouteApi("/business/contact/$id");

export function ContactScreen() {
  const { id } = route.useParams();
  const engine = useEngine();
  const navigate = useNavigate();
  const t = useT();
  // They cannot be asked for once deleted, and are here until the list of contacts has opened.
  const [going, setGoing] = useState(false);
  const page = useQuery({
    queryKey: keys.contactPage(id),
    queryFn: () => engine.contactPage(id),
    enabled: !going,
  });
  const contacts = useQuery({
    queryKey: keys.contacts("", "", false),
    queryFn: () => engine.contacts({ search: "", inactive: false }),
  });
  const [announcement, announce] = useAnnouncement(id);
  const sayOnward = useSayOnward();
  const [paying, setPaying] = useState<PaymentStart | null>(null);
  const [crediting, setCrediting] = useState(false);
  const [editing, setEditing] = useState<ContactDraft | null>(null);
  const view = page.data;

  async function edit() {
    try {
      const found = await engine.contact(id);
      setEditing({ id: found.id, contact: found.contact, deletable: found.deletable });
    } catch (error) {
      announce(describeError(t, error));
    }
  }

  return (
    <main className="main">
      <div className="page business-page contact-page">
        <ProblemBanner />
        <Link to="/business/contacts" className="back-link">
          <Icon name="chevronLeft" />
          {t("contactPage.back")}
        </Link>
        <p className="register-note" role="status">
          {announcement}
        </p>
        {page.isError && toEngineError(page.error).code === "contact.not_found" ? (
          <PageProblem title={t("contactPage.gone.title")} gone>
            {t("contactPage.gone")}
          </PageProblem>
        ) : page.isError ? (
          <PageProblem title={t("contactPage.gone.title")}>
            {describeError(t, page.error)}
          </PageProblem>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <div className="page-head">
              <div>
                <h1>{view.contact.name}</h1>
                <p>{numbersOf(t, view.contact)}</p>
              </div>
              <div className="page-actions">
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => setPaying({ contact: view.contact.id })}
                >
                  <Icon name="payment" />
                  {t("contactPage.recordPayment")}
                </button>
                {(!isNought(view.tiles.credit) || view.tiles.creditOtherCurrencies > 0) && (
                  <button type="button" className="btn" onClick={() => setCrediting(true)}>
                    <Icon name="link" />
                    {t("contactPage.applyCredit")}
                  </button>
                )}
                <Link
                  to="/reports/business/$report"
                  params={{ report: "contact-statement" }}
                  search={{ contact: view.contact.id }}
                  className="btn"
                >
                  <Icon name="document" />
                  {t("contactPage.statement")}
                </Link>
                <button type="button" className="btn" onClick={() => void edit()}>
                  <Icon name="edit" />
                  {t("contactPage.edit")}
                </button>
              </div>
            </div>
            <Tiles t={t} view={view} />

            <section className="business-section" aria-labelledby="contact-open">
              <h2 id="contact-open">{t("contactPage.openItems")}</h2>
              {view.openItems.length === 0 ? (
                <p className="muted">{t("contactPage.openItems.none")}</p>
              ) : (
                <OpenItemsTable
                  items={view.openItems}
                  currency={view.currency}
                  caption={t("contactPage.openItems")}
                />
              )}
            </section>

            <section className="business-section" aria-labelledby="contact-documents">
              <h2 id="contact-documents">{t("contactPage.documents")}</h2>
              {view.documents.length === 0 ? (
                <p className="muted">{t("contactPage.documents.none")}</p>
              ) : (
                <InvoiceTable
                  invoices={view.documents}
                  currency={view.currency}
                  caption={t("contactPage.documents")}
                  oneContact
                />
              )}
            </section>

            <section className="business-section" aria-labelledby="contact-payments">
              <h2 id="contact-payments">{t("contactPage.payments")}</h2>
              {view.payments.length === 0 ? (
                <p className="muted">{t("contactPage.payments.none")}</p>
              ) : (
                <PaymentsTable
                  payments={view.payments}
                  currency={view.currency}
                  oneContact
                  onChange={(payment) =>
                    setPaying({
                      contact: view.contact.id,
                      kind: payment.kind,
                      transaction: payment.transaction,
                    })
                  }
                />
              )}
            </section>
          </>
        )}
      </div>
      <PaymentDrawer start={paying} onClose={() => setPaying(null)} onDone={announce} />
      <ApplyCreditDrawer
        page={crediting && view ? view : null}
        onClose={() => setCrediting(false)}
        onDone={announce}
      />
      <ContactDrawer
        draft={editing}
        next={contacts.data?.next ?? { customer: "", supplier: "", employee: "" }}
        onClose={() => setEditing(null)}
        onDone={announce}
        onDeleting={setGoing}
        onDeleted={(said) => {
          sayOnward(said);
          void navigate({ to: "/business/contacts" });
        }}
      />
    </main>
  );
}

/** What a contact is, with the number each role gives them: “Customer C-0001 · Supplier S-0003”. */
function numbersOf(t: Translate, contact: ContactSummary): string {
  const parts: string[] = [];
  const add = (role: boolean, words: string, number: string) => {
    if (role) {
      parts.push(number === "" ? words : t("contactPage.number", { role: words, number }));
    }
  };
  add(contact.customer, t("contacts.roles.customer"), contact.customerNumber);
  add(contact.supplier, t("contacts.roles.supplier"), contact.supplierNumber);
  add(contact.employee, t("contacts.roles.employee"), contact.employeeNumber);
  return parts.join(" · ");
}

function Tiles(props: { t: Translate; view: ContactPageView }) {
  const { t, view } = props;
  const { tiles, currency, contact } = view;
  const buys = contact.customer;
  const sells = contact.supplier || contact.employee;
  const lateOthers = tiles.overdueOtherCurrencies;
  const creditOthers = tiles.creditOtherCurrencies;
  const credit = isNought(tiles.credit) ? "none" : "note";
  // An amount with no count of its own says apart how many in other currencies it leaves out.
  const leftOut = (what: "items" | "documents", others: number) =>
    others === 0 ? undefined : t(`contactPage.tile.leftOut.${what}`, { count: others });
  return (
    <div className="tiles tiles-fit">
      {buys && (
        <Tile
          label={t("contactPage.tile.owesYou")}
          amount={tiles.owesYou}
          commodity={currency}
          leftOut={leftOut("items", tiles.owesYouOtherCurrencies)}
        />
      )}
      {sells && (
        <Tile
          label={t("contactPage.tile.youOwe")}
          amount={tiles.youOwe}
          commodity={currency}
          leftOut={leftOut("items", tiles.youOweOtherCurrencies)}
        />
      )}
      <Tile
        label={t("contactPage.tile.overdue")}
        amount={tiles.overdue}
        commodity={currency}
        note={
          lateOthers === 0
            ? t("contactPage.tile.overdue.count", { count: tiles.overdueCount })
            : t("contactPage.tile.overdue.others", {
                count: tiles.overdueCount,
                others: lateOthers,
              })
        }
      />
      <Tile
        label={t("contactPage.tile.credit")}
        amount={tiles.credit}
        commodity={currency}
        note={
          creditOthers === 0
            ? t(`contactPage.tile.credit.${credit}`)
            : t(`contactPage.tile.credit.${credit}.others`, { others: creditOthers })
        }
      />
      {buys && (
        <Tile
          label={t("contactPage.tile.sales")}
          amount={tiles.salesThisYear}
          commodity={currency}
          leftOut={leftOut("documents", tiles.salesOtherCurrencies)}
        />
      )}
      {sells && (
        <Tile
          label={t("contactPage.tile.purchases")}
          amount={tiles.purchasesThisYear}
          commodity={currency}
          leftOut={leftOut("documents", tiles.purchasesOtherCurrencies)}
        />
      )}
    </div>
  );
}
