import assert from "node:assert/strict";

/** Hold each Tauri update until the browser has drawn its progress. */
export async function checkUpdateProgress(browser, url) {
  const page = await browser.newPage({ viewport: { width: 990, height: 660 } });
  try {
    await page.addInitScript(() => {
      window.isTauri = true;
      window.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
        transformCallback: () => 1,
        invoke: async command => {
          if (command === "games") return ["First", "Second", "Third"].map((title, index) => ({
            identity: String(index), title, appPresent: true, running: false,
            app: "/Games/" + title + ".app", console: "Mega Drive",
          }));
          if (command === "game_update_core" || command === "game_update_engine")
            return new Promise(resolve => { window.finishUpdate = resolve; });
          if (command === "export_target") return "macos";
          if (command === "default_destination") return "/Games";
          if (command === "plugin:app|version") return "0.6.0";
          return null;
        },
      };
    });
    await page.goto(url);
    const button = name => page.getByRole("button", { name, exact: true });
    await button("Installed games").click();
    for (const kind of ["engines", "cores"]) {
      await button("Update every game").click();
      await page.getByRole("menuitem").filter({ hasText: "Update all " + kind }).click();
      if (kind === "cores") await button("Update all cores").click();
      const modal = page.locator("dialog:modal");
      await modal.waitFor();
      await page.keyboard.press("Escape");
      await page.mouse.click(15, 15);
      await page.locator("header button").last().evaluate(el => el.focus());
      assert(await modal.evaluate(el => el.contains(document.activeElement)), "update dialog lost focus");
      await page.evaluate(() => window.finishUpdate("updated"));
      await modal.getByText("Second").waitFor();
      const visible = await modal.locator("progress").evaluate(bar => {
        const style = getComputedStyle(bar);
        return style.getPropertyValue("--wash") !== style.getPropertyValue("--paper");
      });
      assert(visible, "the unfinished part of the progress bar blends into the dialog");
      await button("Stop after this game").click();
      await page.evaluate(() => window.finishUpdate("updated"));
      await modal.waitFor({ state: "detached" });
      await page.getByText("Stopped after 2 games.", { exact: false }).waitFor();
    }
  } finally {
    await page.close();
  }
}
