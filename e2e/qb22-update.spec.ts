import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

// EPIC-2 journey J12 on demand, against the demo backend: type "update", the
// "Check for quickbar updates" command row is listed, Enter shows the answer in
// the footer and the bar stays open. The download and silent install need
// Windows and GitHub; docs/manual-test.md covers them.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("J12: update lists the update check as a command row with the running version", async ({ page }) => {
  const search = await open(page);
  await search.pressSequentially("update");
  const first = page.getByRole("option").first();
  await expect(first.locator(".title")).toHaveText("Check for quickbar updates");
  await expect(first.locator(".subtitle")).toHaveText("quickbar 0.3.0");
  await expect(first.locator(".glyph")).toHaveText(">");
  await expect(first).toHaveAttribute("aria-selected", "true");
  await search.fill("check for");
  await expect(page.getByRole("option").first()).toContainText("Check for quickbar updates");
});

test("J12: Enter shows the answer in the footer and the bar stays open", async ({ page }) => {
  const search = await open(page);
  await search.fill("update");
  await expect(page.getByRole("option").first()).toContainText("Check for quickbar updates");
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["cmd:update", false]]);
  await expect(page.locator("footer")).toHaveText("quickbar 0.3.0 is up to date.");
  await expect(search).toHaveValue("update");
  await expect(page.getByRole("option").first()).toContainText("Check for quickbar updates");
  expect(await calls(page, "hide")).toEqual([]);
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`J12: axe finds no serious or critical issue on the answer in ${colorScheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    const search = await open(page);
    await search.fill("update");
    await search.press("Enter");
    await expect(page.locator("footer")).toHaveText("quickbar 0.3.0 is up to date.");
    const results = await new AxeBuilder({ page }).analyze();
    expect(results.violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  });
}
