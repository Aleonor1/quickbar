import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

// EPIC-2 journey J9 (QB-18), as far as a browser shows it: the empty bar lists
// the newest copies in a "Clipboard" group above the "Recent" group; a click
// on a copy puts it back on the clipboard and hides the bar. The demo backend
// records every call in window.__quickbarDemo.calls.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function expectNoSeriousA11yIssues(page: Page) {
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id)).toEqual([]);
}

/** Opens the bar with one recent item (Google Chrome) under the sample copies. */
async function openWithRecent(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  await search.fill("chrome");
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await expect(search).toHaveValue("");
  return search;
}

test("J9: the Clipboard group comes first, newest copy first, and a click copies it and hides the bar", async ({ page }) => {
  await openWithRecent(page);
  const groups = page.getByRole("group");
  await expect(groups).toHaveCount(2);
  expect(await groups.evaluateAll((all) => all.map((g) => g.getAttribute("aria-label")))).toEqual(["Clipboard", "Recent"]);
  await expect(page.locator(".group-header")).toHaveText(["Clipboard", "Recent"]);
  const copies = page.getByRole("group", { name: "Clipboard" }).getByRole("option");
  await expect(copies).toHaveCount(3);
  await expect(copies.first()).toHaveText(/Invoice 2024-118 total 1250 EUR/);
  await expect(copies.first()).toHaveAttribute("aria-selected", "true");
  // Panel chrome 18 + input 56 + four rows + two 24 px headers + footer 28.
  await expect.poll(async () => (await calls(page, "resize")).at(-1)?.[0]).toBe(18 + 56 + 4 * 48 + 2 * 24 + 28);

  await copies.first().click();
  await expect.poll(() => calls(page, "execute")).toEqual([
    ["app:chrome", false],
    ["clip:invoice", false],
  ]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(2);
});

test("J9: Arrow Down moves from the last copy into the Recent group, skipping its header", async ({ page }) => {
  const search = await openWithRecent(page);
  const recent = page.getByRole("group", { name: "Recent" }).getByRole("option");
  for (let i = 0; i < 3; i++) await search.press("ArrowDown");
  await expect(recent.first()).toHaveText(/Google Chrome/);
  await expect(recent.first()).toHaveAttribute("aria-selected", "true");
  await expect(search).toHaveAttribute("aria-activedescendant", (await recent.first().getAttribute("id"))!);
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([
    ["app:chrome", false],
    ["app:chrome", false],
  ]);
});

test("J9: a typed query shows no group headers", async ({ page }) => {
  const search = await openWithRecent(page);
  await search.fill("clip");
  await expect(page.getByRole("option")).toHaveCount(4);
  await expect(page.getByRole("group")).toHaveCount(0);
  await expect(page.locator(".group-header")).toHaveCount(0);
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`J9: the grouped list has no serious accessibility issue in ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    const search = await openWithRecent(page);
    await expect(page.getByRole("group")).toHaveCount(2);
    await expectNoSeriousA11yIssues(page);
    for (let i = 0; i < 3; i++) await search.press("ArrowDown");
    await expectNoSeriousA11yIssues(page);
  });
}
