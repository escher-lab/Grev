// An address written as an envelope shows it: the town's line as its country writes it, and
// nothing for what was left empty. Every address is made up.

import { describe, expect, it } from "vitest";
import { addressLines } from "./AddressFields";

describe("an address as an envelope shows it", () => {
  it("writes the town's line as its country does", () => {
    expect(
      addressLines({
        lines: "1 Example Street",
        postcode: "98101",
        city: "Seattle",
        region: "WA",
        country: "US",
      }),
    ).toEqual(["1 Example Street", "Seattle, WA 98101", "US"]);
    expect(
      addressLines({
        lines: "Beispielweg 1\nHinterhaus",
        postcode: "10115",
        city: "Berlin",
        region: "",
        country: "de",
      }),
    ).toEqual(["Beispielweg 1", "Hinterhaus", "10115 Berlin", "de"]);
  });

  it("leaves out what was left empty", () => {
    expect(
      addressLines({ lines: "\n", postcode: "", city: "Seattle", region: "", country: "" }),
    ).toEqual(["Seattle"]);
    expect(
      addressLines({ lines: "", postcode: "V5K 0A1", city: "", region: "BC", country: "CA" }),
    ).toEqual(["BC V5K 0A1", "CA"]);
    expect(addressLines({ lines: "", postcode: "", city: "", region: "", country: "" })).toEqual(
      [],
    );
  });
});
