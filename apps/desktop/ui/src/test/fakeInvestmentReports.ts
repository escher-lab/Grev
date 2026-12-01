// The stand-in engine's investment reports: a made-up share held in a brokerage, two lots of it,
// a sale that loses on the second, and a share held from before the book began that is sold
// long term in an account outside tax. Enough to show every report and each of its choices.

import type {
  AccountRef,
  Answer,
  CommodityView,
  InvestmentReportBody,
  InvestmentReportQuery,
  InvestmentReportView,
  PortfolioFigures,
  Query,
} from "../engine";

export interface FakeInvestmentReports {
  query: (query: Query) => Answer | null;
}

export function fakeInvestmentReports(usd: CommodityView): FakeInvestmentReports {
  const nwt: CommodityView = {
    id: "nwt",
    kind: "security",
    code: "NWT",
    name: "Northwind Tools (made up)",
    scale: 3,
  };
  const oldc: CommodityView = {
    id: "oldc",
    kind: "security",
    code: "OLDC",
    name: "Oldcastle Mills (made up)",
    scale: 3,
  };
  const account = (path: string, commodity: CommodityView): AccountRef => ({
    id: path,
    path,
    kind: "asset",
    commodity,
  });
  const brokerage = account("Assets:Brokerage", usd);
  const shares = account("Assets:Brokerage:Northwind", nwt);
  const ira = account("Assets:IRA:Oldcastle", oldc);
  const figures: PortfolioFigures = {
    value: "840.00",
    cost: "865.00",
    unrealized: "-25.00",
    realized: "20.00",
    income: "20.00",
    fees: "5.00",
    moneyIn: "2415.00",
    moneyOut: "1590.00",
    totalReturn: "15.00",
    timeWeighted: "1.2",
    moneyWeighted: "1.1",
  };
  const wash = {
    replaced: "3.000",
    disallowed: "16.00",
    replacements: [{ account: shares, lot: "lot-3", acquired: "2026-09-20", shares: "3.000" }],
  };

  const body = (query: InvestmentReportQuery): InvestmentReportBody => {
    switch (query.report) {
      case "portfolio":
        return {
          type: "portfolio",
          groups: [
            {
              account: brokerage,
              cash: null,
              rows: [
                {
                  account: shares,
                  security: nwt,
                  exchange: "NYSE",
                  shares: "8.000",
                  price: {
                    id: "p1",
                    commodity: nwt,
                    currency: usd,
                    date: "2026-09-20",
                    price: "105",
                    exact: true,
                    source: "typed",
                  },
                  priceStatus: null,
                  currency: usd,
                  leftOut: false,
                  figures,
                },
              ],
              total: figures,
            },
          ],
          total: figures,
        };
      case "lots":
        return {
          type: "lots",
          holdings: [
            {
              account: shares,
              security: nwt,
              method: "fifo",
              price: null,
              lots: [
                {
                  lot: "lot-2",
                  acquired: "2026-03-31",
                  cameIn: null,
                  currency: usd,
                  shares: "10.000",
                  cost: "1100.00",
                  costPerShare: "110.00",
                  sales: [
                    {
                      transaction: "sale-1",
                      date: "2026-09-01",
                      shares: "5.000",
                      proceeds: "523.33",
                      currency: usd,
                      cost: "550.00",
                      costCurrency: usd,
                      gain: "-26.67",
                      term: "short",
                      wash,
                      warnings: [],
                    },
                  ],
                  sold: "5.000",
                  proceeds: "523.33",
                  soldCost: "550.00",
                  gain: "-26.67",
                  left: "5.000",
                  leftCost: "550.00",
                  value: "525.00",
                  unrealized: "-25.00",
                  term: "short",
                  closed: null,
                },
              ],
              unlotted: [],
            },
          ],
        };
      case "realized-gains": {
        const shortRows = [
          {
            transaction: "sale-1",
            account: shares,
            security: nwt,
            shares: "10.000",
            acquired: "2026-01-05",
            sold: "2026-09-01",
            proceeds: "1046.67",
            cost: "1000.00",
            code: null,
            disallowed: null,
            gain: "46.67",
          },
          {
            transaction: "sale-1",
            account: shares,
            security: nwt,
            shares: "5.000",
            acquired: "2026-03-31",
            sold: "2026-09-01",
            proceeds: "523.33",
            cost: "550.00",
            code: "W",
            disallowed: "16.00",
            gain: "-26.67",
          },
        ];
        const counted = query.untaxed === true;
        return {
          type: "realizedGains",
          short: {
            rows: shortRows,
            proceeds: "1570.00",
            cost: "1550.00",
            gain: "20.00",
            disallowed: "16.00",
          },
          long: counted
            ? {
                rows: [
                  {
                    transaction: "sale-2",
                    account: ira,
                    security: oldc,
                    shares: "10.000",
                    acquired: "2024-02-01",
                    sold: "2026-05-01",
                    proceeds: "700.00",
                    cost: "500.00",
                    code: null,
                    disallowed: null,
                    gain: "200.00",
                  },
                ],
                proceeds: "700.00",
                cost: "500.00",
                gain: "200.00",
                disallowed: "0.00",
              }
            : { rows: [], proceeds: "0.00", cost: "0.00", gain: "0.00", disallowed: "0.00" },
          unlisted: 0,
          untaxedAccounts: counted ? [] : [ira],
        };
      }
      case "price-history":
        return {
          type: "priceHistory",
          commodity: nwt,
          exchange: "NYSE",
          currency: usd,
          currencies: [usd],
          prices: [
            { date: "2026-01-05", price: "100", exact: true, source: "typed" },
            { date: "2026-06-30", price: "121", exact: true, source: "eodhd" },
            { date: "2026-09-20", price: "105", exact: true, source: "typed" },
          ],
          first: { date: "2026-01-05", price: "100", exact: true, source: "typed" },
          last: { date: "2026-09-20", price: "105", exact: true, source: "typed" },
          low: { date: "2026-01-05", price: "100", exact: true, source: "typed" },
          high: { date: "2026-06-30", price: "121", exact: true, source: "eodhd" },
          change: "5.0",
          trades: [
            {
              transaction: "buy-1",
              date: "2026-01-05",
              account: shares,
              kind: "buy",
              description: "Buy 10 NWT",
              shares: "10.000",
              price: "100",
              currency: usd,
            },
          ],
        };
      case "cost-basis":
        return {
          type: "costBasis",
          currency: usd,
          opening: null,
          steps: [
            {
              transaction: "buy-1",
              date: "2026-01-05",
              account: shares,
              kind: "buy",
              description: "Buy 10 NWT",
              sharesIn: "10.000",
              sharesOut: null,
              held: "10.000",
              costAdded: "1000.00",
              costRemoved: null,
              cost: "1000.00",
              costPerShare: "100.00",
              proceeds: null,
              gain: null,
            },
            {
              transaction: "sale-1",
              date: "2026-09-01",
              account: shares,
              kind: "sell",
              description: "Sell 5 NWT",
              sharesIn: null,
              sharesOut: "5.000",
              held: "5.000",
              costAdded: null,
              costRemoved: "500.00",
              cost: "500.00",
              costPerShare: "100.00",
              proceeds: "523.33",
              gain: "23.33",
            },
          ],
          sharesIn: "10.000",
          sharesOut: "5.000",
          costAdded: "1000.00",
          costRemoved: "500.00",
          proceeds: "523.33",
          gain: "23.33",
          otherCurrencies: false,
        };
      case "performance": {
        const line = {
          from: "2026-01-05",
          to: "2026-09-30",
          startValue: "0.00",
          endValue: "840.00",
          moneyIn: "2415.00",
          moneyOut: "1590.00",
          income: "20.00",
          realized: "20.00",
          totalReturn: "15.00",
          timeWeighted: "1.2",
          timeWeightedPerYear: null,
          moneyWeighted: "1.1",
          moneyWeightedPerYear: null,
        };
        return {
          type: "performance",
          periods: [
            { ...line, period: "year" },
            { ...line, period: "all" },
          ],
          years: [
            { ...line, period: null },
            { ...line, from: "2025-01-01", to: "2025-12-31", period: null },
          ],
        };
      }
      default:
        return { type: "empty" };
    }
  };

  const view = (query: InvestmentReportQuery): InvestmentReportView => {
    const today = query.today ?? "2026-09-30";
    const asOf = query.report === "lots" || query.report === "performance";
    const gains = query.report === "realized-gains";
    return {
      report: query.report,
      from: gains ? "2026-01-01" : asOf ? null : (query.from ?? "2026-01-01"),
      to: gains ? "2026-12-31" : (query.to ?? today),
      today,
      yearStart: "01-01",
      currency: usd,
      accounts: [brokerage, shares, ira],
      securities: [nwt, oldc],
      account: query.account === shares.id ? shares : null,
      security: query.report === "price-history" || query.report === "cost-basis" ? nwt : null,
      year: gains ? (query.year ?? 2026) : null,
      sold: query.sold,
      untaxed: query.untaxed,
      us: true,
      body: body(query),
      leftOut: [],
      problems: [],
    };
  };

  return {
    query(query) {
      if (query.type !== "investmentReport") {
        return null;
      }
      return { type: "investmentReport", ...view(query) };
    },
  };
}
