/**
 * Drive the built builder in headless Chrome and exit.
 *
 * We use the browser already installed and download none, and we close the
 * browser and the server before returning.
 */
import { createRequire } from "node:module";
import { createServer } from "node:http";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { python } from "./python.mjs";
import { chromeLaunch } from "./chrome.mjs";
import { checkUpdateProgress } from "./builder_update_progress.mjs";
import { checkPackOrder } from "./builder_pack_order.mjs";
const require = createRequire(new URL("../desktop/package.json", import.meta.url));
const { chromium } = require("playwright-core");

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
// The size of the page, from builder_shots.py --size. The builder window is 1140x820.
const SIZE = { width: Number(process.env.ROMINABOX_SHOT_WIDTH || 1440), height: Number(process.env.ROMINABOX_SHOT_HEIGHT || 900) };
/** The folder for the game files we drop during the walk. */
const SHOTS = path.join(ROOT, "work/test-output/builder-shots");
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".wav": "audio/wav",
  ".woff2": "font/woff2",
};

function argument(name) {
  const index = process.argv.indexOf(name);
  return index === -1 ? null : process.argv[index + 1];
}

let cli = null;

function exporter() {
  if (cli) return cli;
  const [program, ...args] = python("-c", "import sys; sys.path.insert(0, 'scripts'); from built import cli; print(cli())");
  const found = spawnSync(program, args, { cwd: ROOT, encoding: "utf8", timeout: 240000 });
  if (found.status !== 0) {
    const detail = `${found.stderr || ""}${found.stdout || ""}`.trim();
    throw new Error(detail.slice(-800) || "the exporter could not be built");
  }
  cli = found.stdout.trim().split("\n").pop();
  return cli;
}

/** The CLI output of `command` for `request`, as the shell would return it. */
function ask(command, request) {
  const run = spawnSync(exporter(), [command], {
    input: JSON.stringify(request),
    encoding: "utf8",
    timeout: 30000,
  });
  const body = `${run.stdout || ""}`.trim();
  const line = body.split("\n").filter(Boolean).pop();
  if (!line) throw new Error((run.stderr || `${command} returned nothing`).slice(-800));
  const parsed = JSON.parse(line);
  if (run.status !== 0 || parsed.type === "error") {
    throw new Error(parsed.message || (run.stderr || `${command} failed`).slice(-800));
  }
  return parsed.result;
}

const ANSWERS = {
  ...Object.fromEntries(["enhancements", "split-drop"].map(command =>
    ["/__rominabox/" + command, query => ask(command, JSON.parse(query.get("request")))])),
  "/__rominabox/import-settings": (_, body) => ask("import-settings", { ...JSON.parse(body), source: undefined }),
  "/__rominabox/expected-folder": (_, body) => ask("expected-folder", JSON.parse(body)),
  "/__rominabox/traveling": (query) => ask("content", { rom: query.get("path") || "", system: query.get("system") || null, files: JSON.parse(query.get("files") || "null") || undefined }),
  "/__rominabox/firmware": (query) => ask("firmware", { system: query.get("system") || "", files: query.getAll("file") }),
  "/__rominabox/recommended-filters": (query) => ask("recommended-filters", { system: query.get("system") || "", catalogName: query.get("catalogName") }),
  "/__rominabox/hotkey-defaults": (query) => ask("hotkey-defaults", { system: query.get("system") || "" }),
};

function serve(root) {
  const server = createServer(async (request, response) => {
    const url = new URL(request.url, "http://127.0.0.1");
    const answer = ANSWERS[url.pathname];
    if (answer) {
      try {
        let body = "";
        request.setEncoding("utf8");
        for await (const chunk of request) body += chunk;
        const result = answer(url.searchParams, body);
        response.writeHead(200, { "Content-Type": "application/json" });
        response.end(JSON.stringify(result));
      } catch (error) {
        const message = String(error.message || error);
        console.error(`${url.pathname} ${message}`);
        response.writeHead(422, { "Content-Type": "application/json" });
        response.end(JSON.stringify({ message }));
      }
      return;
    }
    let file = path.resolve(root, `.${decodeURIComponent(url.pathname)}`);
    if (file !== root && !file.startsWith(root + path.sep)) {
      response.writeHead(403);
      response.end();
      return;
    }
    if (!fs.existsSync(file) || fs.statSync(file).isDirectory()) {
      const fallback = path.join(root, "index.html");
      if (path.extname(file) === "" && fs.existsSync(fallback)) file = fallback;
      else {
        response.writeHead(404);
        response.end();
        return;
      }
    }
    response.writeHead(200, {
      "Content-Type": MIME[path.extname(file)] || "application/octet-stream",
    });
    fs.createReadStream(file).pipe(response);
  });
  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => resolve(server));
  });
}

function writeRom() {
  fs.mkdirSync(SHOTS, { recursive: true });
  // The file name is not the game's name. The title on the details step must
  // come from the header at 0x150, or we would show "game" for this drop.
  const file = path.join(SHOTS, "game.md");
  const data = Buffer.alloc(512);
  data.write("SEGA", 0x100, "ascii");
  data.write("SONIC THE HEDGEHOG", 336, "ascii");
  fs.writeFileSync(file, data);
  return file;
}

/**
 * Every pad, with a console that leads to it in the walk, and a stand-in game
 * file that we open in the builder as that console: an extension no other
 * console uses, and not a sheet we would read. We never pick a console for
 * which the details step requires a BIOS.
 */
function profiles() {
  const read = (name) =>
    JSON.parse(fs.readFileSync(path.join(ROOT, "desktop", name), "utf8"));
  const systems = read("systems.json").systems;
  const claims = (extension) =>
    systems.filter((system) => system.extensions.includes(extension)).length;
  const standIn = (system) => {
    const sheets = (system.sheets || []).map((sheet) => sheet.extension);
    const extension = system.extensions.find(
      (candidate) => claims(candidate) === 1 && !sheets.includes(candidate),
    );
    return extension && path.join(SHOTS, system.id, `game.${extension}`);
  };
  const reachable = systems.filter(
    (system) =>
      !(system.firmware || []).some((need) => need.minimum > 0) &&
      standIn(system),
  );
  return read("controls.json").profiles.map((profile) => {
    const system = reachable.find((candidate) =>
      profile.id === "retropad"
        ? candidate.controllerProfile === "retropad"
        : profile.systems.includes(candidate.id),
    );
    return {
      id: profile.id,
      name: profile.name,
      image: profile.image,
      system: system?.id ?? null,
      standIn: system ? standIn(system) : null,
    };
  });
}

async function shot(page, file) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  await page.screenshot({ path: file, animations: "disabled" });
  console.log(`shot ${path.relative(ROOT, file)}`);
}

async function downloadNotice(page, out) {
  // A Mega Drive ROM is not a Dreamcast game. When someone chooses Dreamcast
  // for it, we refuse and keep the console, so we read the step for a file
  // valid for Dreamcast, whose core is not on disk. Then we put the Mega Drive game back.
  fs.mkdirSync(SHOTS, { recursive: true });
  const cdi = path.join(SHOTS, "game.cdi");
  fs.writeFileSync(cdi, Buffer.from("not a real disc"));
  await page.goto(new URL("/", page.url()).href, { waitUntil: "networkidle" });
  await page.getByRole("heading", { name: "Choose a game" }).waitFor();
  await dropRom(page, cdi);
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  const chosen = await page.locator(".fields select").inputValue();
  if (chosen !== "dreamcast") {
    console.error(`a .cdi was not opened as Dreamcast (${chosen})`);
    return false;
  }
  await clickNext(page);
  await clickNext(page);
  await page.getByRole("heading", { name: "Export your game" }).waitFor();
  const text = (await page.locator("main").innerText()).replace(/\s+/g, " ");
  console.log(`DOWNLOAD ${JSON.stringify(text)}`);
  if (/zip/i.test(text)) {
    console.error("the export step still talks about a zip");
    return false;
  }
  if (out) await shot(page, path.join(out, "15-dreamcast-core.png"));
  // We mention a download in the pop-up while the export runs, and only then.
  if (
    text.includes("no core yet") ||
    text.includes("does not include") ||
    text.includes("will be downloaded")
  ) {
    console.error("the export step talks about the core before the export");
    return false;
  }
  await page.goto(new URL("/", page.url()).href, { waitUntil: "networkidle" });
  await page.getByRole("heading", { name: "Choose a game" }).waitFor();
  await dropRom(page, writeRom());
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  await clickNext(page);
  await clickNext(page);
  await page.getByRole("heading", { name: "Export your game" }).waitFor();
  return true;
}

async function clickNext(page) {
  const next = page.getByRole("button", { name: "Next", exact: true });
  await next.waitFor();
  await page.waitForFunction(() => {
    const button = [...document.querySelectorAll("button")].find((item) =>
      item.textContent.includes("Next"),
    );
    return button && !button.disabled;
  });
  await next.click();
}

async function dropRom(page, rom) {
  const bytes = [...fs.readFileSync(rom)];
  const name = path.basename(rom);
  await page.locator("[data-drop='game']").evaluate(
    (zone, payload) => {
      const file = new File([new Uint8Array(payload.bytes)], payload.name);
      // A file dropped in the browser has no path. For the Also importing line
      // we ask the exporter which files go with this one, and for that we
      // require the path we wrote the file to.
      if (payload.path) {
        Object.defineProperty(file, "path", { value: payload.path });
      }
      const data = new DataTransfer();
      data.items.add(file);
      zone.dispatchEvent(
        new DragEvent("dragover", { bubbles: true, dataTransfer: data }),
      );
      zone.dispatchEvent(
        new DragEvent("drop", { bubbles: true, dataTransfer: data }),
      );
    },
    { bytes, name, path: rom },
  );
}

// A disc and the sibling file that must go with it. We show the sibling's
// name on the details step, not while someone drags. A cartridge, just below,
// is one file, and the page must show that.
async function checkWhatTravels(page, out) {
  const directory = path.join(SHOTS, "ape-escape");
  fs.mkdirSync(directory, { recursive: true });
  const chd = path.join(directory, "Ape Escape.chd");
  const sbi = path.join(directory, "Ape Escape.sbi");
  fs.writeFileSync(chd, Buffer.from("not a real disc"));
  fs.writeFileSync(sbi, Buffer.from("subchannel"));

  await page.locator("[data-drop='game']").evaluate((zone) => {
    zone.dispatchEvent(new DragEvent("dragover", { bubbles: true }));
  });
  const whileDragging = await page.locator("main").innerText();
  if (
    whileDragging.includes("Ape Escape.sbi") ||
    whileDragging.includes("Also importing")
  ) {
    console.error(
      "a file that travels with the game is named while it is only being dragged",
    );
    return false;
  }

  await dropRom(page, chd);
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  const alsoImporting = page.locator("[data-traveling]");
  const appeared = await alsoImporting
    .waitFor({ timeout: 20000 })
    .then(() => true)
    .catch(() => false);
  const text = appeared
    ? (await alsoImporting.innerText()).replace(/\s+/g, " ")
    : "";
  console.log(`TRAVELING ${JSON.stringify(text || "(no Also importing line)")}`);
  const namesDisc = text.includes("Ape Escape.chd");
  const alsoLine = appeared
    ? (
        (await alsoImporting.locator(".traveling-also").innerText().catch(() => "")) ||
        ""
      ).replace(/\s+/g, " ")
    : "";
  // The line above has the game's name, so we show the rest of the sibling's name.
  const namesSibling =
    alsoLine.includes(".sbi") && !alsoLine.includes("Ape Escape");
  const saysAlso = text.includes("Also importing");
  if (!namesDisc || !namesSibling || !saysAlso) {
    console.error(
      "the details step does not name the sibling that travels with the game",
    );
    console.error(
      `disc=${namesDisc} sibling=${namesSibling} also=${saysAlso}`,
    );
    return false;
  }
  if ((await page.locator("[data-drop='game']").count()) !== 0) {
    console.error("the Also importing line is being shown on the drop target");
    return false;
  }
  if (out) await shot(page, path.join(out, "h3-sibling.png"));

  // A sheet lists its tracks inside the file. The Also importing line must
  // show every name that collect returns, however many there are, not only a
  // sibling.
  const sheetDir = path.join(SHOTS, "sheet-tracks");
  fs.mkdirSync(sheetDir, { recursive: true });
  const tracks = ["track01.bin", "track02.bin", "track03.raw"];
  for (const name of tracks) {
    fs.writeFileSync(path.join(sheetDir, name), Buffer.from("track"));
  }
  const cue = path.join(sheetDir, "Sonic Adventure 2.cue");
  fs.writeFileSync(
    cue,
    tracks
      .map((name, index) => `FILE "${name}" BINARY\n  TRACK ${String(index + 1).padStart(2, "0")} MODE1/2352\n`)
      .join(""),
  );
  await page.goto(new URL("/", page.url()).href, { waitUntil: "networkidle" });
  await page.getByRole("heading", { name: "Choose a game" }).waitFor();
  await dropRom(page, cue);
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  const sheet = page.locator("[data-traveling]");
  const sheetShown = await sheet
    .waitFor({ timeout: 20000 })
    .then(() => true)
    .catch(() => false);
  const sheetText = sheetShown
    ? (await sheet.innerText()).replace(/\s+/g, " ")
    : "";
  console.log(`SHEET ${JSON.stringify(sheetText || "(no Also importing line)")}`);
  const missing = ["Sonic Adventure 2.cue", ...tracks].filter(
    (name) => !sheetText.includes(name),
  );
  if (!sheetShown || missing.length || !sheetText.includes("Also importing")) {
    console.error(
      "the details step does not name every track that travels with the sheet",
    );
    console.error(missing.join(", ") || "(Also importing line missing)");
    return false;
  }
  if (out) await shot(page, path.join(out, "h3-tracks.png"));

  // Here someone drops track 3 of a disc, the .bin. The layout in the same
  // folder lists that .bin, so the Also importing line must be the layout's.
  const trackDir = path.join(SHOTS, "dropped-track");
  fs.mkdirSync(trackDir, { recursive: true });
  // In the browser preview we reject a bare .bin before asking what goes
  // with it ("Choose a supported game file."). In the built app we resolve
  // the drop in inspect first. We accept an .iso track in the preview, and
  // the layout lists it the same way as track 3.
  const trackName = "Sonic (Track 3).iso";
  const layoutName = "Sonic.gdi";
  fs.writeFileSync(path.join(trackDir, trackName), Buffer.from("track"));
  fs.writeFileSync(
    path.join(trackDir, layoutName),
    `1\n1 0 4 2352 "${trackName}" 0\n`,
  );
  await page.goto(new URL("/", page.url()).href, { waitUntil: "networkidle" });
  await page.getByRole("heading", { name: "Choose a game" }).waitFor();
  await dropRom(page, path.join(trackDir, trackName));
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  const trackLine = page.locator("[data-traveling]");
  const trackShown = await trackLine
    .waitFor({ timeout: 20000 })
    .then(() => true)
    .catch(() => false);
  const trackText = trackShown
    ? (await trackLine.innerText()).replace(/\s+/g, " ")
    : "";
  console.log(`TRACK ${JSON.stringify(trackText || "(no Also importing line)")}`);
  // On the line under the layout we leave out the game's name, which is
  // already on the layout line, so the track shows as the rest of its name.
  const trackShort = trackName.replace(layoutName.replace(/\.gdi$/, ""), "").trim();
  const trackMissing = [layoutName, trackShort].filter(
    (name) => !trackText.includes(name),
  );
  const firstLine = trackShown
    ? (await trackLine.locator("p").first().innerText()).trim()
    : "";
  if (!trackShown || trackMissing.length || firstLine !== layoutName) {
    console.error(
      "dropping a track did not present the sheet that names it",
    );
    console.error(
      trackMissing.join(", ") || `first=${firstLine || "(Also importing line missing)"}`,
    );
    return false;
  }
  if (out) await shot(page, path.join(out, "i3-track.png"));

  // Track file names as they appear in dumps. Each contains the game's name,
  // which is already on the line above, so the Also importing line must not repeat it.
  const longDir = path.join(SHOTS, "long-tracks");
  fs.mkdirSync(longDir, { recursive: true });
  const stem = "Sonic Adventure 2 (Europe) (En,Ja,Fr,De,Es)";
  const longTracks = [1, 2, 3].map(
    (index) => `${stem} (Track ${index}).bin`,
  );
  for (const name of longTracks) {
    fs.writeFileSync(path.join(longDir, name), Buffer.from("track"));
  }
  const gdi = path.join(longDir, `${stem}.gdi`);
  fs.writeFileSync(
    gdi,
    `${longTracks.length}\n` +
      longTracks
        .map(
          (name, index) => `${index + 1} 0 4 2352 "${name}" 0\n`,
        )
        .join(""),
  );
  await page.goto(new URL("/", page.url()).href, { waitUntil: "networkidle" });
  await page.getByRole("heading", { name: "Choose a game" }).waitFor();
  await dropRom(page, gdi);
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  const long = page.locator("[data-traveling]");
  const longShown = await long
    .waitFor({ timeout: 20000 })
    .then(() => true)
    .catch(() => false);
  const longText = longShown
    ? (await long.innerText()).replace(/\s+/g, " ")
    : "";
  console.log(`LONG ${JSON.stringify(longText || "(no Also importing line)")}`);
  if (out) await shot(page, path.join(out, "i4-also-importing.png"));
  const also = longShown
    ? ((await long.locator(".traveling-also").innerText()) || "").replace(
        /\s+/g,
        " ",
      )
    : "";
  const short =
    also ===
    "Also importing: (Track 1).bin, (Track 2).bin, (Track 3).bin";
  if (!longShown || !short || also.includes(stem)) {
    console.error(
      "the Also importing line repeats the game's name instead of one short line",
    );
    console.error(also || "(no also line)");
    return false;
  }
  const alsoBox = await long.locator(".traveling-also").evaluate((element) => {
    const style = getComputedStyle(element);
    return {
      fontSize: style.fontSize,
      whiteSpace: style.whiteSpace,
      lineHeight: element.getBoundingClientRect().height,
    };
  });
  console.log(`ALSO ${JSON.stringify(alsoBox)}`);
  if (alsoBox.fontSize !== "12px" || alsoBox.whiteSpace !== "nowrap") {
    console.error("the Also importing line is not the small one-line text");
    console.error(JSON.stringify(alsoBox));
    return false;
  }
  if (alsoBox.lineHeight > 20) {
    console.error("the Also importing line is taller than one line of text");
    return false;
  }

  const manyDir = path.join(SHOTS, "many-tracks");
  fs.mkdirSync(manyDir, { recursive: true });
  const many = Array.from({ length: 6 }, (_, index) => `track${index + 1}.bin`);
  for (const name of many) {
    fs.writeFileSync(path.join(manyDir, name), Buffer.from("track"));
  }
  const manyCue = path.join(manyDir, "Long Disc.cue");
  fs.writeFileSync(
    manyCue,
    many
      .map(
        (name, index) =>
          `FILE "${name}" BINARY\n  TRACK ${String(index + 1).padStart(2, "0")} MODE1/2352\n`,
      )
      .join(""),
  );
  await page.goto(new URL("/", page.url()).href, { waitUntil: "networkidle" });
  await page.getByRole("heading", { name: "Choose a game" }).waitFor();
  await dropRom(page, manyCue);
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  const counted = page.locator(".traveling-also");
  const countedText = (
    (await counted.innerText().catch(() => "")) || ""
  ).replace(/\s+/g, " ");
  console.log(`COUNT ${JSON.stringify(countedText)}`);
  if (countedText !== "Also importing 6 files") {
    console.error(
      "past a handful of files the Also importing line still lists every name",
    );
    return false;
  }

  // We reject PlayStation for a GD-ROM in inspection. The console must go
  // back to Dreamcast, or the line and the export list different files.
  await page.goto(new URL("/", page.url()).href, { waitUntil: "networkidle" });
  await page.getByRole("heading", { name: "Choose a game" }).waitFor();
  await dropRom(page, gdi);
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  const kept = page.locator(".traveling-also");
  await kept.waitFor({ timeout: 20000 });
  const keptLine = (await kept.innerText()).replace(/\s+/g, " ");
  await page.locator(".fields select").selectOption("ps1");
  const rejected = page.locator(".error");
  const rejectedShown = await rejected
    .waitFor({ timeout: 20000 })
    .then(() => true)
    .catch(() => false);
  const rejectedText = rejectedShown
    ? (await rejected.innerText()).replace(/\s+/g, " ")
    : "";
  const chosen = await page.locator(".fields select").inputValue();
  const lineAfter = rejectedShown
    ? ((await kept.innerText().catch(() => "")) || "").replace(/\s+/g, " ")
    : "";
  console.log(
    `REJECTED ${JSON.stringify({ rejectedText, chosen, lineAfter })}`,
  );
  if (
    !rejectedShown ||
    !rejectedText.includes("does not support .gdi") ||
    chosen !== "dreamcast" ||
    lineAfter !== keptLine
  ) {
    console.error(
      "a console inspection rejected stayed selected, or the Also importing line changed",
    );
    return false;
  }
  if (out) await shot(page, path.join(out, "i4-console-stays.png"));

  // We refuse a CloneCD sheet without a .sub for PC Engine CD. We must show
  // that on the page, and must not present the sheet as a one-file game.
  const ccdDir = path.join(SHOTS, "pce-ccd");
  fs.mkdirSync(ccdDir, { recursive: true });
  fs.writeFileSync(path.join(ccdDir, "game.ccd"), "[CloneCD]\n");
  fs.writeFileSync(path.join(ccdDir, "game.img"), "data");
  await page.goto(new URL("/", page.url()).href, { waitUntil: "networkidle" });
  await page.getByRole("heading", { name: "Choose a game" }).waitFor();
  await dropRom(page, path.join(ccdDir, "game.ccd"));
  await page.getByRole("heading", { name: "Game details" }).waitFor();
  await page.locator(".fields select").selectOption("pcecd");
  const refusal = page.locator(".error");
  const refusalShown = await refusal
    .waitFor({ timeout: 20000 })
    .then(() => true)
    .catch(() => false);
  const refusalText = refusalShown
    ? (await refusal.innerText()).replace(/\s+/g, " ")
    : "";
  const consoleNow = await page.locator(".fields select").inputValue();
  const refusedLine = (
    (await page.locator("[data-traveling]").innerText().catch(() => "")) || ""
  ).replace(/\s+/g, " ");
  console.log(
    `REFUSED ${JSON.stringify({ refusalText, consoleNow, refusedLine })}`,
  );
  if (
    !refusalShown ||
    !refusalText.includes("game.sub") ||
    consoleNow !== "pcecd" ||
    refusedLine.trim() === "game.ccd"
  ) {
    console.error(
      "the exporter's refusal was not shown, or the sheet was presented as one file",
    );
    return false;
  }
  if (out) await shot(page, path.join(out, "i4-refused-disc.png"));
  return true;
}

async function waitForMenuImage(page, palette) {
  await page.waitForFunction((id) => {
    const image = document.querySelector(".menu-frame img");
    return (
      image &&
      (image.getAttribute("src") || "").includes(id) &&
      image.complete &&
      image.naturalWidth > 0
    );
  }, palette);
}

// The add control must not cover the cards, and no Bundle tick may repeat
// what is already on the card. We measure the grid as drawn, including 21
// and 22 cards, and reject a second way of showing "selected".
async function checkShaderPicker(page, out) {
  const problems = [];
  const notes = [];
  const initial = await page.evaluate(() => {
    const grid = document.querySelector(".shader-grid");
    const details = grid?.closest("details");
    const visual = document.querySelector(".visual-options");
    const summaryOf = (element) =>
      (element?.querySelector("summary")?.innerText || "")
        .replace(/\s+/g, " ")
        .trim();
    const advanced = document.querySelector(".game-options");
    const choices = document.querySelector(".shader-choices");
    const add = grid?.querySelector(":scope > .shader-add");
    const stray = [...document.querySelectorAll("button")].find((button) =>
      /add shader|add your own/i.test(button.textContent || ""),
    );
    let collision = false;
    if (!add && stray && grid) {
      const box = stray.getBoundingClientRect();
      collision = [...grid.querySelectorAll(".shader-card")].some((card) => {
        const other = card.getBoundingClientRect();
        return (
          box.left < other.right - 0.5 &&
          other.left < box.right - 0.5 &&
          box.top < other.bottom - 0.5 &&
          other.top < box.bottom - 0.5
        );
      });
    }
    const rules = [];
    for (const sheet of document.styleSheets) {
      let list;
      try {
        list = [...sheet.cssRules];
      } catch {
        continue;
      }
      const walk = (entries) => {
        for (const rule of entries) {
          if (rule.cssRules) walk([...rule.cssRules]);
          if (rule.type !== CSSRule.STYLE_RULE || !rule.selectorText) continue;
          const selectors = rule.selectorText.split(",").map((part) => part.trim());
          if (selectors.includes(".shader-card.chosen")) rules.push(rule.cssText);
        }
      };
      walk(list);
    }
    return {
      summary: summaryOf(details),
      inVisual: details?.parentElement === visual,
      gridInAdvanced: !!advanced?.querySelector(".shader-grid"),
      bundle: /\bBundle\b/.test(choices?.innerText || ""),
      checkboxes: choices?.querySelectorAll("input[type='checkbox']").length || 0,
      addText: (add?.innerText || "").replace(/\s+/g, " ").trim(),
      stray: stray ? (stray.textContent || "").replace(/\s+/g, " ").trim() : "",
      collision,
      rules,
      highlight: getComputedStyle(document.documentElement)
        .getPropertyValue("--wash-accent")
        .trim(),
    };
  });

  if (initial.summary !== "Picture filters None selected") {
    problems.push(
      `picture filters are not their own section titled with the count (summary is ${JSON.stringify(initial.summary)})`,
    );
  }
  if (!initial.inVisual) {
    problems.push("picture filters are not in Visual enhancements");
  }
  if (initial.gridInAdvanced) {
    problems.push("the shader catalogue is still inside Advanced");
  }
  if (initial.bundle || initial.checkboxes) {
    problems.push(
      `selecting a filter is said twice: the card and a Bundle control (bundle=${initial.bundle} checkboxes=${initial.checkboxes})`,
    );
  }
  if (!initial.addText.includes("Add your own")) {
    problems.push(
      `Add your own is not a card in the shader grid` +
        (initial.stray ? ` (found ${JSON.stringify(initial.stray)} outside it` : "") +
        (initial.collision ? ", and it overlaps a shader card)" : initial.stray ? ")" : ""),
    );
  }
  const chosenRule = initial.rules.join("\n");
  const usesHighlight = /background(?:-color)?:\s*var\(--wash-accent\)/.test(
    chosenRule,
  );
  const paintsHex = /background(?:-color)?:\s*[^;]*#[0-9a-fA-F]{3,8}/.test(
    chosenRule,
  );
  if (!initial.highlight || !usesHighlight || paintsHex) {
    problems.push(
      `the selected card's background is not the theme highlight (token=${JSON.stringify(initial.highlight)} rule=${JSON.stringify(chosenRule)})`,
    );
  }

  if (out && initial.summary.startsWith("Picture filters")) {
    const section = page.locator(".picture-filters");
    await section.scrollIntoViewIfNeeded();
    await section.screenshot({
      path: path.join(out, "10-shaders-none.png"),
      animations: "disabled",
    });
    notes.push(`shot ${path.relative(ROOT, path.join(out, "10-shaders-none.png"))}`);
  }

  // We use a DOM click, not a pointer click. With a pointer click we would
  // wait until nothing covers the card, so an overlapping Add card would end
  // in a timeout instead of the overlap error from the grid check below.
  await page.evaluate(() => {
    document
      .querySelector(".shader-grid > .shader-card:not(.shader-add)")
      ?.click();
  });
  const one = await page.evaluate(() => {
    const details = document.querySelector(".shader-grid")?.closest("details");
    return (details?.querySelector("summary")?.innerText || "")
      .replace(/\s+/g, " ")
      .trim();
  });
  if (one !== "Picture filters 1 selected") {
    problems.push(
      `selecting one filter left the title as ${JSON.stringify(one)}`,
    );
  }
  await page.evaluate(() => {
    document
      .querySelectorAll(".shader-grid > .shader-card:not(.shader-add)")[1]
      ?.click();
  });
  const wash = await page.evaluate(() => {
    const card = document.querySelector(".shader-card.chosen");
    const probe = document.createElement("div");
    probe.style.backgroundColor = "var(--wash-accent)";
    document.body.appendChild(probe);
    const expected = getComputedStyle(probe).backgroundColor;
    probe.remove();
    return {
      title: (
        document.querySelector(".shader-grid")?.closest("details")?.querySelector("summary")
          ?.innerText || ""
      )
        .replace(/\s+/g, " ")
        .trim(),
      expected,
      actual: card ? getComputedStyle(card).backgroundColor : "(no chosen card)",
      checkbox: !!card?.querySelector("input"),
    };
  });
  if (wash.title !== "Picture filters 2 selected") {
    problems.push(
      `selecting two filters left the title as ${JSON.stringify(wash.title)}`,
    );
  }
  if (wash.checkbox) {
    problems.push("the selected card still contains a checkbox");
  }
  if (wash.actual !== wash.expected) {
    problems.push(
      `selected background is ${wash.actual}; the theme highlight is ${wash.expected}`,
    );
  }

  const layout = await page.evaluate(() => {
    const grid = document.querySelector(".shader-grid");
    const add = grid?.querySelector(":scope > .shader-add");
    if (!grid || !add) {
      return {
        error:
          "Add your own is not a card in the shader grid, so 1, 2, 21 and 22 shaders were not measured",
      };
    }
    const originals = [
      ...grid.querySelectorAll(":scope > .shader-card:not(.shader-add)"),
    ];
    if (!originals.length) {
      return { error: "the shader grid has no filter cards to measure" };
    }
    const clones = [];
    const results = [];
    const overlaps = (a, b) =>
      a.left < b.right - 0.5 &&
      b.left < a.right - 0.5 &&
      a.top < b.bottom - 0.5 &&
      b.top < a.bottom - 0.5;
    try {
      for (const n of [1, 2, 21, 22]) {
        while (originals.length + clones.length < n) {
          const clone = originals[0].cloneNode(true);
          clone.setAttribute("data-clone", "");
          grid.insertBefore(clone, add);
          clones.push(clone);
        }
        [...originals, ...clones].forEach((element, index) => {
          element.hidden = index >= n;
        });
        add.hidden = false;
        add.scrollIntoView({ block: "center", inline: "nearest" });
        const visible = [
          ...grid.querySelectorAll(":scope > .shader-card"),
        ].filter((element) => !element.hidden);
        const rects = visible.map((element) => {
          const box = element.getBoundingClientRect();
          return {
            left: box.left,
            top: box.top,
            right: box.right,
            bottom: box.bottom,
            add: element === add,
            text: (element.innerText || "").replace(/\s+/g, " ").trim().slice(0, 40),
          };
        });
        const hits = [];
        for (let i = 0; i < rects.length; i += 1) {
          for (let j = i + 1; j < rects.length; j += 1) {
            if (overlaps(rects[i], rects[j])) {
              hits.push(`${rects[i].text} ∩ ${rects[j].text}`);
            }
          }
        }
        const addRect = rects.find((rect) => rect.add);
        const area = addRect
          ? (addRect.right - addRect.left) * (addRect.bottom - addRect.top)
          : 0;
        const hit = addRect
          ? document.elementFromPoint(
              (addRect.left + addRect.right) / 2,
              (addRect.top + addRect.bottom) / 2,
            )
          : null;
        const rowTops = [...new Set(rects.map((rect) => Math.round(rect.top)))].sort(
          (a, b) => a - b,
        );
        results.push({
          n,
          shaders: rects.filter((rect) => !rect.add).length,
          overlaps: hits,
          reachable: !!(
            addRect &&
            area > 100 &&
            hit &&
            (hit === add || add.contains(hit))
          ),
          last: visible[visible.length - 1] === add,
          rows: rowTops.length,
          addRow: addRect ? rowTops.indexOf(Math.round(addRect.top)) + 1 : 0,
        });
      }
    } finally {
      clones.forEach((clone) => clone.remove());
      originals.forEach((element) => {
        element.hidden = false;
      });
    }
    return { results };
  });
  if (layout.error) {
    problems.push(layout.error);
  } else {
    for (const row of layout.results) {
      notes.push(
        `GRID ${row.n} shaders rows=${row.rows} addRow=${row.addRow} reachable=${row.reachable} overlaps=${row.overlaps.length}`,
      );
      if (row.shaders !== row.n || !row.reachable || !row.last || row.overlaps.length) {
        problems.push(`shader grid at ${row.n}: ${JSON.stringify(row)}`);
      }
    }
  }

  if (!problems.length) {
    const dropped = await page.evaluate(() => {
      const zone = document.querySelector(".shader-grid > .shader-add");
      if (!zone) return false;
      const file = new File(["void main(){}"], "crt-own.glsl");
      const data = new DataTransfer();
      data.items.add(file);
      zone.dispatchEvent(
        new DragEvent("drop", {
          bubbles: true,
          cancelable: true,
          dataTransfer: data,
        }),
      );
      return true;
    });
    if (!dropped) {
      problems.push("dropping a .glsl file on Add your own did not add it");
    } else {
      try {
        await page.waitForFunction(
          () =>
            (document.querySelector(".shader-grid")?.textContent || "").includes(
              "crt-own",
            ),
          { timeout: 2000 },
        );
      } catch {
        problems.push("dropping a .glsl file on Add your own did not add it");
      }
      const afterDrop = await page.evaluate(() =>
        (document.querySelector(".picture-filters summary")?.innerText || "")
          .replace(/\s+/g, " ")
          .trim(),
      );
      if (afterDrop !== "Picture filters 3 selected") {
        problems.push(
          `adding a shader by drop left the title as ${JSON.stringify(afterDrop)}`,
        );
      }
      const custom = page.locator(".shader-grid .shader-card", {
        hasText: "crt-own",
      });
      if (await custom.count()) await custom.first().click();
    }
  }

  return { problems, notes };
}

async function openShaders(page) {
  const shaders = page
    .locator("details.advanced")
    .filter({ has: page.locator(".shader-choices") });
  await shaders.waitFor();
  const open = await shaders.evaluate((element) => element.open);
  if (!open) await shaders.locator("summary").click();
  return shaders;
}

async function shaderText(page) {
  return page
    .locator(".shader-choices")
    .evaluate((element) => element.textContent || "");
}

async function openControls(page) {
  await page.getByRole("button", { name: "Controls", exact: true }).click();
  await page.locator(".controls-editor").waitFor();
}

async function shootEditor(page, file) {
  await page.evaluate(() => {
    for (const selector of [".app-shell", "main", ".screen"]) {
      const element = document.querySelector(selector);
      element.dataset.shotHeight = element.style.height;
      element.dataset.shotOverflow = element.style.overflow;
      element.style.height = "auto";
      element.style.overflow = "visible";
    }
  });
  const editor = page.locator(".controls-editor");
  await editor.evaluate((element) =>
    element.scrollIntoView({ block: "start" }),
  );
  const box = await editor.boundingBox();
  if (!box) throw new Error("the controls editor has no box to photograph");
  await page.setViewportSize({
    width: SIZE.width,
    height: Math.min(4800, Math.ceil(box.y + box.height + 24)),
  });
  fs.mkdirSync(path.dirname(file), { recursive: true });
  await editor.screenshot({ path: file, animations: "disabled" });
  await page.evaluate(() => {
    for (const selector of [".app-shell", "main", ".screen"]) {
      const element = document.querySelector(selector);
      element.style.height = element.dataset.shotHeight;
      element.style.overflow = element.dataset.shotOverflow;
    }
  });
  await page.setViewportSize(SIZE);
  console.log(`shot ${path.relative(ROOT, file)}`);
}

async function quoteHelp(page) {
  const count = await page.locator(".help-button").count();
  for (let index = 0; index < count; index += 1) {
    const button = page.locator(".help-button").nth(index);
    if (!(await button.isVisible())) continue;
    const label = await button.getAttribute("aria-label");
    await button.focus();
    const tip = page.locator(".help-tooltip");
    try {
      await tip.waitFor({ timeout: 2000 });
    } catch {
      continue;
    }
    const text = (await tip.innerText()).replace(/\s+/g, " ").trim();
    console.log(`HELP ${label}: ${text}`);
    await page.keyboard.press("Escape");
  }
}

async function main() {
  const checking = process.argv.includes("--check");
  const dist = argument("--dist") ? path.resolve(argument("--dist")) : null;
  const out = argument("--out") ? path.resolve(argument("--out")) : null;
  if (!dist || (!checking && !out)) {
    throw new Error("pass --dist and either --check or --out");
  }

  const rom = writeRom();
  try {
    exporter();
  } catch (error) {
    console.error(error.message || error);
    return 1;
  }
  const server = await serve(dist);
  const address = server.address();
  const browser = await chromium.launch(chromeLaunch());
  let code = 0;
  try {
    const page = await browser.newPage({
      viewport: SIZE,
      deviceScaleFactor: Number(process.env.ROMINABOX_SHOT_SCALE || 1), // builder_shots.py --scale
    });
    page.setDefaultTimeout(20000);
    // On every machine we photograph a builder that exports for macOS, so the
    // pictures of the walkthrough are the same everywhere.
    await page.addInitScript(() => {
      window.__ROMINABOX_EXPORT_TARGET__ = "macos";
    });
    await page.goto(`http://127.0.0.1:${address.port}/`, {
      waitUntil: "networkidle",
    });
    await page.getByRole("heading", { name: "Choose a game" }).waitFor();
    if (checking) {
      await checkPackOrder(page, dropRom, SHOTS);
      await checkUpdateProgress(browser, page.url());
    }
    if (!(await checkWhatTravels(page, checking ? null : out))) {
      code = 1;
      return;
    }
    await page.goto(`http://127.0.0.1:${address.port}/`, {
      waitUntil: "networkidle",
    });
    await page.getByRole("heading", { name: "Choose a game" }).waitFor();

    if (!checking) await shot(page, path.join(out, "01-game.png"));
    await page.locator("[data-drop='game']").evaluate((zone) => {
      zone.dispatchEvent(new DragEvent("dragover", { bubbles: true }));
    });
    if (!checking) await shot(page, path.join(out, "02-game-dragging.png"));
    await dropRom(page, rom);
    // We start identifying a dropped file at once, without waiting for Next.
    // The lookup is the only sign that we are reading the file.
    const lookup = page.getByRole("heading", { name: "Finding your game…" });
    const details = page.getByRole("heading", { name: "Game details" });
    const sawLookup = await lookup
      .waitFor({ timeout: 800 })
      .then(() => true)
      .catch(() => false);
    if (!checking && sawLookup) {
      await shot(page, path.join(out, "03-identifying.png"));
    }
    await details.waitFor();
    await page.waitForFunction(() => {
      const title = document.querySelector(".fields input");
      const system = document.querySelector(".fields select");
      return title && title.value.includes("SONIC") && system && system.value;
    });
    const identified = await page.locator(".fields input").inputValue();
    const system = await page.locator(".fields select").inputValue();
    console.log(
      `IDENTIFIED title=${JSON.stringify(identified)} system=${system}`,
    );
    const consoleOptions = await page.locator(".fields select").evaluate((select) =>
      [...select.options]
        .filter((option) => option.value)
        .map((option) => ({
          value: option.value,
          text: option.textContent.trim(),
          disabled: option.disabled,
        })),
    );
    const marked = consoleOptions.filter(
      (option) => option.text.includes("no core yet") || option.disabled,
    );
    const dreamcast = consoleOptions.find((option) => option.value === "dreamcast");
    console.log(
      `CONSOLES dreamcast=${JSON.stringify(dreamcast)} marked=${marked.length}`,
    );
    if (
      !dreamcast ||
      dreamcast.text !== "Dreamcast" ||
      dreamcast.disabled ||
      marked.length
    ) {
      console.error(
        "a console whose core is not on disk is not offered as itself",
      );
      console.error(JSON.stringify(dreamcast));
      console.error(JSON.stringify(marked.slice(0, 5)));
      code = 1;
      return;
    }
    const cartridge = page.locator("[data-traveling]");
    const cartridgeText = (await cartridge.count())
      ? (await cartridge.innerText()).replace(/\s+/g, " ")
      : "";
    console.log(`CARTRIDGE ${JSON.stringify(cartridgeText || "(no Also importing line)")}`);
    // The line shows the file name, not the game's. The title comes from
    // the header, and the file that goes with the game keeps its name on disk.
    if (
      !cartridgeText.includes(path.basename(rom)) ||
      cartridgeText.includes("Also importing")
    ) {
      console.error(
        "a single file does not show just itself on the details step",
      );
      code = 1;
      return;
    }
    if (!checking) {
      await shot(page, path.join(out, "04-details.png"));
      await page
        .locator("details.advanced summary", { hasText: "More details" })
        .click();
      await shot(page, path.join(out, "05-details-more.png"));
      await quoteHelp(page);
    }

    await clickNext(page);
    await page.getByRole("heading", { name: "Choose a menu and options" }).waitFor();
    const designs = await page
      .getByLabel("Menu design")
      .evaluate((select) =>
        [...select.options].map((option) => option.textContent.trim()),
      );
    console.log(`DESIGNS ${designs.join(" | ")}`);

    // Every label on a step must be in the interface font, including the
    // design selector and the palette names. We read the font from the
    // browser, not from the stylesheet, because the result of the cascade is
    // what appears on screen. We run this check on the --check path, which
    // is the one in the test suite.
    const fonts = await page.evaluate(() => {
      const family = (selector) => {
        const element = document.querySelector(selector);
        return element ? getComputedStyle(element).fontFamily : "(absent)";
      };
      return {
        body: getComputedStyle(document.body).fontFamily,
        designLabel: family(".design-select"),
        paletteButton: family(".palette-picker button"),
      };
    });
    console.log(`FONTS ${JSON.stringify(fonts)}`);
    const odd = ["designLabel", "paletteButton"].filter(
      (key) => fonts[key] !== fonts.body,
    );
    if (odd.length) {
      console.error("a control on the menu step is not in the interface font");
      console.error(
        odd.map((key) => `${key} is ${fonts[key]}`).join("; ") +
          `; body is ${fonts.body}`,
      );
      code = 1;
      return;
    }

    const screen = page.locator(".screen-2");
    const overflow = await screen.evaluate(el => el.scrollHeight - el.clientHeight);
    if (SIZE.width >= 1140 && SIZE.height >= 820 && overflow > 1)
      throw new Error("Menu cards require scrolling by " + overflow + "px");
    await page.getByRole("button", { name: "Advanced", exact: true }).click();
    const playOptions = await page.evaluate(() => {
      const wanted = [
        "Keep playing in the background",
        "Autosave on quit",
      ];
      const settings = document.querySelector(".play-options");
      return wanted.map((label) => {
        const box = [...document.querySelectorAll("label")].find((item) =>
          (item.textContent || "").includes(label),
        );
        const input = box?.control;
        return {
          label,
          present: !!box,
          checked: !!input?.checked,
          inSettings: !!(settings && box && settings.contains(box)),
          inDisclosure: !!box?.closest("details"),
          help: !!document.querySelector(
            `[aria-label="About ${label.toLowerCase()}"]`,
          ),
        };
      });
    });
    console.log(`PLAY ${JSON.stringify(playOptions)}`);
    if (
      playOptions.some(
        (option) =>
          !option.present ||
          option.checked !== (option.label === "Autosave on quit") ||
          !option.inSettings ||
          option.inDisclosure ||
          !option.help,
      )
    ) {
      console.error(
        "background play and autosave are not options with help beside the startup logo",
      );
      code = 1;
      return;
    }
    if (out) {
      await page.locator(".play-options").screenshot({
        path: path.join(out, "i4-options.png"),
      });
      console.log("shot i4-options.png");
    }
    await page.locator(".panel-back").click();

    if (!checking) {
      for (const palette of ["blue", "green", "amber"]) {
        await page
          .getByRole("button", {
            name: palette[0].toUpperCase() + palette.slice(1),
          })
          .click();
        await waitForMenuImage(page, palette);
        const src = await page.locator(".menu-frame img").getAttribute("src");
        console.log(`PREVIEW ${palette} ${src}`);
        const file = path.join(out, `06-menu-${palette}.png`);
        await shot(page, file);
        const image = path.join(out, `06-menu-${palette}-frame.png`);
        await page.locator(".menu-frame img").screenshot({ path: image });
        const digest = createHash("sha256")
          .update(fs.readFileSync(image))
          .digest("hex")
          .slice(0, 12);
        console.log(`PREVIEW HASH ${palette} ${digest}`);
      }
      await page.getByRole("button", { name: "Blue" }).click();
      await waitForMenuImage(page, "blue");

      await page.getByRole("button", { name: "Advanced", exact: true }).click();
      await page
        .getByRole("button", { name: "About startup logo", exact: true })
        .hover();
      await page.locator(".help-tooltip").waitFor();
      await shot(page, path.join(out, "07-menu-help.png"));
      await page.keyboard.press("Escape");

      await page.locator(".panel-back").click();
      await page.locator(".menu-settings details.advanced summary").click();
      await shot(page, path.join(out, "08-menu-customize.png"));
      await page.locator(".menu-settings .labeled-choice:has(#menu-sounds)").screenshot({
        path: path.join(out, "08-menu-sounds.png"),
        animations: "disabled",
      });
      console.log(`shot ${path.relative(ROOT, path.join(out, "08-menu-sounds.png"))}`);
      await quoteHelp(page);
    } else {
      await waitForMenuImage(page, "blue");
      const src = await page.locator(".menu-frame img").getAttribute("src");
      console.log(`PREVIEW blue ${src}`);
    }

    const customize = page.locator(".menu-settings details.advanced");
    if (!(await customize.evaluate((element) => element.open))) {
      await customize.locator("summary").click();
    }
    const sounds = await page.evaluate(() => {
      const choice = document.querySelector(".menu-settings .labeled-choice:has(#menu-sounds)");
      const preview = choice?.querySelector(".menu-sound-preview button");
      const select = choice?.querySelector("select");
      if (!choice || !preview || !select) return { found: false };
      const previewBox = preview.getBoundingClientRect();
      const selectBox = select.getBoundingClientRect();
      return {
        found: true,
        sameLine:
          previewBox.height > 0 &&
          previewBox.top < selectBox.bottom - 1 &&
          previewBox.bottom > selectBox.top + 1,
        previewTop: Math.round(previewBox.top),
        selectTop: Math.round(selectBox.top),
        selectBottom: Math.round(selectBox.bottom),
        help: Boolean(choice.querySelector(".help-button")),
      };
    });
    console.log(`MENU SOUNDS ${JSON.stringify(sounds)}`);
    if (!sounds.found || !sounds.sameLine) {
      console.error("the menu sounds preview is on its own line, below the picker");
      code = 1;
    }
    if (sounds.help) {
      console.error("the menu sounds field has help text again");
      code = 1;
    }

    if (!checking) {
      const customize = page.locator(".menu-settings details.advanced");
      if (await customize.evaluate((element) => element.open)) {
        await customize.locator("summary").click();
      }
    }

    await page.getByRole("button", { name: "Visual enhancements" }).click();
    await openShaders(page);
    await page.waitForTimeout(400);
    const visible = await page.evaluate(() => {
      const details = [...document.querySelectorAll("details.advanced")].find(
        (element) => element.open && element.querySelector(".shader-choices"),
      );
      if (!details) return { found: false };
      const screen = details.closest(".screen");
      // We check the first row of cards, not the summary row. The check must
      // fail when the summary is just inside the area and every shader is below
      // the fold, and the <details> element is the same in both cases.
      const box = details.querySelector(".shader-card").getBoundingClientRect();
      const frame = screen
        ? screen.getBoundingClientRect()
        : { top: 0, bottom: window.innerHeight };
      return {
        found: true,
        top: Math.round(box.top),
        frameTop: Math.round(frame.top),
        frameBottom: Math.round(frame.bottom),
        bottom: Math.round(box.bottom),
        inside: box.top >= frame.top - 1 && box.bottom <= frame.bottom + 1,
      };
    });
    console.log(`ADVANCED ${JSON.stringify(visible)}`);
    if (!visible.found || !visible.inside) {
      console.error(
        "opening the picture filters does not bring the cards into view",
      );
      console.error(JSON.stringify(visible));
      code = 1;
      return;
    }

    const shaders = (await shaderText(page)).replace(/\s+/g, " ").trim();
    const pictures = await page.locator(".shader-choices img").count();
    console.log(`SHADERS pictures=${pictures} text=${JSON.stringify(shaders)}`);
    const missing = ["Scanlines", "Phosphor"].filter(
      (name) => !shaders.includes(name),
    );
    if (missing.length) {
      console.error("shader packaging is not on the menu step");
      console.error(`missing ${missing.join(", ")}`);
      code = 1;
      return;
    }
    // An <img> that does not load shows as an empty box, not an error, so
    // counting them would not catch broken pictures. We require each preview
    // to have loaded and to have pixels.
    const blank = await page
      .locator(".shader-choices img")
      .evaluateAll((images) =>
        images
          .filter((image) => !image.complete || image.naturalWidth === 0)
          .map((image) => image.getAttribute("src") || "(no src)"),
      );
    if (pictures < 2 || blank.length) {
      console.error("a picture filter has no preview a person can see");
      console.error(`pictures=${pictures} blank=${JSON.stringify(blank)}`);
      code = 1;
      return;
    }
    const picker = await checkShaderPicker(page, checking ? null : out);
    for (const line of picker.notes) console.log(line);
    if (picker.problems.length) {
      for (const problem of picker.problems) console.error(problem);
      code = 1;
      return;
    }
    if (!checking) {
      await shot(page, path.join(out, "09-shaders.png"));
      await page.getByLabel("Starts on").selectOption("phosphor");
      const shadersRow = page.locator(".picture-filters");
      await shadersRow.scrollIntoViewIfNeeded();
      await shot(page, path.join(out, "10-shaders-chosen.png"));
      await shadersRow.screenshot({
        path: path.join(out, "10-shaders-row.png"),
        animations: "disabled",
      });
      console.log(
        `shot ${path.relative(ROOT, path.join(out, "10-shaders-row.png"))}`,
      );
      // We also check the grid at 21 cards, which is not a round number. The
      // catalogue has two presets, so we add copies, labelled as copies, and
      // remove them before the walk continues.
      await page.evaluate(() => {
        const grid = document.querySelector(".shader-grid");
        const add = grid.querySelector(".shader-add");
        const original = grid.querySelector(".shader-card:not(.shader-add)");
        const clones = [];
        while (
          grid.querySelectorAll(".shader-card:not(.shader-add)").length < 21
        ) {
          const clone = original.cloneNode(true);
          clone.setAttribute("data-clone", "");
          const name = clone.querySelector(".shader-name");
          if (name) name.textContent = `Filter ${clones.length + 3}`;
          grid.insertBefore(clone, add);
          clones.push(clone);
        }
        window.__shaderClones = clones;
      });
      // The content of the menu step scrolls inside .screen. A shot of an
      // element in there stops at the fold, so a 21-card grid looks like two
      // rows and then the Back button. We lift the clip for the shot, then put it back.
      try {
        await page.evaluate(() => {
          for (const selector of [".app-shell", "main", ".screen"]) {
            const element = document.querySelector(selector);
            element.dataset.shotHeight = element.style.height;
            element.dataset.shotOverflow = element.style.overflow;
            element.style.height = "auto";
            element.style.overflow = "visible";
          }
        });
        const gridBox = await page.locator(".shader-grid").boundingBox();
        if (!gridBox) throw new Error("the shader grid has no box to photograph");
        await page.setViewportSize({
          width: SIZE.width,
          height: Math.min(4800, Math.ceil(gridBox.y + gridBox.height + 24)),
        });
        await page.locator(".shader-grid").screenshot({
          path: path.join(out, "10-shaders-21.png"),
          animations: "disabled",
        });
        console.log(
          `shot ${path.relative(ROOT, path.join(out, "10-shaders-21.png"))}`,
        );
      } finally {
        await page.evaluate(() => {
          for (const clone of window.__shaderClones || []) clone.remove();
          delete window.__shaderClones;
          for (const selector of [".app-shell", "main", ".screen"]) {
            const element = document.querySelector(selector);
            if (!element || element.dataset.shotHeight === undefined) continue;
            element.style.height = element.dataset.shotHeight;
            element.style.overflow = element.dataset.shotOverflow;
          }
        });
        await page.setViewportSize(SIZE);
      }
      await quoteHelp(page);
      await page
        .locator("details.advanced")
        .filter({ has: page.locator(".shader-choices") })
        .locator("summary")
        .click();
    }

    await page.locator(".panel-back").click();
    if (!checking) {
      const menu = page.getByLabel("Menu design");
      const design = await menu.inputValue();
      await menu.selectOption("none");
      await page.getByText("No in-game menu.").waitFor();
      await shot(page, path.join(out, "11-menu-off.png"));
      await menu.selectOption(design);
      await waitForMenuImage(page, "blue");
    }

    await openControls(page);
    await page.waitForFunction(() => {
      const image = document.querySelector("svg.controller-scene image");
      return (image?.getAttribute("href") || "").endsWith(".svg");
    });
    const drawing = await page
      .locator("svg.controller-scene image")
      .getAttribute("href");
    console.log(`DRAWING default ${drawing}`);
    const actionHeader = (
      await page.locator(".controls-table thead th").allTextContents()
    ).map((text) => text.trim());
    console.log(`CONTROLS COLUMNS ${JSON.stringify(actionHeader)}`);
    if (!actionHeader.includes("Action label")) {
      console.error(
        "the controller table's column says Action, not Action label",
      );
      code = 1;
    }

    if (checking) {
      if (code !== 0) return;
      await clickNext(page);
      await page.getByRole("heading", { name: "Export your game" }).waitFor();
      const exportText = (await page.locator("main").innerText()).replace(
        /\s+/g,
        " ",
      );
      if (/zip/i.test(exportText)) {
        console.error(
          `the export step still talks about a zip: ${JSON.stringify(exportText)}`,
        );
        code = 1;
        return;
      }
      const note = await page.locator(".screen-3").innerText();
      const create = page.getByRole("button", {
        name: "Create app",
        exact: true,
      });
      if (!(await create.isDisabled()) || note.includes("Export is available in the desktop app")) {
        console.error("export is not the disabled browser step");
        code = 1;
        return;
      }
      if (!(await downloadNotice(page, null))) {
        code = 1;
        return;
      }
      console.log("builder check ok");
      return;
    }

    await shot(page, path.join(out, "12-controls.png"));
    await page.locator(".controls-table").screenshot({
      path: path.join(out, "12-controls-table.png"),
      animations: "disabled",
    });
    console.log(
      `shot ${path.relative(ROOT, path.join(out, "12-controls-table.png"))}`,
    );
    await page.locator(".controls-table .device-bindings summary").first().click();
    await page.locator(".controls-table").screenshot({
      path: path.join(out, "12-controls-devices-open.png"),
      animations: "disabled",
    });
    await shootEditor(page, path.join(out, "controllers/megadrive.png"));
    // Hotkeys, then with the pointer on an ×, the only way to remove one.
    const hotkeys = page.locator(".hotkeys");
    const menuShot = (name) =>
      hotkeys.screenshot({ path: path.join(out, name), animations: "disabled" });
    await menuShot("12-hotkeys.png");
    await hotkeys.locator(".hotkey-remove").first().hover();
    await menuShot("12-hotkeys-hover.png");

    await clickNext(page);
    await page.getByRole("heading", { name: "Export your game" }).waitFor();
    await shot(page, path.join(out, "13-export.png"));
    await page.locator(".platform > button").click(); // this machine's until Change
    await shot(page, path.join(out, "13-export-platform.png"));
    await page.locator(".platform > button").click();
    await quoteHelp(page);
    if (!(await downloadNotice(page, out))) {
      code = 1;
      return;
    }

    await page.getByRole("button", { name: "Details", exact: true }).click();
    await page.getByRole("heading", { name: "Game details" }).waitFor();
    await page.locator(".fields select").selectOption("ps1");
    await page.waitForTimeout(300);
    const stopped = await page
      .getByRole("button", { name: "Next", exact: true })
      .isDisabled();
    console.log(`PLAYSTATION next-disabled=${stopped}`);
    if (stopped) {
      await shot(page, path.join(out, "14-playstation-stopped.png"));
    }

    const seen = new Set(["megadrive"]);
    for (const profile of profiles()) {
      if (!profile.system || seen.has(profile.id)) continue;
      fs.mkdirSync(path.dirname(profile.standIn), { recursive: true });
      fs.writeFileSync(profile.standIn, Buffer.from("not a real game"));
      await page.goto(new URL("/", page.url()).href, {
        waitUntil: "networkidle",
      });
      await page.getByRole("heading", { name: "Choose a game" }).waitFor();
      await dropRom(page, profile.standIn);
      await page.getByRole("heading", { name: "Game details" }).waitFor();
      // We read this once the lookup has replaced the file name with the game's.
      await page.waitForFunction(() => document.querySelector(".fields input")?.value);
      // A stand-in has no header, so for a console we tell apart by its header,
      // as Game Boy from Game Boy Color, we choose the console as a person would.
      const select = page.locator(".fields select");
      if (!(await select.inputValue())) await select.selectOption(profile.system);
      const kept = await select.inputValue();
      if (kept !== profile.system) {
        console.error(`${profile.standIn} was opened as ${kept}`);
        continue;
      }
      await clickNext(page);
      await page.getByRole("heading", { name: "Choose a menu and options" }).waitFor();
      await openControls(page);
      const sharing = profiles().filter(
        (item) => item.system === profile.system,
      );
      for (const item of sharing) {
        const variant = page.getByLabel("Controller variant");
        if ((await variant.count()) === 1) await variant.selectOption(item.id);
        await page
          .getByRole("table", { name: `${item.name} controls` })
          .waitFor();
        if (item.image) {
          await page.waitForFunction(
            (stem) => {
              const image = document.querySelector(
                "svg.controller-scene image",
              );
              return (image?.getAttribute("href") || "").includes(stem);
            },
            item.image.replace(/\.png$/, ""),
          );
          const href = await page
            .locator("svg.controller-scene image")
            .getAttribute("href");
          console.log(`DRAWING ${item.id} ${href}`);
        } else {
          const scenes = await page.locator("svg.controller-scene").count();
          console.log(`DRAWING ${item.id} none scenes=${scenes}`);
        }
        await shootEditor(page, path.join(out, `controllers/${item.id}.png`));
        seen.add(item.id);
      }
    }
    // We photograph every pad through the builder, or stop the walk with an error.
    const missed = profiles().filter((profile) => !seen.has(profile.id));
    for (const profile of missed) console.error(`UNREACHABLE ${profile.id}`);
    if (missed.length) code = 1;
  } finally {
    await browser.close();
    await new Promise((resolve) => server.close(resolve));
    // A return inside try skips everything after this block, so we exit here,
    // or a failed check would end with a success code.
    if (code !== 0) process.exit(code);
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
