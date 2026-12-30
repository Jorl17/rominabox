import {
  mkdirSync,
  mkdtempSync,
  rmdirSync,
  unlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { act } from "react";
import { afterAll, afterEach, beforeAll, expect, it, vi } from "vitest";
import {
  button,
  container,
  inspectHandlers,
  nativeBridge,
  openDetails,
  travelingHandlers,
  waitForText,
} from "./App.testing";
import * as bridge from "./bridge";

beforeAll(() => vi.stubGlobal("__ROMINABOX_EXPORT_TARGET__", "windows"));
afterAll(() => vi.unstubAllGlobals());
afterEach(() => vi.restoreAllMocks());

function scratch() {
  const root = mkdtempSync(join(tmpdir(), "builder-settings-"));
  const files: string[] = [];
  const folders: string[] = [];
  return {
    root,
    mkdir(name: string) {
      const path = join(root, name);
      mkdirSync(path);
      folders.push(path);
    },
    write(name: string, value: string | Buffer) {
      const path = join(root, name);
      writeFileSync(path, value);
      files.push(path);
      return path;
    },
    clear() {
      files.forEach((path) => unlinkSync(path));
      folders.forEach((path) => rmdirSync(path));
      rmdirSync(root);
    },
  };
}

// A minimal disc with serial SCES-12345 and a single non-zero ELF word.
function disc() {
  const iso = Buffer.alloc(23 * 2048);
  iso.write("\x01CD001\x01", 16 * 2048, "ascii");
  function entry(
    start: number,
    name: string,
    sector: number,
    size: number,
    dir = false,
  ) {
    const length = (34 + name.length) & ~1;
    iso[start] = length;
    iso.writeUInt32LE(sector, start + 2);
    iso.writeUInt32LE(size, start + 10);
    iso[start + 25] = dir ? 2 : 0;
    iso[start + 32] = name.length;
    iso.write(name, start + 33, "ascii");
    return length;
  }
  entry(16 * 2048 + 156, "\0", 20, 2048, true);
  const boot = "BOOT2 = cdrom0:\\SCES_123.45;1\r\n";
  const length = entry(20 * 2048, "SYSTEM.CNF;1", 21, boot.length);
  entry(20 * 2048 + length, "SCES_123.45;1", 22, 2048);
  iso.write(boot, 21 * 2048);
  iso.write("\x7fELF", 22 * 2048, "ascii");
  return iso;
}

function bios() {
  const data = Buffer.alloc(4194304);
  data.write("0100AC20000101");
  data.write("0100AC20000101", 16);
  data.write("RESET", 256);
  data[268] = 16;
  data.write("ROMVER", 272);
  data[284] = 14;
  return data;
}

async function selectFile(selector: string, file: File) {
  const input = container.querySelector<HTMLInputElement>(selector)!;
  await act(async () => {
    Object.defineProperty(input, "files", {
      configurable: true,
      value: [file],
    });
    input.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

async function press(label: string) {
  const control = button(label);
  expect(control.disabled).toBe(false);
  await act(async () => control.click());
}

async function gameSettings() {
  nativeBridge.on = true;
  await press("Next");
  await waitForText("Game settings");
  const section =
    container.querySelector<HTMLDetailsElement>(".settings-import")!;
  expect(section.open).toBe(false);
  act(() => section.parentElement!.querySelector("summary")!.click());
  act(() => section.querySelector("summary")!.click());
  return section;
}

it("reviews global and matching game settings before overrides and restores earlier choices on removal", async () => {
  const fixture = scratch();
  try {
    fixture.mkdir("inis");
    fixture.mkdir("gamesettings");
    fixture.write(
      "inis/PCSX2.ini",
      "[EmuCore]\nEnableGameFixes=false\n[EmuCore/GS]\nupscale_multiplier=3\n[Folders]\nBios=private-location",
    );
    const path = fixture.write("disc.iso", disc());
    const firmware = fixture.write("test.bin", bios());
    const system = "ps2";
    inspectHandlers.inspect = async (file) => ({
      title: "Sample",
      system,
      source: "filename",
      filename: file.name,
      size: file.size,
    });
    travelingHandlers.list = async (entry) => ({ entry, files: ["disc.iso"] });
    await selectFile(
      'input[type="file"]',
      Object.assign(new File([""], "disc.iso"), { path }),
    );
    await waitForText("Add BIOS files (optional)");
    await selectFile("input[data-firmware]", new File([""], firmware));
    await waitForText("Ready to go");
    const section = await gameSettings();
    const resolution = container.querySelector<HTMLSelectElement>(
      "#game-option-resolution",
    )!;
    act(() => {
      resolution.closest("details")!.querySelector("summary")!.click();
      resolution.value = "2";
      resolution.dispatchEvent(new Event("change", { bubbles: true }));
    });

    // Redirect just the platform-specific folder lookup to the fixture.
    const real = bridge.importSettings;
    vi.spyOn(bridge, "importSettings").mockImplementation((request) => {
      const { source } = request;
      if (source?.kind !== "installation" || source.folder)
        return real(request);
      return real({ ...request, source: { ...source, folder: fixture.root } });
    });
    await press("Use my PCSX2 settings");
    expect(section.textContent).toContain("Found global PCSX2 settings only");
    await press("Cancel");
    fixture.write(
      "gamesettings/SCES-12345_464C457F.ini",
      "[EmuCore/GS]\nupscale_multiplier=4",
    );
    const pick = vi
      .spyOn(bridge, "pickSettings")
      .mockResolvedValue(fixture.root);
    await press("Choose PCSX2 folder");
    expect(pick).toHaveBeenCalledWith("pcsx2", true);
    expect(section.textContent).toContain(
      "global PCSX2 settings and settings for this edition",
    );
    expect(section.textContent).toContain("Replaces your choice");
    expect(section.textContent).toContain("What won’t be imported");
    expect(container.textContent).not.toContain("private-location");
    expect(resolution.value).toBe("2");
    expect(resolution.disabled).toBe(false);
    await press("Apply settings");
    expect(resolution.value).toBe("4");
    expect(resolution.disabled).toBe(true);
    expect(section.textContent).toContain("2 imported");

    await press("Paste or type");
    const text = section.querySelector("textarea")!;
    act(() => {
      Object.getOwnPropertyDescriptor(
        HTMLTextAreaElement.prototype,
        "value",
      )!.set!.call(text, "[EmuCore/GS]\nupscale_multiplier = 6");
      text.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await press("Preview settings");
    expect(section.textContent).toContain("Internal Resolution");
    expect(section.textContent).not.toContain("Automatic game fixes");
    expect(resolution.value).toBe("4");
    await press("Apply settings");
    expect(resolution.value).toBe("6");
    await act(async () =>
      section
        .querySelector<HTMLButtonElement>(
          '[aria-label="Remove Internal Resolution"]',
        )!
        .click(),
    );
    expect(resolution.value).toBe("2");
    expect(resolution.disabled).toBe(false);
    expect(section.textContent).toContain("1 imported");
    await press("Remove all");
    expect(section.textContent).not.toContain("Imported settings");
  } finally {
    fixture.clear();
  }
});

it("imports an options file for a Game Boy game without offering PCSX2 choices", async () => {
  const fixture = scratch();
  try {
    const system = "gb";
    inspectHandlers.inspect = async (file) => ({
      title: "Sample",
      system,
      source: "filename",
      filename: file.name,
      size: file.size,
    });
    await openDetails("colors.gb");
    const section = await gameSettings();
    expect(section.textContent).not.toContain("PCSX2");
    const file = fixture.write(
      "colors.opt",
      'gambatte_gb_colorization = "GBC"',
    );
    const pick = vi.spyOn(bridge, "pickSettings").mockResolvedValue(file);
    await press("Choose file");
    expect(pick).toHaveBeenCalledWith("libretro", false);
    expect(section.textContent).toContain("Game Boy Color");
    await press("Apply settings");
    const palette = container.querySelector<HTMLSelectElement>(
      "#game-option-palette",
    )!;
    expect(palette.value).toBe("GBC");
    expect(palette.disabled).toBe(true);
    await press("Remove all");
    expect(palette.value).toBe("auto");
    expect(palette.disabled).toBe(false);
  } finally {
    fixture.clear();
  }
});
