// Every page and drawer, in a wide window and a narrow one, with words at 100% and at 150%, in the
// light and in the dark, and its layout in windows of the widths between.

import { lookAtAll } from "./checks/all";
import { lookAtWidths } from "./checks/widths";
import { drawers } from "./stops/drawers";
import { emptyPages, pages } from "./stops/pages";
import { states } from "./stops/states";
import { At } from "./stops/stop";
import { drawersShown, isShown } from "./support/shown";
import { expect, test } from "./support/test";

for (const stop of [...pages, ...emptyPages, ...drawers, ...states]) {
  test(stop.name, async ({ app, desk, made, page }, info) => {
    test.skip((page.viewportSize()?.width ?? 0) >= (stop.below ?? Infinity), "not in this window");
    app.mayRefuse = stop.mayRefuse ?? [];
    const book = stop.book ?? "Studio";
    const served = await (stop.changes
      ? desk.own(book, stop.start)
      : desk.shared(book, stop.start));
    await stop.go(new At(app, served, made));

    if (stop.page !== undefined) {
      expect(await app.route()).toBe(stop.page);
    }
    const shown = await drawersShown(page);
    for (const name of stop.shows ?? []) {
      expect(isShown(name, shown), `${name} is shown, not ${JSON.stringify(shown)}`).toBe(true);
    }
    if (process.env.PICTURES) {
      for (const colorScheme of ["dark", "light"] as const) {
        await page.emulateMedia({ colorScheme });
        await app.settled();
        await page.screenshot({ path: info.outputPath(`${colorScheme}.png`) });
      }
    }
    const found = await lookAtAll(app);
    if (info.project.name === "1280") {
      found.push(...(await lookAtWidths(app)));
    }
    await info.attach("findings", { body: JSON.stringify(found), contentType: "application/json" });
    expect(found.map((one) => `${one.rule} at ${one.where}: ${one.words}`)).toEqual([]);
  });
}
