import { expect, test, type Page } from "@playwright/test";

// EPIC-1 journey J2: a file found by a part of its name, with or without diacritics,
// listed with its folder, opened with Enter or revealed with Shift+Enter.
// The demo backend records every call in window.__quickbarDemo.calls.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function findFile(page: Page, query: string) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  await search.pressSequentially(query);
  const row = page.getByRole("option", { name: /Raport Școală\.docx/ });
  await expect(row).toContainText("~/Documents");
  await expect(row).toHaveAttribute("aria-selected", "true");
  return search;
}

for (const query of ["școală", "scoala"]) {
  test(`J2: "${query}" lists the document with its folder and Enter opens it`, async ({ page }) => {
    const search = await findFile(page, query);
    await search.press("Enter");
    await expect.poll(() => calls(page, "execute")).toEqual([["file:raport", false]]);
    await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  });
}

test("J2: Shift+Enter sends the alternate action (reveal) for the same file", async ({ page }) => {
  const search = await findFile(page, "scoala");
  await search.press("Shift+Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["file:raport", true]]);
});
