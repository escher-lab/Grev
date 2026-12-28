// The stand-in engine's business reports and reminders: the made-up bakery owes two invoices,
// one past due and part paid; the made-up cafe owes one long past due; the made-up paper mill
// is owed for a bill. Sales are taxed by a state and a city, one sale is exempt for resale,
// and one job earns more than it costs. Enough to show every report, each of its choices, and
// a reminder going up a level each time one is sent.

import {
  type AccountRef,
  type AgeingGroup,
  type AgeingRow,
  type Answer,
  type BusinessReportBody,
  type BusinessReportQuery,
  type BusinessReportView,
  type CommodityView,
  type ContactLink,
  type ContactSummary,
  EngineError,
  type InvoiceLink,
  type JournalRow,
  type Query,
  type ReminderDue,
  type ReminderSent,
  type RemindersView,
  type SendReminder,
  type SentReminder,
  type TaxLink,
} from "../engine";

export interface FakeBusinessReports {
  query: (query: Query) => Answer | null;
  /** Sends a customer the reminder due next, as the desktop app does, keeping its letter. */
  sendReminder: (request: SendReminder) => SentReminder;
  /** Takes back the latest reminder sent, as undo does. */
  undoSend: () => void;
}

const TODAY = "2026-12-21";

export function fakeBusinessReports(
  usd: CommodityView,
  contactOf: (id: string) => ContactSummary | null,
): FakeBusinessReports {
  const link = (id: string, name: string): ContactLink => ({ id, name });
  const bakery = link("contact-bakery", "Harbor Lane Bakery (made up)");
  const cafe = link("contact-old", "Old Pier Cafe (made up)");
  const mill = link("contact-mill", "Northmill Paper (made up)");
  const receivable: AccountRef = {
    id: "acc-receivable",
    path: "Assets:Accounts receivable",
    kind: "asset",
    commodity: usd,
  };
  const document = (
    id: string,
    kind: InvoiceLink["kind"],
    number: string,
    date: string,
    total: string,
  ): InvoiceLink => ({ id, kind, state: "issued", number, date, total });
  const first = document("inv-1", "invoice", "INV-2026-0001", "2026-10-02", "350.00");
  const second = document("inv-2", "invoice", "INV-2026-0002", "2026-12-10", "100.00");
  const cafes = document("inv-3", "invoice", "INV-2026-0003", "2026-07-01", "80.00");
  const bill = document("bill-1", "bill", "B-2026-0001", "2026-12-01", "120.00");
  const state: TaxLink = { id: "rate-wa", code: "WA", name: "Washington (made up)" };
  const city: TaxLink = { id: "rate-sea", code: "WA-SEA", name: "Seattle (made up)" };
  const sea: TaxLink = { id: "code-sea", code: "SEA", name: "Seattle sales tax (made up)" };
  const job = { id: "job-1", number: "J-0001", name: "Shop fit-out" };
  let sent: ReminderSent[] = [];

  const ageingRow = (
    contact: ContactLink | null,
    buckets: string[],
    total: string,
    oldest: string | null,
    credit = "0.00",
  ): AgeingRow => ({
    contact: contact?.id ?? null,
    contactName: contact?.name ?? "",
    buckets,
    credit,
    total,
    oldest,
  });

  function ageing(query: BusinessReportQuery, on: string): BusinessReportBody {
    const sales = query.report === "receivables-ageing";
    let rows: AgeingRow[] = sales
      ? [
          ageingRow(bakery, ["100.00", "0.00", "250.00", "0.00", "0.00"], "350.00", "2026-11-01"),
          // The cafe paid 30.00 that waits to be set against something.
          ageingRow(
            cafe,
            ["0.00", "0.00", "0.00", "0.00", "80.00"],
            "50.00",
            "2026-07-31",
            "-30.00",
          ),
        ]
      : [ageingRow(mill, ["120.00", "0.00", "0.00", "0.00", "0.00"], "120.00", "2026-12-31")];
    if (query.sort === "total") {
      rows = [...rows].sort((a, b) => Number(b.total) - Number(a.total));
    } else if (query.sort === "oldest") {
      rows = [...rows].sort((a, b) => (a.oldest ?? "").localeCompare(b.oldest ?? ""));
    }
    const group: AgeingGroup = {
      currency: usd,
      rows,
      total: sales
        ? ageingRow(null, ["100.00", "0.00", "250.00", "0.00", "80.00"], "400.00", null, "-30.00")
        : ageingRow(null, ["120.00", "0.00", "0.00", "0.00", "0.00"], "120.00", null),
    };
    return {
      type: "ageing",
      side: sales ? "sales" : "purchases",
      on,
      basis: query.basis,
      sort: query.sort,
      groups: [group],
    };
  }

  function statement(contact: ContactSummary, to: string): BusinessReportBody {
    return {
      type: "statement",
      contact,
      side: "sales",
      accounts: [
        {
          account: receivable,
          currency: usd,
          before: "0.00",
          lines: [
            {
              transaction: "txn-inv-1",
              date: first.date,
              kind: "invoice",
              invoice: first.id,
              number: first.number,
              description: "",
              due: "2026-11-01",
              amount: "350.00",
              balance: "350.00",
              open: "250.00",
            },
            {
              transaction: "txn-pay-1",
              date: "2026-11-20",
              kind: "payment",
              invoice: null,
              number: "",
              description: "Part payment by card",
              due: null,
              amount: "-100.00",
              balance: "250.00",
              open: "0.00",
            },
            {
              transaction: "txn-inv-2",
              date: second.date,
              kind: "invoice",
              invoice: second.id,
              number: second.number,
              description: "",
              due: "2027-01-09",
              amount: "100.00",
              balance: "350.00",
              open: "100.00",
            },
          ],
          after: to < "2026-12-10" ? "250.00" : "350.00",
          buckets: ["100.00", "0.00", "250.00", "0.00", "0.00"],
          credit: "0.00",
        },
      ],
    };
  }

  function journal(query: BusinessReportQuery): BusinessReportBody {
    const row = (
      invoice: InvoiceLink,
      contact: ContactLink,
      net: string,
      tax: string,
      settled: string,
    ): JournalRow => {
      const total = invoice.total;
      const open = (Number(total) - Number(settled)).toFixed(2);
      return { invoice, contact, taxPoint: invoice.date, net, tax, total, settled, open };
    };
    const byTax =
      query.taxCode !== undefined ||
      query.jurisdiction !== undefined ||
      query.untaxed !== undefined ||
      query.noTaxCode;
    let rows = [
      row(first, bakery, "328.64", "21.36", "100.00"),
      row(cafes, cafe, "80.00", "0.00", "0.00"),
      row(bill, mill, "120.00", "0.00", "0.00"),
      row(second, bakery, "93.90", "6.10", "0.00"),
    ];
    if (query.contact !== undefined) {
      rows = rows.filter((one) => one.contact.id === query.contact);
    }
    if (query.side !== undefined) {
      rows = rows.filter((one) => (one.invoice.kind === "bill") === (query.side === "purchases"));
    }
    if (query.untaxed !== undefined) {
      // Only the cafe is exempt, and it buys for resale.
      const { untaxed } = query;
      rows = rows.filter(
        (one) =>
          one.contact.id === cafe.id && untaxed.type === "exemption" && untaxed.reason === "resale",
      );
    } else if (query.noTaxCode) {
      // What is under no code is taxed nothing, whichever side it is on.
      rows = rows.filter((one) => Number(one.tax) === 0);
    } else if (byTax) {
      rows = rows.filter((one) => Number(one.tax) > 0);
    }
    const add = (pick: (one: JournalRow) => string) =>
      rows.reduce((sum, one) => sum + Number(pick(one)), 0).toFixed(2);
    return {
      type: "journal",
      byTax,
      groups:
        rows.length === 0
          ? []
          : [
              {
                currency: usd,
                rows,
                total: {
                  documents: rows.length,
                  net: add((one) => one.net),
                  tax: add((one) => one.tax),
                  total: add((one) => one.total),
                  settled: add((one) => one.settled),
                  open: add((one) => one.open),
                },
              },
            ],
    };
  }

  function body(query: BusinessReportQuery, to: string): BusinessReportBody {
    switch (query.report) {
      case "receivables-ageing":
      case "payables-ageing":
        return ageing(query, to);
      case "contact-statement": {
        const contact = query.contact === undefined ? null : contactOf(query.contact);
        return contact === null ? { type: "chooseContact" } : statement(contact, to);
      }
      case "sales-by-customer":
        return {
          type: "byContact",
          side: "sales",
          groups: [
            {
              currency: usd,
              rows: [
                {
                  contact: bakery,
                  documents: 2,
                  net: "422.54",
                  tax: "27.46",
                  total: "450.00",
                  costs: "60.00",
                  margin: "362.54",
                },
                {
                  contact: cafe,
                  documents: 1,
                  net: "80.00",
                  tax: "0.00",
                  total: "80.00",
                  costs: "0.00",
                  margin: "80.00",
                },
              ],
              total: {
                contact: null,
                documents: 3,
                net: "502.54",
                tax: "27.46",
                total: "530.00",
                costs: "60.00",
                margin: "442.54",
              },
            },
          ],
        };
      case "purchases-by-supplier":
        return {
          type: "byContact",
          side: "purchases",
          groups: [
            {
              currency: usd,
              rows: [
                {
                  contact: mill,
                  documents: 1,
                  net: "120.00",
                  tax: "0.00",
                  total: "120.00",
                  costs: null,
                  margin: null,
                },
              ],
              total: {
                contact: null,
                documents: 1,
                net: "120.00",
                tax: "0.00",
                total: "120.00",
                costs: null,
                margin: null,
              },
            },
          ],
        };
      case "sales-tax-by-jurisdiction":
        return {
          type: "salesTax",
          groups: [
            {
              currency: usd,
              jurisdictions: [
                { rate: state, percents: ["6.5"], taxable: "422.54", tax: "27.46", documents: 2 },
                { rate: city, percents: ["3.85"], taxable: "422.54", tax: "16.27", documents: 2 },
              ],
              untaxed: [
                { reason: { type: "exemption", reason: "resale" }, amount: "80.00", documents: 1 },
              ],
              taxable: "422.54",
              untaxedTotal: "80.00",
              sales: "502.54",
              tax: "43.73",
            },
          ],
        };
      case "tax-by-code":
        return {
          type: "taxByCode",
          groups: [
            {
              currency: usd,
              rows: [
                {
                  code: sea,
                  total: false,
                  salesNet: "422.54",
                  salesTax: "43.73",
                  purchasesNet: "0.00",
                  purchasesTax: "0.00",
                  reclaimed: "0.00",
                },
                {
                  code: null,
                  total: false,
                  salesNet: "80.00",
                  salesTax: "0.00",
                  purchasesNet: "120.00",
                  purchasesTax: "0.00",
                  reclaimed: "0.00",
                },
              ],
              total: {
                code: null,
                total: true,
                salesNet: "502.54",
                salesTax: "43.73",
                purchasesNet: "120.00",
                purchasesTax: "0.00",
                reclaimed: "0.00",
              },
            },
          ],
        };
      case "job-profit":
        return {
          type: "jobProfit",
          rows: [
            {
              job,
              contact: bakery,
              open: true,
              income: "328.64",
              costs: "60.00",
              margin: "268.64",
            },
          ],
          total: {
            job: null,
            contact: null,
            open: true,
            income: "328.64",
            costs: "60.00",
            margin: "268.64",
          },
          otherCurrencies: 0,
        };
      default:
        return journal(query);
    }
  }

  function view(query: BusinessReportQuery): BusinessReportView {
    const today = query.today ?? TODAY;
    const asOf = query.report === "receivables-ageing" || query.report === "payables-ageing";
    const to = query.to ?? today;
    // Job profit asked for no dates covers each job's whole life, as the engine's does.
    const whole =
      query.report === "job-profit" &&
      query.preset === undefined &&
      query.from === undefined &&
      query.to === undefined;
    const from = asOf || whole ? null : (query.from ?? "2026-01-01");
    const contact = query.contact === undefined ? null : contactOf(query.contact);
    return {
      report: query.report,
      from,
      to,
      today,
      yearStart: "01-01",
      currency: usd,
      basis: query.basis,
      sort: query.sort,
      contact,
      side:
        query.report === "contact-statement" && contact !== null
          ? (query.side ?? "sales")
          : (query.side ?? null),
      taxCode: query.taxCode === sea.id ? sea : null,
      jurisdiction:
        query.jurisdiction === state.id ? state : query.jurisdiction === city.id ? city : null,
      untaxed: query.untaxed?.type === "code" ? null : (query.untaxed ?? null),
      noTaxCode: query.noTaxCode,
      job: query.job === job.id ? job : null,
      body: body(query, to),
    };
  }

  /** The bakery's first invoice is past due; the cafe's long past due. */
  function owing(): ReminderDue[] {
    const levelFor = (contact: string) =>
      Math.min(3, sent.filter((one) => one.contact.id === contact).length + 1);
    const lastFor = (contact: string) =>
      sent.filter((one) => one.contact.id === contact).at(-1) ?? null;
    const due = (
      contact: ContactLink,
      invoice: InvoiceLink,
      dueOn: string,
      days: number,
      open: string,
    ): ReminderDue => ({
      contact,
      currency: usd,
      items: [{ invoice, due: dueOn, days, open }],
      total: open,
      credit: "0.00",
      level: levelFor(contact.id),
      last: lastFor(contact.id),
    });
    // The same whatever the day, so that tests need not know today's date.
    return [
      due(bakery, first, "2026-11-01", 50, "250.00"),
      due(cafe, cafes, "2026-07-31", 143, "80.00"),
    ];
  }

  function reminders(on: string): RemindersView {
    return { on, due: owing(), sent: [...sent].reverse() };
  }

  return {
    query(query) {
      if (query.type === "businessReport") {
        const { type: _type, ...asked } = query;
        return { type: "businessReport", ...view(asked) };
      }
      if (query.type === "reminders") {
        return { type: "reminders", ...reminders(query.on ?? TODAY) };
      }
      return null;
    },
    sendReminder(request) {
      const on = request.on ?? TODAY;
      const due = owing().find((one) => one.contact.id === request.contact);
      if (due === undefined) {
        throw new EngineError({
          code: "reminder.nothing_overdue",
          message: `${request.contact} has nothing overdue on ${on}`,
          details: { contact: request.contact, currency: request.currency ?? "", on },
        });
      }
      const id = `reminder-${sent.length + 1}`;
      sent = [
        ...sent,
        {
          id,
          contact: due.contact,
          date: on,
          level: due.level,
          currency: usd,
          total: due.total,
          items: due.items.length,
          letter: `doc-${id}`,
        },
      ];
      return {
        id,
        copy: `doc-${id}`,
        fileName: `Reminder ${due.contact.name} ${on}.pdf`,
        mediaType: "application/pdf",
        level: due.level,
      };
    },
    undoSend() {
      sent = sent.slice(0, -1);
    },
  };
}
