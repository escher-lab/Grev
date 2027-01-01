// The business's contacts: customers, suppliers and employees, by name. Figures first, as
// tiles: how many of each there are and the number the next one takes. One control strip
// finds contacts by their words and role; the table lists them, and each opens in a drawer.

import { useQuery } from "@tanstack/react-query";
import { getRouteApi, Link } from "@tanstack/react-router";
import { Fragment, useState } from "react";
import { keys, ProblemBanner, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { TableScroll } from "../../components/TableScroll";
import type { ContactRole, ContactSummary } from "../../engine";
import { describeError, useT } from "../../i18n";
import { CountTile, useAnnouncement } from "../inbox/InboxFrame";
import { BusinessDrawer } from "./BusinessDrawer";
import { BusinessHead, useBusiness } from "./BusinessHead";
import { BLANK_CONTACT, type ContactDraft, ContactDrawer } from "./ContactDrawer";
import { ActiveStatus, SetUpCard } from "./parts";

export interface ContactsSearch {
  q?: string;
  role?: ContactRole;
  inactive?: 1;
}

const ROLES: ContactRole[] = ["customer", "supplier", "employee"];

export function readContactsSearch(search: Record<string, unknown>): ContactsSearch {
  const read: ContactsSearch = {};
  if (typeof search.q === "string" && search.q.trim() !== "") {
    read.q = search.q;
  }
  if (typeof search.role === "string" && (ROLES as string[]).includes(search.role)) {
    read.role = search.role as ContactRole;
  }
  if (search.inactive === 1 || search.inactive === "1") {
    read.inactive = 1;
  }
  return read;
}

const route = getRouteApi("/business/contacts");

export function ContactsScreen() {
  const engine = useEngine();
  const t = useT();
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const business = useBusiness();
  const query = {
    role: search.role,
    search: search.q ?? "",
    inactive: search.inactive === 1,
  };
  const contacts = useQuery({
    queryKey: keys.contacts(query.role ?? "", query.search, query.inactive),
    queryFn: () => engine.contacts(query),
    // The list stays while another search's answer comes, so the search box is never taken
    // away from under the person typing in it.
    placeholderData: (previous) => previous,
  });
  const [announcement, announce] = useAnnouncement();
  const [editing, setEditing] = useState<ContactDraft | null>(null);
  const [settingUp, setSettingUp] = useState(false);
  const view = contacts.data;
  const next = view?.next ?? { customer: "", supplier: "", employee: "" };

  async function open(summary: ContactSummary) {
    try {
      const found = await engine.contact(summary.id);
      setEditing({ id: found.id, contact: found.contact, deletable: found.deletable });
    } catch (error) {
      announce(describeError(t, error));
    }
  }

  const setUp = business.data?.setUp;
  return (
    <main className="main">
      <div className="page business-page">
        <ProblemBanner />
        <BusinessHead
          actions={
            setUp ? (
              <button type="button" className="btn" onClick={() => setSettingUp(true)}>
                <Icon name="settings" />
                {t("business.details")}
              </button>
            ) : undefined
          }
        />
        <p className="register-note" role="status">
          {announcement}
        </p>
        {setUp === false ? (
          <SetUpCard onSetUp={() => setSettingUp(true)} />
        ) : contacts.isError ? (
          <div className="banner banner-negative" role="alert">
            <Icon name="error" />
            <span>{describeError(t, contacts.error)}</span>
          </div>
        ) : !view ? (
          <p className="sr-only" role="status">
            {t("app.loading")}
          </p>
        ) : (
          <>
            <div className="tiles tiles-fit">
              <CountTile
                label={t("contacts.tile.customers")}
                count={view.customers}
                note={nextNote(t, next.customer)}
              />
              <CountTile
                label={t("contacts.tile.suppliers")}
                count={view.suppliers}
                note={nextNote(t, next.supplier)}
              />
              <CountTile
                label={t("contacts.tile.employees")}
                count={view.employees}
                note={nextNote(t, next.employee)}
              />
            </div>
            <div className="control-strip">
              <div className="field contacts-search">
                <label htmlFor="contacts-search">{t("contacts.search")}</label>
                <input
                  id="contacts-search"
                  type="search"
                  autoComplete="off"
                  spellCheck={false}
                  value={search.q ?? ""}
                  onChange={(event) =>
                    navigate({
                      search: (current) => ({
                        ...current,
                        q: event.target.value === "" ? undefined : event.target.value,
                      }),
                      replace: true,
                    })
                  }
                />
              </div>
              <fieldset className="segmented">
                <legend className="sr-only">{t("contacts.show")}</legend>
                <button
                  type="button"
                  aria-pressed={search.role === undefined}
                  onClick={() =>
                    navigate({ search: (current) => ({ ...current, role: undefined }) })
                  }
                >
                  {t("contacts.role.all")}
                </button>
                {ROLES.map((role) => (
                  <button
                    key={role}
                    type="button"
                    aria-pressed={search.role === role}
                    onClick={() => navigate({ search: (current) => ({ ...current, role }) })}
                  >
                    {t(`contacts.role.${role}`)}
                  </button>
                ))}
              </fieldset>
              <label className="check">
                <input
                  type="checkbox"
                  checked={search.inactive === 1}
                  onChange={(event) =>
                    navigate({
                      search: (current) => ({
                        ...current,
                        inactive: event.target.checked ? 1 : undefined,
                      }),
                    })
                  }
                />
                <span>{t("contacts.inactive")}</span>
              </label>
              <span className="grow" />
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => setEditing({ contact: BLANK_CONTACT })}
              >
                <Icon name="plus" />
                {t("contacts.add")}
              </button>
            </div>
            {view.contacts.length === 0 ? (
              view.customers + view.suppliers + view.employees === 0 ? (
                <div className="card pattern-blocks">
                  <div className="empty">
                    <h2>{t("contacts.empty.title")}</h2>
                    <p>{t("contacts.empty.body")}</p>
                  </div>
                </div>
              ) : (
                <p>{t("contacts.none")}</p>
              )
            ) : (
              <TableScroll>
                <table className="table">
                  <caption className="sr-only">{t("contacts.caption")}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{t("contacts.column.number")}</th>
                      <th scope="col">{t("contacts.column.name")}</th>
                      <th scope="col">{t("contacts.column.roles")}</th>
                      <th scope="col">{t("contacts.column.email")}</th>
                      <th scope="col">{t("contacts.column.place")}</th>
                      <th scope="col">{t("contacts.column.status")}</th>
                      <th scope="col">
                        <span className="sr-only">{t("contacts.column.actions")}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {view.contacts.map((contact) => (
                      <ContactRow
                        key={contact.id}
                        contact={contact}
                        onOpen={() => void open(contact)}
                      />
                    ))}
                  </tbody>
                </table>
              </TableScroll>
            )}
          </>
        )}
      </div>
      <ContactDrawer
        draft={editing}
        next={next}
        onClose={() => setEditing(null)}
        onDone={announce}
      />
      <BusinessDrawer
        view={business.data ?? null}
        isOpen={settingUp}
        onClose={() => setSettingUp(false)}
        onDone={announce}
      />
    </main>
  );
}

function nextNote(t: ReturnType<typeof useT>, next: string): string {
  return next === "" ? t("contacts.next.none") : t("contacts.next", { number: next });
}

function ContactRow(props: { contact: ContactSummary; onOpen: () => void }) {
  const t = useT();
  const { contact } = props;
  const numbers = [contact.customerNumber, contact.supplierNumber, contact.employeeNumber].filter(
    (number) => number !== "",
  );
  const roles = [
    contact.customer ? t("contacts.roles.customer") : null,
    contact.supplier ? t("contacts.roles.supplier") : null,
    contact.employee ? t("contacts.roles.employee") : null,
  ].filter((role) => role !== null);
  const place = [contact.city, contact.country].filter((part) => part !== "").join(", ");
  return (
    <tr className="table-row-h">
      <td>
        {numbers.map((number, at) => (
          <Fragment key={number}>
            {at > 0 && " · "}
            <span className="contact-number">{number}</span>
          </Fragment>
        ))}
      </td>
      <td className="col-words">
        <Link to="/business/contact/$id" params={{ id: contact.id }}>
          {contact.name}
        </Link>
      </td>
      <td>{roles.join(", ")}</td>
      <td>{contact.email}</td>
      <td>{place}</td>
      <td>
        <ActiveStatus
          active={contact.active}
          activeWords={t("business.status.active")}
          inactiveWords={t("business.status.inactive")}
        />
      </td>
      <td>
        <div className="row-actions">
          <button
            type="button"
            className="btn btn-icon"
            aria-label={t("contacts.edit", { name: contact.name })}
            title={t("contacts.edit", { name: contact.name })}
            onClick={props.onOpen}
          >
            <Icon name="edit" />
          </button>
        </div>
      </td>
    </tr>
  );
}
