import test from "node:test";
import assert from "node:assert/strict";
import { desktop, chooseOption } from "./fixture.mjs";

test("UI size scales the app, keeps menus anchored and resets with Appearance", async (t) => {
  const { page, click, left } = await desktop(t);
  await page.setViewportSize({ width: 980, height: 630 });
  await page.keyboard.press("Control+,");
  const field = page.getByRole("combobox", { name: "UI size" });
  const initial = (await field.boundingBox()).height;
  for (const percent of [150, 80, 125]) {
    await chooseOption(page, "UI size", percent + "%");
    await page.waitForFunction(
      (n) =>
        Math.abs(
          document
            .querySelector('[aria-label="UI size"]')
            .getBoundingClientRect().height -
            (36 * n) / 100,
        ) < 1,
      percent,
    );
    await field.click();
    const box = await field.boundingBox();
    const menu = await page
      .getByRole("listbox", { name: "UI size" })
      .boundingBox();
    assert.ok(Math.abs(box.height - (initial * percent) / 100) < 1);
    assert.ok(
      menu.x >= 0 &&
        menu.y >= 0 &&
        menu.x + menu.width <= 981 &&
        menu.y + menu.height <= 631,
      JSON.stringify(menu),
    );
    assert.ok(
      menu.x <= box.x + 1 && menu.x + menu.width >= box.x + box.width - 1,
    );
    await page.keyboard.press("Escape");
  }
  await page.waitForFunction(() => localStorage.getItem("uiScale") === "125");
  assert.equal(left.execute({ action: "preferences" }).uiScale, undefined);
  await page.reload();
  await page.locator("main [draggable=true]").first().waitFor();
  assert.ok((await page.locator("main").boundingBox()).width > 500);
  const row = page.locator("main [draggable=true]").first();
  await row.hover();
  await page.mouse.down();
  await page.mouse.move(700, 300, { steps: 5 });
  // What someone drags stays at the pointer.
  const label = await page.locator("body > [aria-hidden=true]").boundingBox();
  assert.ok(Math.abs(label.x - 715) < 1 && Math.abs(label.y - 310) < 1);
  await page.mouse.up();
  await row.click();
  await click("Details panel");
  const bounds = await page.locator("aside").first().boundingBox();
  assert.ok(Math.abs(bounds.height - 630) < 1);
  await page.keyboard.press("Control+,");
  await field.getByText("125%").waitFor();
  await click("Restore defaults");
  await field.getByText("100% (default)").waitFor();
  const restored = (await field.boundingBox()).height;
  assert.ok(Math.abs(restored - initial) < 0.01);
});
