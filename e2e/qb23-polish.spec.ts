import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

// QB-23: the visible polish of EPIC-2 on the empty bar, in the demo backend.
// The viewports are the launcher window at 100% (720x480) and at 150% webview
// zoom (480x320 CSS px); each runs in light and dark.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function expectNoSeriousA11yIssues(page: Page) {
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id)).toEqual([]);
}

/** Opens the bar after running each query's first result, so the empty bar lists them as Recent under the three sample copies. */
async function openWithRecent(page: Page, queries: string[]) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  for (const [i, query] of queries.entries()) {
    await search.fill(query);
    await search.press("Enter");
    await expect.poll(() => calls(page, "hide")).toHaveLength(i + 1);
    await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
    await expect(search).toHaveValue("");
  }
  return search;
}

/** Where the first group header and the list sit, and how far the list is scrolled. */
const scrollState = (page: Page) =>
  page.evaluate(() => {
    const list = document.querySelector<HTMLElement>('[role="listbox"]')!;
    const top = list.getBoundingClientRect();
    const box = (selector: string, index: number) => {
      const rect = document.querySelectorAll(selector)[index].getBoundingClientRect();
      return { visible: rect.top >= top.top && rect.bottom <= top.bottom };
    };
    return {
      scrollTop: list.scrollTop,
      clipboardHeader: box(".group-header", 0),
      recentHeader: box(".group-header", 1),
    };
  });

const VIEWPORTS = [
  { name: "100%", width: 720, height: 480 },
  { name: "150%", width: 480, height: 320 },
];
const NINE = ["chrome", "code", "downloads", "raport", "open github", "quit"];
const ELEVEN = [...NINE, "settings", "reload"];

for (const colorScheme of ["light", "dark"] as const) {
  for (const viewport of VIEWPORTS) {
    test.describe(`${colorScheme}, ${viewport.name}`, () => {
      test.use({ viewport: { width: viewport.width, height: viewport.height }, colorScheme });

      test("QB-23: ArrowUp then ArrowDown on a nine-option empty bar shows the Clipboard header at the top", async ({ page }) => {
        const search = await openWithRecent(page, NINE);
        await expect(page.getByRole("option")).toHaveCount(9);
        await search.press("ArrowUp");
        await expect(page.getByRole("option").nth(8)).toHaveAttribute("aria-selected", "true");
        expect((await scrollState(page)).scrollTop).toBeGreaterThan(0);
        await search.press("ArrowDown");
        await expect(page.getByRole("option").nth(0)).toHaveAttribute("aria-selected", "true");
        await expect.poll(() => scrollState(page)).toMatchObject({ scrollTop: 0, clipboardHeader: { visible: true } });
        await expectNoSeriousA11yIssues(page);
      });

      test("QB-23: the first option of Recent shows its header", async ({ page }) => {
        const search = await openWithRecent(page, ELEVEN);
        await expect(page.getByRole("option")).toHaveCount(11);
        // Wrap to the last option, then climb to the first Recent option (index 3) with the list scrolled down.
        await search.press("ArrowUp");
        for (let i = 0; i < 7; i++) await search.press("ArrowUp");
        await expect(page.getByRole("option").nth(3)).toHaveAttribute("aria-selected", "true");
        await expect.poll(() => scrollState(page)).toMatchObject({ recentHeader: { visible: true } });
      });

      test("QB-23: the footer is fully inside the window on the empty bar with both headers", async ({ page }) => {
        await openWithRecent(page, ["chrome"]);
        await expect(page.locator(".group-header")).toHaveText(["Clipboard", "Recent"]);
        const inside = () =>
          page.evaluate(() => {
            const footer = document.querySelector("footer")!.getBoundingClientRect();
            return { bottom: footer.bottom, limit: window.innerHeight - 9 };
          });
        const { bottom, limit } = await inside();
        expect(bottom).toBeLessThanOrEqual(limit);
        await expectNoSeriousA11yIssues(page);
      });

      // At 100% the shell sizes the window to the 486 px a full list asks for; only the short window needs the cap.
      if (viewport.height < 480) {
        test("QB-23: the footer stays inside the window with a full eight-row list", async ({ page }) => {
          await openWithRecent(page, NINE);
          const { bottom, limit } = await page.evaluate(() => ({
            bottom: document.querySelector("footer")!.getBoundingClientRect().bottom,
            limit: window.innerHeight - 9,
          }));
          expect(bottom).toBeLessThanOrEqual(limit);
        });
      }

      test("QB-23: a demo with no copies shows the empty-query hint, one row high", async ({ page }) => {
        await page.goto("/?clips=none");
        await expect(page.getByRole("combobox", { name: "Search" })).toBeFocused();
        await expect(page.getByRole("option")).toHaveCount(0);
        await expect(page.getByText("Type to search apps, files, and commands")).toBeVisible();
        // Panel chrome 18 + input 56 + the hint's row 48 + footer 28.
        await expect.poll(async () => (await calls(page, "resize")).at(-1)?.[0]).toBe(18 + 56 + 48 + 28);
        await expectNoSeriousA11yIssues(page);
      });
    });
  }
}

// The real window is sized to its content, so the viewport follows each height the UI requests
// (150 to 486 px) a moment after the render. The empty bar's first row must still show its header.
test.describe("a window that follows the requested height", () => {
  test.use({ viewport: { width: 720, height: 486 } });

  const follow = async (page: Page) => {
    await page.waitForTimeout(150);
    const height = (await calls(page, "resize")).at(-1)![0] as number;
    await page.setViewportSize({ width: 720, height });
    await page.waitForTimeout(150);
  };

  const topOfList = (page: Page) =>
    page.evaluate(() => {
      const list = document.querySelector<HTMLElement>('[role="listbox"]')!;
      const header = document.querySelector(".group-header")!.getBoundingClientRect();
      const box = list.getBoundingClientRect();
      return { scrollTop: list.scrollTop, headerShown: header.top >= box.top && header.bottom <= box.bottom };
    });

  for (const flow of ["Escape from a one-row query", "the next show after Enter on a one-row query"]) {
    test(`QB-23: the Clipboard header is shown after ${flow}`, async ({ page }) => {
      const search = await openWithRecent(page, NINE);
      await follow(page);
      await search.fill("zzqqxx");
      await follow(page);
      if (flow.startsWith("Escape")) {
        await search.press("Escape");
      } else {
        await search.press("Enter");
        await expect.poll(() => calls(page, "hide")).toHaveLength(NINE.length + 1);
        await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
      }
      await follow(page);
      await expect(page.getByRole("option")).toHaveCount(9);
      await expect(page.getByRole("option").first()).toHaveAttribute("aria-selected", "true");
      expect(await topOfList(page)).toEqual({ scrollTop: 0, headerShown: true });
    });
  }
});
