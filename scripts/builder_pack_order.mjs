import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const names = ["Base", "Interface", "Icons"];
const texture = "aabbccdd-00001111.png";
const png = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
  "base64",
);

/** The desktop shell owns native file drags. A grip must work with pointer input alone. */
export async function checkPackOrder(page, dropRom, dir) {
  const root = fs.mkdtempSync(path.join(dir, "pack-order-"));
  const game = path.join(root, "Example.iso");
  fs.writeFileSync(game, "BOOT2 = cdrom0:\\SLUS_250.12;1");
  const folders = names.map(name => {
    const folder = path.join(root, name);
    fs.mkdirSync(folder);
    fs.writeFileSync(path.join(folder, texture), png);
    return folder;
  });
  try {
    await dropRom(page, game);
    await page.getByRole("heading", { name: "Game details" }).waitFor();
    const consoleChoice = page.locator(".fields select");
    if (await consoleChoice.inputValue() !== "ps2") await consoleChoice.selectOption("ps2");
    const packs = page.locator(".texture-pack");
    await packs.locator("summary").first().click();
    await packs.evaluate((element, paths) => {
      const data = new DataTransfer();
      for (const path of paths) {
        const file = new File([], path.split(/[\\/]/).pop());
        Object.defineProperty(file, "path", { value: path });
        data.items.add(file);
      }
      element.dispatchEvent(new DragEvent("drop", { bubbles: true, dataTransfer: data }));
      document.addEventListener("dragstart", event => event.preventDefault(), true);
    }, folders);
    const rows = packs.locator(".pack-line");
    await rows.nth(2).waitFor();
    await rows.nth(1).evaluate(row => row.scrollIntoView({ block: "center" }));
    const order = () => rows.locator("strong").allTextContents();
    assert.deepEqual(await order(), names);

    async function drag(from, to, cancel) {
      const grip = await rows.nth(from).locator("svg").first().boundingBox();
      const target = await rows.nth(to).boundingBox();
      const x = grip.x + grip.width / 2;
      await page.mouse.move(x, grip.y + grip.height / 2);
      await page.mouse.down();
      await page.mouse.move(x, target.y + target.height / 2, { steps: 8 });
      if (cancel === "escape") await page.keyboard.press("Escape");
      if (cancel === "outside") await page.mouse.move(1, 1);
      await page.mouse.up();
    }
    const down = packs.getByRole("button", { name: "Move Base down" });
    await down.hover();
    assert.equal(await down.evaluate(button => getComputedStyle(button).transitionDuration),
      "0s", "reorder buttons should react immediately");
    await down.click();
    assert.deepEqual(await order(), ["Interface", "Base", "Icons"]);
    await packs.getByRole("button", { name: "Move Base up" }).click();
    assert.deepEqual(await order(), names);

    await drag(0, 2, "outside");
    assert.deepEqual(await order(), names, "dropping outside the list should cancel a drag");
    await drag(0, 2, "escape");
    assert.deepEqual(await order(), names, "Escape should cancel a drag");
    await drag(0, 2);
    assert.deepEqual(await order(), ["Interface", "Icons", "Base"], "drag the first pack to the end");
    await drag(2, 0);
    assert.deepEqual(await order(), names, "drag the last pack to the top");

    await page.reload({ waitUntil: "networkidle" });
  } finally {
    for (const folder of folders) {
      fs.unlinkSync(path.join(folder, texture));
      fs.rmdirSync(folder);
    }
    fs.unlinkSync(game);
    fs.rmdirSync(root);
  }
}
