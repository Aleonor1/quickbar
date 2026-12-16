import { expect, test, type Page } from "@playwright/test";

// QB-1 UI charters: keyboard paths the launcher spec does not cover yet.
// The plain browser runs the demo backend, which records every call in
// window.__quickbarDemo.calls.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("Ctrl+Enter runs the selected result as its alternate action", async ({ page }) => {
  const search = await open(page);
  await search.fill("raport");
  await expect(page.getByRole("option", { name: /Raport/ })).toHaveAttribute("aria-selected", "true");
  await search.press("Control+Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["file:raport", true]]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
});

test("fast typing ends with the list for the last query", async ({ page }) => {
  const search = await open(page);
  await search.pressSequentially("visual stud", { delay: 0 });
  await expect(search).toHaveValue("visual stud");
  await expect(page.getByRole("option")).toHaveCount(2);
  await expect(page.getByRole("option", { name: /Visual Studio Code/ })).toHaveAttribute("aria-selected", "true");
});

test("diacritics are ignored in the query, so scoala finds Raport Școală", async ({ page }) => {
  const search = await open(page);
  await search.fill("scoala");
  await expect(page.getByRole("option", { name: /Raport Școală\.docx/ })).toBeVisible();
  await search.fill("ȘCOALA");
  await expect(page.getByRole("option", { name: /Raport Școală\.docx/ })).toBeVisible();
});

test("after a run, clearing the query lists the item first as recent", async ({ page }) => {
  const search = await open(page);
  await search.fill("chrome");
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  await search.fill("o");
  await expect(page.getByRole("option").nth(1)).toBeVisible();
  await search.press("Escape");
  await expect(search).toHaveValue("");
  // Under the copies (QB-18), in the Recent group.
  const recent = page.getByRole("group", { name: "Recent" }).getByRole("option");
  await expect(recent).toHaveCount(1);
  await expect(recent.first()).toHaveText(/Google Chrome/);
});

test("a long title is cut with an ellipsis inside its 48 px row", async ({ page }) => {
  const search = await open(page);
  await search.fill("chrome");
  const row = page.getByRole("option").first();
  // The demo data has no long titles; the row text is replaced to check the CSS contract.
  await row.locator(".title").evaluate((el) => (el.textContent = "Very long title ".repeat(20)));
  const metrics = await row.evaluate((el) => {
    const title = el.querySelector(".title") as HTMLElement;
    return {
      rowHeight: el.getBoundingClientRect().height,
      overflow: getComputedStyle(title).textOverflow,
      clipped: title.scrollWidth > title.clientWidth,
    };
  });
  expect(metrics).toEqual({ rowHeight: 48, overflow: "ellipsis", clipped: true });
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});
