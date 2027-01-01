// Whether anything was forgotten: every page that the app's own router knows, and every drawer,
// question and menu that its source draws, has to be among the stops.

import { drawers } from "./stops/drawers";
import { emptyPages, pages } from "./stops/pages";
import { states } from "./stops/states";
import { everyDrawer } from "./support/shown";
import { expect, test } from "./support/test";

const stops = [...pages, ...emptyPages, ...drawers, ...states];

test("every page is among those that are looked at", async ({ app, desk, page }) => {
  await app.open(await desk.shared("Studio"));
  const routes = await page.evaluate(() => {
    const { __TSR_ROUTER__: router } = window as unknown as {
      __TSR_ROUTER__: { routesByPath: Record<string, unknown> };
    };
    return Object.keys(router.routesByPath);
  });
  expect(routes.length).toBeGreaterThan(30);
  const seen = new Set(stops.map((stop) => stop.page));
  expect(routes.filter((route) => !seen.has(route))).toEqual([]);
});

test("every drawer, question and menu is among those that are looked at", () => {
  const drawn = everyDrawer();
  expect(drawn.length).toBeGreaterThan(70);
  const seen = new Set(stops.flatMap((stop) => stop.shows ?? []));
  expect(drawn.filter((name) => !seen.has(name))).toEqual([]);
  expect([...seen].filter((name) => !drawn.includes(name))).toEqual([]);
});

test("no two stops have one name", () => {
  const names = stops.map((stop) => stop.name);
  expect(names.filter((name, at) => names.indexOf(name) !== at)).toEqual([]);
});
