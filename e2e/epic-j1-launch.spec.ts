import { expect, test, type Page } from "@playwright/test";

// EPIC-1 journey J1: type an app name, Enter starts it, the bar hides.
// The demo backend records every call in window.__quickbarDemo.calls; a hidden bar
// ignores further Enter presses until the next show.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

test("J1: part of an app name lists the app first, Enter runs it once and hides the bar", async ({ page }) => {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  await search.pressSequentially("code");
  const first = page.getByRole("option").first();
  await expect(first).toContainText("Visual Studio Code");
  await expect(first).toHaveAttribute("aria-selected", "true");

  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["app:code", false]]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);

  // A second Enter before the next show sends nothing more.
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  expect(await calls(page, "execute")).toEqual([["app:code", false]]);
});
