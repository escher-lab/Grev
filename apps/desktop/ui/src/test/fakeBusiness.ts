// A stand-in for the business's side of the engine: its details, contacts, terms, tax codes and
// rates, packs and series, kept in memory. Every name and figure is made up.

import type {
  AccountRef,
  Answer,
  BusinessDetailsInput,
  BusinessView,
  Command,
  CommodityView,
  ContactInput,
  ContactSummary,
  DocumentFile,
  DocumentFormat,
  ErrorReport,
  Outcome,
  Query,
  Reversible,
  ScheduleView,
  SeriesView,
  TaxCodeInput,
  TaxCodeView,
  TaxPackView,
  TaxRateInput,
  TaxRateView,
  TermsInput,
  TermsView,
  VatLeftOut,
} from "../engine";
import { type BusinessAtAGlance, fakeInvoices } from "./fakeInvoices";

export interface FakeBusiness {
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
  /** What the latest command did, for Undo to say, once. */
  takeAction: () => Reversible | null;
  /** Takes back the latest document marked as sent, or saved as the copy sent. */
  undoSend: () => void;
  /** A contact as lists show it, by id; null where there is none. */
  contactSummary: (id: string) => ContactSummary | null;
  /** What the Overview says of the business; null until it is set up. */
  overview: () => BusinessAtAGlance | null;
}

/** The day the stand-in counts from. */
const TODAY = "2027-01-15";

function failure(code: string, details: Record<string, string> = {}): ErrorReport {
  return { code, message: code, details };
}

const BLANK_ADDRESS = { lines: "", postcode: "", city: "", region: "", country: "" };

/** The pictures a document can show, by the ending of their file's name. */
const PICTURES: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
};

function contactOf(name: string, patch: Partial<ContactInput>): ContactInput {
  return {
    name,
    customer: true,
    supplier: false,
    employee: false,
    customerNumber: "",
    supplierNumber: "",
    employeeNumber: "",
    contact: "",
    email: "",
    phone: "",
    address: BLANK_ADDRESS,
    delivery: BLANK_ADDRESS,
    vatId: "",
    taxNumber: "",
    registration: "",
    endpointScheme: "",
    endpointId: "",
    buyerReference: "",
    iban: "",
    bic: "",
    currency: "",
    terms: "",
    taxCode: "",
    exemptReason: "",
    exemptCertificate: "",
    exemptUntil: "",
    incomeAccount: "",
    expenseAccount: "",
    cardAccount: "",
    pricesIncludeTax: false,
    discount: "",
    creditLimit: "",
    language: "",
    documentFormat: "pdf",
    notes: "",
    active: true,
    ...patch,
  };
}

/** The packs, as the engine would offer them on the stand-in's day. */
function packs(installed: (code: string) => boolean): TaxPackView[] {
  return [
    {
      id: "us",
      name: "United States sales tax",
      checked: "2026-12-01",
      reclaimed: false,
      choices: [
        { code: "OR", name: "Oregon", rate: null, installed: false, none: true },
        { code: "WA", name: "Washington", rate: "6.5", installed: installed("WA"), none: false },
        { code: "WI", name: "Wisconsin", rate: "5", installed: installed("WI"), none: false },
      ],
      exemptions: [
        { code: "resale", name: "Resale" },
        { code: "nonprofit", name: "Non-profit organization" },
      ],
    },
    {
      id: "de",
      name: "German VAT (small pack, for e-invoices)",
      checked: "2026-12-01",
      reclaimed: true,
      choices: [
        {
          code: "DE19",
          name: "VAT at the standard rate",
          rate: "19",
          installed: installed("DE19"),
          none: false,
        },
      ],
      exemptions: [],
    },
  ];
}

export function fakeBusiness(
  usd: CommodityView,
  options: {
    setUp: boolean;
    /** Whether payments have been recorded, with something left on account. */
    payments?: boolean;
    /** Keeps a picture as a filed document, as a logo given as a file is kept; returns its id. */
    keepPicture?: (file: DocumentFile, mediaType: string) => string;
    /** What the bakery takes its documents as; PDF where not said. */
    bakeryTakes?: DocumentFormat;
    /** Whether the bakery has a job, a cost waiting to be charged on and an issued quote. */
    jobs?: boolean;
    /** Whether its records came from GnuCash, with what Grev never makes itself: two accounts
     * for what customers owe, a tax that is a fixed amount, and a closed series. */
    fromGnucash?: boolean;
    /** Another currency the bakery owes an invoice in, past due. */
    lateIn?: CommodityView;
    /** Another currency the bakery has two quotes in, one of them accepted. */
    quotesIn?: CommodityView;
    /** Another currency the bakery has paid in, with something left on account. */
    paymentsIn?: CommodityView;
    /** Another currency the bakery's job has an invoice and a cost in. */
    jobsIn?: CommodityView;
    /** Another currency the bakery has two drafts in, one before there is a rate for it. */
    draftsIn?: CommodityView;
    /** Another currency the bakery usually pays in. */
    usuallyIn?: CommodityView;
    /** The VAT in what an invoice in another currency comes to, or why it has no figure. */
    vat?: number | VatLeftOut;
    /** The schedule of a repeating invoice to the bakery. */
    repeating?: ScheduleView;
    /** Whether two documents came to less than nothing: an invoice and a bill. */
    belowNothing?: boolean;
    /** Whether the business has said where differences are written off. */
    writesOff?: boolean;
    /** Whether the bakery has been paid something back, less a charge. */
    refundCharged?: boolean;
    /** How many invoices, each paid in full, the bakery was sent before the rest. */
    older?: number;
  },
): FakeBusiness {
  let setUp = options.setUp;
  let details: BusinessDetailsInput = {
    name: setUp ? "Harbor Lane Studio (made up)" : "",
    address: setUp
      ? {
          lines: "1 Example Street",
          postcode: "98101",
          city: "Seattle",
          region: "WA",
          country: "US",
        }
      : BLANK_ADDRESS,
    contact: "",
    email: "",
    phone: setUp ? "+1 555 0100" : "",
    website: "",
    vatId: "",
    taxNumber: "",
    registration: "",
    salesTaxPermit: setUp ? "000-111-222" : "",
    smallBusiness: false,
    iban: "",
    bic: "",
    paymentWords: "",
    logo: "",
    language: "en",
    terms: "",
    receivable: "",
    payable: "",
    discountAllowed: "",
    discountReceived: "",
    writeOff: "",
  };
  const account = (id: string, path: string, kind: AccountRef["kind"]): AccountRef => ({
    id,
    path,
    kind,
    commodity: usd,
  });
  let receivable: AccountRef[] = setUp
    ? [
        account("acc-receivable", "Assets:Accounts receivable", "asset"),
        ...(options.fromGnucash ? [account("acc-debtors", "Assets:Trade debtors", "asset")] : []),
      ]
    : [];
  let payable: AccountRef[] = setUp
    ? [account("acc-payable", "Liabilities:Accounts payable", "liability")]
    : [];
  let made = 0;
  const id = (prefix: string) => {
    made += 1;
    return `${prefix}-${made}`;
  };

  interface Contact {
    id: string;
    contact: ContactInput;
  }
  let contacts: Contact[] = setUp
    ? [
        {
          id: "contact-bakery",
          contact: contactOf("Harbor Lane Bakery (made up)", {
            customerNumber: "C-0001",
            email: "orders@example.com",
            address: { ...BLANK_ADDRESS, city: "Seattle", country: "US" },
            documentFormat: options.bakeryTakes ?? "pdf",
          }),
        },
        {
          id: "contact-mill",
          contact: contactOf("Northmill Paper (made up)", {
            customer: false,
            supplier: true,
            supplierNumber: "S-0001",
          }),
        },
        {
          id: "contact-old",
          contact: contactOf("Old Pier Cafe (made up)", {
            customerNumber: "C-0002",
            active: false,
          }),
        },
      ]
    : [];

  let terms: { id: string; terms: TermsInput }[] = [];
  let rates: { id: string; rate: TaxRateInput; pack: string }[] = [];
  let codes: { id: string; code: TaxCodeInput; pack: string }[] = [];
  let series: SeriesView[] = [];
  if (options.fromGnucash) {
    const rate = (code: string, name: string, values: TaxRateInput["values"]) => ({
      id: `rate-${code.toLowerCase()}`,
      pack: "gnucash",
      rate: {
        code,
        name,
        salesAccount: "Liabilities:Sales tax payable",
        purchasesAccount: "",
        active: true,
        values,
      },
    });
    rates = [
      rate("SALES-TAX", "Sales tax", [
        { id: "value-sales-tax", from: "2020-01-01", rate: "8.75", source: "GnuCash" },
      ]),
      rate("RECYCLING-0.50", "Recycling fees", []),
    ];
    const code = (name: string, rateIds: string[]) => ({
      id: `code-${name.toLowerCase()}`,
      pack: "gnucash",
      code: {
        code: name,
        name,
        sales: true,
        purchases: true,
        recoverable: false,
        selfAssessed: false,
        category: "" as const,
        exemptionCode: "",
        exemptionReason: "",
        discountLowers: false,
        notes: {},
        active: true,
        rates: rateIds,
      },
    });
    codes = [
      code("RECYCLING", ["rate-sales-tax", "rate-recycling-0.50"]),
      code("SALES-TAX", ["rate-sales-tax"]),
    ];
  }
  const isFixed = (one: { rate: TaxRateInput; pack: string }) =>
    one.pack === "gnucash" && one.rate.values.length === 0;

  const makeSeries = () => {
    series = [
      ["invoice", "Invoices", "INV-{year}-{number:4}", true, "INV-2027-0001"],
      ["credit_note", "Credit notes", "CN-{year}-{number:4}", true, "CN-2027-0001"],
      ["customer", "Customers", "C-{number:4}", false, "C-0003"],
      ["supplier", "Suppliers", "S-{number:4}", false, "S-0002"],
    ].map(([kind, name, pattern, yearly, next]) => ({
      id: id("series"),
      series: {
        kind: kind as SeriesView["series"]["kind"],
        name: name as string,
        pattern: pattern as string,
        yearly: yearly as boolean,
        first: 1,
        active: true,
      },
      next: next as string,
    }));
    if (options.fromGnucash) {
      series.push({
        id: id("series"),
        series: {
          kind: "invoice",
          name: "GnuCash invoices",
          pattern: "{number:6}",
          yearly: false,
          first: 13,
          active: false,
        },
        next: "",
      });
    }
  };
  if (setUp) {
    makeSeries();
  }

  /** The next number of a role: one more than the highest written C-0000 or S-0000. */
  const nextNumber = (prefix: string, numbers: string[]) => {
    if (!setUp) {
      return "";
    }
    const highest = numbers
      .map((number) => Number.parseInt(number.slice(prefix.length), 10))
      .filter((number) => Number.isFinite(number))
      .reduce((most, number) => Math.max(most, number), 0);
    return `${prefix}${String(highest + 1).padStart(4, "0")}`;
  };

  const summary = (one: Contact): ContactSummary => ({
    id: one.id,
    name: one.contact.name,
    customer: one.contact.customer,
    supplier: one.contact.supplier,
    employee: one.contact.employee,
    customerNumber: one.contact.customerNumber,
    supplierNumber: one.contact.supplierNumber,
    employeeNumber: one.contact.employeeNumber,
    email: one.contact.email,
    phone: one.contact.phone,
    city: one.contact.address.city,
    country: one.contact.address.country,
    active: one.contact.active,
  });

  const next = () => ({
    customer: nextNumber(
      "C-",
      contacts.map((one) => one.contact.customerNumber),
    ),
    supplier: nextNumber(
      "S-",
      contacts.map((one) => one.contact.supplierNumber),
    ),
    employee: "",
  });

  const rateToday = (rate: TaxRateInput): string | null =>
    [...rate.values]
      .filter((value) => value.from <= TODAY)
      .sort((a, b) => a.from.localeCompare(b.from))
      .pop()?.rate ?? null;

  const rateView = (one: { id: string; rate: TaxRateInput; pack: string }): TaxRateView => ({
    id: one.id,
    rate: one.rate,
    pack: one.pack,
    salesAccount:
      one.rate.salesAccount === ""
        ? null
        : account(`acc-${one.rate.salesAccount}`, one.rate.salesAccount, "liability"),
    purchasesAccount: null,
    today: rateToday(one.rate),
    fixed: isFixed(one),
    usedBy: codes.filter((code) => code.code.rates.includes(one.id)).map((code) => code.code.code),
  });

  const codeView = (one: { id: string; code: TaxCodeInput; pack: string }): TaxCodeView => {
    const parts = one.code.rates
      .map((rateId) => rates.find((rate) => rate.id === rateId))
      .filter((rate) => rate !== undefined);
    const values = parts.map((rate) => rateToday(rate.rate));
    return {
      id: one.id,
      code: one.code,
      rates: parts.map((rate) => ({ id: rate.id, code: rate.rate.code, name: rate.rate.name })),
      pack: one.pack,
      rate: values.some((value) => value === null)
        ? null
        : String(values.reduce((sum, value) => sum + Number(value), 0)),
      fixed: parts.some(isFixed),
      inUse: contacts.some((contact) => contact.contact.taxCode === one.id),
    };
  };

  const termsView = (one: { id: string; terms: TermsInput }): TermsView => ({
    id: one.id,
    terms: one.terms,
    exampleDate: TODAY,
    exampleDue: one.terms.kind === "days" ? "2027-02-14" : "2027-02-10",
    exampleDiscount: one.terms.discount === "" ? null : "2027-01-25",
    inUse: contacts.some((contact) => contact.contact.terms === one.id) || details.terms === one.id,
  });

  const business = (): BusinessView => ({
    setUp,
    details: {
      ...details,
      receivable: receivable[0]?.path ?? "",
      payable: payable[0]?.path ?? "",
    },
    receivable,
    payable,
    customers: contacts.filter((one) => one.contact.customer).length,
    suppliers: contacts.filter((one) => one.contact.supplier).length,
    employees: contacts.filter((one) => one.contact.employee).length,
    taxCodes: codes.length,
    languages: ["en", "de"],
  });

  const checkContact = (contact: ContactInput, except?: string): ContactInput => {
    if (contact.name.trim() === "") {
      throw failure("contact.name_required");
    }
    if (!contact.customer && !contact.supplier && !contact.employee) {
      throw failure("contact.role_required");
    }
    const numbers = next();
    const filled = {
      ...contact,
      customerNumber: contact.customer ? contact.customerNumber || numbers.customer : "",
      supplierNumber: contact.supplier ? contact.supplierNumber || numbers.supplier : "",
    };
    const taken = contacts.some(
      (other) =>
        other.id !== except &&
        filled.customerNumber !== "" &&
        other.contact.customerNumber === filled.customerNumber,
    );
    if (taken) {
      throw failure("contact.number_taken", { role: "customer", number: filled.customerNumber });
    }
    return filled;
  };

  const invoices = fakeInvoices(
    usd,
    () => contacts.map(summary),
    (role) => (role === "receivable" ? (receivable[0] ?? null) : (payable[0] ?? null)),
    {
      seeded: setUp,
      payments: options.payments === true,
      jobs: options.jobs === true,
      fromGnucash: options.fromGnucash === true,
      lateIn: options.lateIn,
      quotesIn: options.quotesIn,
      paymentsIn: options.paymentsIn,
      jobsIn: options.jobsIn,
      draftsIn: options.draftsIn,
      usuallyIn: options.usuallyIn,
      vat: options.vat,
      repeating: options.repeating,
      belowNothing: options.belowNothing,
      writesOff: options.writesOff,
      refundCharged: options.refundCharged,
      formatOf: (contactId) =>
        contacts.find((one) => one.id === contactId)?.contact.documentFormat ?? "pdf",
      older: options.older,
    },
  );

  return {
    takeAction: invoices.takeAction,
    undoSend: invoices.undoSend,
    contactSummary: (contactId) => {
      const found = contacts.find((one) => one.id === contactId);
      return found ? summary(found) : null;
    },
    overview: () => (setUp ? invoices.overview() : null),
    dispatch: (command) => {
      switch (command.type) {
        case "setBusinessDetails": {
          if (command.name.trim() === "") {
            throw failure("business.name_required");
          }
          const { type: _type, logoFile, ...input } = command;
          let logo = input.logo;
          if (logoFile) {
            const mediaType = PICTURES[logoFile.fileName.split(".").pop()?.toLowerCase() ?? ""];
            if (!mediaType || !options.keepPicture) {
              throw failure("business.logo_unreadable", { title: logoFile.fileName });
            }
            logo = options.keepPicture(logoFile, mediaType);
          }
          details = { ...input, logo, receivable: "", payable: "" };
          // An account that already holds what is owed changes nothing.
          const has = (accounts: AccountRef[], path: string) =>
            path === "" || accounts.some((one) => one.path === path);
          if (!has(receivable, command.receivable)) {
            receivable = [account("acc-receivable", command.receivable, "asset")];
          }
          if (!has(payable, command.payable)) {
            payable = [account("acc-payable", command.payable, "liability")];
          }
          if (!setUp) {
            setUp = true;
            makeSeries();
          }
          return { type: "businessSet" };
        }
        case "createContact": {
          const { type: _type, ...input } = command;
          const made = { id: id("contact"), contact: checkContact(input) };
          contacts = [...contacts, made];
          return { type: "contactCreated", id: made.id };
        }
        case "editContact": {
          const contact = checkContact(command.contact, command.id);
          contacts = contacts.map((one) => (one.id === command.id ? { ...one, contact } : one));
          return { type: "contactEdited", id: command.id };
        }
        case "deleteContact":
          contacts = contacts.filter((one) => one.id !== command.id);
          return { type: "contactDeleted", id: command.id };
        case "saveTerms": {
          if (command.terms.name.trim() === "") {
            throw failure("terms.name_required");
          }
          const termsId = command.id ?? id("terms");
          terms = command.id
            ? terms.map((one) =>
                one.id === command.id ? { id: termsId, terms: command.terms } : one,
              )
            : [...terms, { id: termsId, terms: command.terms }];
          return { type: "termsSaved", id: termsId };
        }
        case "deleteTerms":
          terms = terms.filter((one) => one.id !== command.id);
          return { type: "termsDeleted", id: command.id };
        case "saveTaxRate": {
          if (command.rate.code.trim() === "") {
            throw failure("tax.code_required");
          }
          const rateId = command.id ?? id("rate");
          const pack = rates.find((one) => one.id === rateId)?.pack ?? "";
          rates = command.id
            ? rates.map((one) =>
                one.id === command.id ? { id: rateId, rate: command.rate, pack } : one,
              )
            : [...rates, { id: rateId, rate: command.rate, pack }];
          return { type: "taxRateSaved", id: rateId };
        }
        case "deleteTaxRate":
          rates = rates.filter((one) => one.id !== command.id);
          return { type: "taxRateDeleted", id: command.id };
        case "saveTaxCode": {
          if (command.code.code.trim() === "") {
            throw failure("tax.code_required");
          }
          const codeId = command.id ?? id("code");
          const pack = codes.find((one) => one.id === codeId)?.pack ?? "";
          codes = command.id
            ? codes.map((one) =>
                one.id === command.id ? { id: codeId, code: command.code, pack } : one,
              )
            : [...codes, { id: codeId, code: command.code, pack }];
          return { type: "taxCodeSaved", id: codeId };
        }
        case "deleteTaxCode":
          codes = codes.filter((one) => one.id !== command.id);
          return { type: "taxCodeDeleted", id: command.id };
        case "installTaxPack": {
          if (command.salesAccount.trim() === "") {
            throw failure("tax.pack_sales_account");
          }
          let installedCodes = 0;
          let installedRates = 0;
          for (const choice of command.choices) {
            const value = choice === "WA" ? "6.5" : choice === "WI" ? "5" : "19";
            if (codes.some((one) => one.code.code === choice)) {
              continue;
            }
            const rateId = id("rate");
            rates = [
              ...rates,
              {
                id: rateId,
                pack: command.pack,
                rate: {
                  code: choice,
                  name: choice === "WA" ? "Washington" : choice,
                  salesAccount: command.accountPerRate
                    ? `${command.salesAccount}:${choice}`
                    : command.salesAccount,
                  purchasesAccount: command.purchasesAccount,
                  active: true,
                  values: [{ id: id("value"), from: "2020-01-01", rate: value, source: "made up" }],
                },
              },
            ];
            codes = [
              ...codes,
              {
                id: id("code"),
                pack: command.pack,
                code: {
                  code: choice,
                  name: choice === "WA" ? "Washington" : choice,
                  sales: true,
                  purchases: true,
                  recoverable: command.pack === "de",
                  selfAssessed: false,
                  category: command.pack === "de" ? "S" : "",
                  exemptionCode: "",
                  exemptionReason: "",
                  discountLowers: command.pack === "de",
                  notes: {},
                  active: true,
                  rates: [rateId],
                },
              },
            ];
            installedCodes += 1;
            installedRates += 1;
          }
          return { type: "taxPackInstalled", codes: installedCodes, rates: installedRates };
        }
        case "importTaxRates":
          return { type: "taxRatesImported", count: 2 };
        case "saveSeries": {
          const seriesId = command.id ?? id("series");
          const view: SeriesView = {
            id: seriesId,
            series: command.series,
            next: command.series.pattern
              .replace("{year}", "2027")
              .replace(/\{number(:\d+)?\}/, "0001"),
          };
          series = command.id
            ? series.map((one) => (one.id === command.id ? view : one))
            : [...series, view];
          return { type: "seriesSaved", id: seriesId };
        }
        default:
          return invoices.dispatch(command);
      }
    },
    query: (query) => {
      switch (query.type) {
        case "business":
          return { type: "business", ...business() };
        case "contacts": {
          const words = query.search
            .toLowerCase()
            .split(/\s+/)
            .filter((word) => word !== "");
          const listed = contacts
            .filter((one) => query.inactive || one.contact.active)
            .filter((one) => (query.role ? one.contact[query.role] : true))
            .filter((one) => {
              const text =
                `${one.contact.name} ${one.contact.customerNumber} ${one.contact.supplierNumber} ${one.contact.email} ${one.contact.address.city}`.toLowerCase();
              return words.every((word) => text.includes(word));
            })
            .sort((a, b) => a.contact.name.localeCompare(b.contact.name));
          return {
            type: "contacts",
            contacts: listed.map(summary),
            customers: contacts.filter((one) => one.contact.customer).length,
            suppliers: contacts.filter((one) => one.contact.supplier).length,
            employees: contacts.filter((one) => one.contact.employee).length,
            inactive: contacts.filter((one) => !one.contact.active).length,
            next: next(),
          };
        }
        case "contact": {
          const found = contacts.find((one) => one.id === query.id);
          if (!found) {
            throw failure("contact.not_found", { reference: query.id });
          }
          return {
            type: "contact",
            id: found.id,
            contact: found.contact,
            currency: null,
            terms: null,
            taxCode: null,
            incomeAccount: null,
            expenseAccount: null,
            cardAccount: null,
            deletable: true,
          };
        }
        case "terms":
          return {
            type: "terms",
            terms: terms.map(termsView),
            defaultTerms: details.terms === "" ? null : details.terms,
          };
        case "taxCodes":
          return {
            type: "taxCodes",
            on: query.on ?? TODAY,
            codes: codes.map(codeView),
            rates: rates.map(rateView),
          };
        case "taxPacks":
          return {
            type: "taxPacks",
            packs: packs((code) => codes.some((one) => one.code.code === code)),
          };
        case "previewTaxRates":
          return {
            type: "previewTaxRates",
            layout: query.layout ?? {
              encoding: "",
              delimiter: ",",
              skip: 0,
              header: true,
              code: 1,
              name: 0,
              rate: 2,
              written: "percent",
              decimal: "point",
              from: 3,
              dateOrder: "ymd",
            },
            complete: true,
            header: ["Location", "Location Code", "Rate", "Effective Date"],
            rows: [["Alpha (made up)", "A1", "2.25", "2027-04-01"]],
            columns: 4,
            lines: [
              {
                line: 2,
                code: "A1",
                name: "Alpha (made up)",
                rate: "2.25",
                from: "2027-04-01",
                change: "new",
              },
            ],
            count: 1,
            problems: [{ line: 3, code: "tax.line_rate", text: "x" }],
          };
        case "series":
          return { type: "series", series };
        default:
          return invoices.query(query);
      }
    },
  };
}
