// The stand-in engine's securities and prices: one share and one fund, made up, with a few
// prices typed and one from a file, and the euro's rate. Enough to walk every screen of
// Investments, add and change securities and prices, and bring in a file. Prices can be
// fetched too, as if from the internet: off until turned on, with a key held in memory.

import type {
  Answer,
  Command,
  CommodityView,
  ErrorReport,
  FetchProblem,
  FetchReport,
  FetchSettings,
  FetchSettingsView,
  Outcome,
  PriceFetchPlan,
  PricePreview,
  PriceSourceView,
  PriceView,
  Query,
  SecurityView,
  SymbolFound,
} from "../engine";

/** Fetching prices as the stand-in desktop app does it. */
export interface FakeFetching {
  fetchSettings: () => Promise<FetchSettingsView>;
  saveFetchSettings: (settings: FetchSettings) => Promise<FetchSettingsView>;
  savePriceKey: (key: string) => Promise<FetchSettingsView>;
  forgetPriceKey: () => Promise<FetchSettingsView>;
  fetchPrices: () => Promise<FetchReport>;
  searchSymbols: (words: string) => Promise<SymbolFound[]>;
  /** The key saved, which the screens must never show. */
  key: () => string | null;
}

export interface FakeInvest {
  dispatch: (command: Command) => Outcome["result"] | null;
  query: (query: Query) => Answer | null;
  fetching: FakeFetching;
}

/** The made-up key the stand-in refuses, as EODHD refuses a wrong one. */
export const REFUSED_KEY = "refused-key";

/** The last day the stand-in fetches up to. */
const FETCH_DAY = "2026-11-27";

function dayAfter(date: string): string {
  const day = new Date(`${date}T00:00:00Z`);
  day.setUTCDate(day.getUTCDate() + 1);
  return day.toISOString().slice(0, 10);
}

interface FakeSecurity {
  commodity: CommodityView;
  exchange: string;
  identifier: string;
  quoteSymbol: string;
  quoteCurrency: string;
  fetch: boolean;
  /** Paths of the accounts that hold it. */
  accounts: string[];
}

interface FakePrice {
  id: string;
  commodity: string;
  currency: string;
  date: string;
  price: string;
  source: PriceSourceView;
}

function failure(code: string, details: Record<string, string> = {}): ErrorReport {
  return { code, message: code, details };
}

export function fakeInvest(usd: CommodityView, eur: CommodityView): FakeInvest {
  const securities: FakeSecurity[] = [
    {
      commodity: {
        id: "nwt",
        kind: "security",
        code: "NWT",
        name: "Northwind Tools (made up)",
        scale: 4,
      },
      exchange: "NYSE",
      identifier: "XX0000000001",
      quoteSymbol: "",
      quoteCurrency: "",
      fetch: false,
      accounts: ["Assets:Brokerage:Northwind"],
    },
    {
      commodity: {
        id: "fjix",
        kind: "security",
        code: "FJIX",
        name: "Fjord Index Fund (made up)",
        scale: 3,
      },
      exchange: "FUND",
      identifier: "",
      quoteSymbol: "",
      quoteCurrency: "",
      fetch: false,
      accounts: [],
    },
  ];
  let prices: FakePrice[] = [
    {
      id: "p1",
      commodity: "nwt",
      currency: "usd",
      date: "2026-11-02",
      price: "187.45",
      source: "typed",
    },
    {
      id: "p2",
      commodity: "nwt",
      currency: "usd",
      date: "2026-11-20",
      price: "190.1",
      source: "file",
    },
    {
      id: "p3",
      commodity: "eur",
      currency: "usd",
      date: "2026-11-20",
      price: "1.0823",
      source: "typed",
    },
  ];
  let made = 0;
  let fetchSettings: FetchSettings = { on: false, rates: true, onOpen: false, last: null };
  let key: string | null = null;
  let lastReport: FetchReport | null = null;

  const commodities = (): CommodityView[] => [
    usd,
    eur,
    ...securities.map((security) => security.commodity),
  ];
  const commodity = (id: string): CommodityView => {
    const found = commodities().find(
      (candidate) =>
        candidate.id === id || candidate.code.toLowerCase() === id.trim().toLowerCase(),
    );
    if (!found) {
      throw failure("commodity.not_found", { code: id });
    }
    return found;
  };
  const view = (price: FakePrice): PriceView => ({
    id: price.id,
    commodity: commodity(price.commodity),
    currency: commodity(price.currency),
    date: price.date,
    price: price.price,
    exact: true,
    source: price.source,
  });
  const newestFirst = (a: FakePrice, b: FakePrice) => b.date.localeCompare(a.date);
  const latestOf = (id: string): FakePrice | undefined =>
    prices.filter((price) => price.commodity === id).sort(newestFirst)[0];
  const securityView = (security: FakeSecurity): SecurityView => {
    const latest = latestOf(security.commodity.id);
    const count = prices.filter((price) => price.commodity === security.commodity.id).length;
    return {
      commodity: security.commodity,
      exchange: security.exchange,
      identifier: security.identifier,
      quoteSymbol: security.quoteSymbol,
      quoteCurrency: security.quoteCurrency,
      fetch: security.fetch,
      // A security's own account, as the chart would hold it.
      accounts: security.accounts.map((path) => ({
        id: path,
        path,
        kind: "asset" as const,
        commodity: security.commodity,
      })),
      latest: latest ? view(latest) : null,
      prices: count,
      deletable: security.accounts.length === 0 && count === 0,
    };
  };

  /** What the stand-in reads from any file of prices: a header and two lines, one bad. */
  const preview = (commodityId: string | undefined): PricePreview => {
    const named = commodityId ? commodity(commodityId) : null;
    return {
      layout: {
        encoding: "",
        delimiter: ",",
        skip: 0,
        header: true,
        date: 0,
        dateOrder: "ymd",
        price: 4,
        decimal: "point",
        symbol: null,
        currency: null,
      },
      complete: true,
      dateOrderCertain: true,
      header: ["Date", "Open", "High", "Low", "Close"],
      rows: [
        ["2026-11-23", "190.00", "192.00", "189.00", "191.25"],
        ["2026-11-24", "", "", "", "x"],
      ],
      columns: 5,
      prices: named
        ? [{ line: 2, date: "2026-11-23", commodity: named, currency: usd, price: "191.25" }]
        : [],
      count: named ? 1 : 0,
      problems: [
        ...(named ? [] : [{ line: 2, code: "prices.no_commodity", text: "" }]),
        { line: 3, code: "prices.line_price", text: "x" },
      ],
    };
  };

  /** What a fetch would ask for: each security set to be fetched, and the dollar's rate. */
  const plan = (): PriceFetchPlan => {
    const fromAfter = (id: string, fallback: string) => {
      const latest = latestOf(id);
      return latest ? dayAfter(latest.date) : fallback;
    };
    return {
      today: FETCH_DAY,
      securities: securities
        .filter((security) => security.fetch)
        .map((security) => ({
          security: security.commodity,
          symbol: security.quoteSymbol || `${security.commodity.code}.US`,
          quotedIn: security.quoteCurrency || "USD",
          currency: "USD",
          from: fromAfter(security.commodity.id, "2026-11-02"),
        }))
        .filter((wanted) => wanted.from <= FETCH_DAY),
      rates: [{ currency: usd, from: fromAfter(eur.id, "2026-11-02") }].filter(
        (wanted) => wanted.from <= FETCH_DAY,
      ),
    };
  };

  const settingsView = (): FetchSettingsView => ({
    settings: fetchSettings,
    keyStore: "Windows Credential Manager",
    keySaved: key !== null,
    keyProblem: null,
    lastReport,
  });

  const fetching: FakeFetching = {
    fetchSettings: async () => settingsView(),
    saveFetchSettings: async (settings) => {
      fetchSettings = { ...settings, last: fetchSettings.last };
      return settingsView();
    },
    savePriceKey: async (given) => {
      if (given.trim() === "" || /\s/.test(given.trim())) {
        throw failure("fetch.bad_key");
      }
      key = given.trim();
      return settingsView();
    },
    forgetPriceKey: async () => {
      key = null;
      return settingsView();
    },
    fetchPrices: async () => {
      if (!fetchSettings.on) {
        throw failure("fetch.off");
      }
      const wanted = plan();
      const problems: FetchProblem[] = [];
      let stored = 0;
      let rates = 0;
      if (wanted.securities.length > 0) {
        if (key === null) {
          problems.push({ about: "EODHD", code: "fetch.no_key", details: {} });
        } else if (key === REFUSED_KEY) {
          problems.push({ about: "EODHD", code: "fetch.key_refused", details: {} });
        } else {
          for (const security of wanted.securities) {
            made += 1;
            prices.push({
              id: `price-${made}`,
              commodity: security.security.id,
              currency: "usd",
              date: FETCH_DAY,
              price: "192.5",
              source: "eodhd",
            });
            stored += 1;
          }
        }
      }
      if (fetchSettings.rates) {
        for (const _ of wanted.rates) {
          made += 1;
          prices.push({
            id: `price-${made}`,
            commodity: "eur",
            currency: "usd",
            date: "2026-11-26",
            price: "1.0841",
            source: "ecb",
          });
          rates += 1;
        }
      }
      fetchSettings = { ...fetchSettings, last: FETCH_DAY };
      lastReport = {
        day: FETCH_DAY,
        securities: wanted.securities.length,
        currencies: fetchSettings.rates ? wanted.rates.length : 0,
        prices: stored,
        rates,
        problems,
      };
      return lastReport;
    },
    searchSymbols: async (words) => {
      if (key === null) {
        throw failure("fetch.no_key");
      }
      if (!/northwind|XX0000000001/i.test(words)) {
        return [];
      }
      return [
        {
          symbol: "NWT.US",
          name: "Northwind Tools (made up)",
          exchange: "US",
          kind: "Common Stock",
          currency: "USD",
          isin: "XX0000000001",
        },
        {
          symbol: "NWT.LSE",
          name: "Northwind Tools (made up)",
          exchange: "LSE",
          kind: "Common Stock",
          currency: "GBX",
          isin: "XX0000000001",
        },
      ];
    },
    key: () => key,
  };

  return {
    fetching,
    dispatch(command) {
      switch (command.type) {
        case "createSecurity": {
          if (
            securities.some(
              (security) =>
                security.commodity.code.toLowerCase() === command.code.toLowerCase() &&
                security.exchange.toLowerCase() === command.exchange.toLowerCase(),
            )
          ) {
            throw failure("security.code_taken", {
              code: command.code,
              exchange: command.exchange,
            });
          }
          made += 1;
          const id = `security-${made}`;
          securities.push({
            commodity: {
              id,
              kind: "security",
              code: command.code,
              name: command.name,
              scale: command.places,
            },
            exchange: command.exchange,
            identifier: command.identifier,
            quoteSymbol: command.quoteSymbol,
            quoteCurrency: command.quoteCurrency ?? "",
            fetch: command.fetch,
            accounts: [],
          });
          return { type: "securityCreated", id };
        }
        case "editSecurity": {
          const found = securities.find((security) => security.commodity.id === command.id);
          if (!found) {
            throw failure("security.not_found", { reference: command.id });
          }
          found.commodity = {
            ...found.commodity,
            code: command.security.code,
            name: command.security.name,
            scale: command.security.places,
          };
          found.exchange = command.security.exchange;
          found.identifier = command.security.identifier;
          found.quoteSymbol = command.security.quoteSymbol;
          found.quoteCurrency = command.security.quoteCurrency ?? found.quoteCurrency;
          found.fetch = command.security.fetch;
          return { type: "securityEdited", id: command.id };
        }
        case "deleteSecurity": {
          const at = securities.findIndex((security) => security.commodity.id === command.id);
          securities.splice(at, 1);
          return { type: "securityDeleted", id: command.id };
        }
        case "setPrice": {
          const priced = commodity(command.commodity).id;
          const currency = commodity(command.currency ?? "usd").id;
          if (priced === currency) {
            throw failure("price.same_commodity");
          }
          prices = prices.filter(
            (price) =>
              price.id !== command.replaces &&
              !(
                price.commodity === priced &&
                price.currency === currency &&
                price.date === command.date &&
                price.source === "typed"
              ),
          );
          made += 1;
          const id = `price-${made}`;
          prices.push({
            id,
            commodity: priced,
            currency,
            date: command.date,
            price: command.price.replace(/\.?0+$/, ""),
            source: "typed",
          });
          return { type: "priceSet", id };
        }
        case "deletePrices": {
          prices = prices.filter((price) => !command.ids.includes(price.id));
          return { type: "pricesDeleted", count: command.ids.length };
        }
        case "importPrices": {
          if (!command.commodity) {
            throw failure("prices.no_commodity");
          }
          made += 1;
          prices.push({
            id: `price-${made}`,
            commodity: commodity(command.commodity).id,
            currency: "usd",
            date: "2026-11-23",
            price: "191.25",
            source: "file",
          });
          return { type: "pricesImported", count: 1 };
        }
        default:
          return null;
      }
    },

    query(query) {
      switch (query.type) {
        case "securities":
          return {
            type: "securities",
            securities: [...securities]
              .sort((a, b) => a.commodity.code.localeCompare(b.commodity.code))
              .map(securityView),
          };
        case "priceList":
          return {
            type: "priceList",
            baseCurrency: usd,
            entries: [
              ...[...securities].sort((a, b) => a.commodity.code.localeCompare(b.commodity.code)),
              { commodity: eur, exchange: "" },
            ].map((entry) => {
              const latest = latestOf(entry.commodity.id);
              return {
                commodity: entry.commodity,
                exchange: entry.exchange,
                latest: latest ? view(latest) : null,
                count: prices.filter((price) => price.commodity === entry.commodity.id).length,
              };
            }),
          };
        case "priceHistory": {
          const priced = commodity(query.commodity);
          const security = securities.find((candidate) => candidate.commodity.id === priced.id);
          const own = prices.filter((price) => price.commodity === priced.id);
          return {
            type: "priceHistory",
            commodity: priced,
            exchange: security?.exchange ?? "",
            prices: own
              .filter((price) => !query.currency || price.currency === query.currency)
              .sort(newestFirst)
              .map(view),
            currencies: [...new Set(own.map((price) => price.currency))].map(commodity),
          };
        }
        case "previewPrices":
          return { type: "previewPrices", ...preview(query.commodity) };
        case "priceFetchPlan":
          return { type: "priceFetchPlan", ...plan() };
        default:
          return null;
      }
    },
  };
}
