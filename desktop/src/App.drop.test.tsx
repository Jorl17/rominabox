import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  rmdirSync,
  unlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { cliResult } from "./cliTesting";
import type { GameFiles, ImportRequest, Enhancements } from "./bridge";
import type { Hotkeys } from "./hotkeys";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The desktop shell, answered here: we keep the window's drop callback and
// the games the builder starts to identify.
const shell = vi.hoisted(() => ({
  drop: (() => {}) as (
    paths: string[],
    position: { x: number; y: number },
  ) => void,
  identified: [] as string[],
  files: [] as string[],
  cache: "",
  lookup: null as Promise<void> | null,
  target: "macos",
  project: {} as object,
  reviews: [] as Enhancements[],
  pick: [] as string[],
}));
vi.mock("./bridge", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./bridge")>();
  return {
    ...actual,
    native: true,
    onNativeDrop: (callback: typeof shell.drop) => {
      shell.drop = callback;
      return Promise.resolve(() => {});
    },
    onExportProgress: () => Promise.resolve(() => {}),
    onAboutRequested: () => Promise.resolve(() => {}),
    defaultDestination: () => Promise.resolve("/Games"),
    exportTarget: () => Promise.resolve(shell.target),
    intelMacsDefault: async () => false,
    splitDrop: async (paths: string[]) => cliResult("split-drop", { paths }),
    enhancements: async (query: object) => cliResult("enhancements", query),
    hotkeyDefaults: async (system: string) =>
      cliResult<{ hotkeys: Hotkeys }>("hotkey-defaults", { system }).hotkeys,
    assessFirmware: async (system: string, files: string[]) =>
      cliResult("firmware", { system, files }),
    travelingFiles: async (rom: string, system: string, files: GameFiles) =>
      cliResult("content", { rom, system, files }),
    pickProjectOpen: async () => "project.rominabox",
    openProject: async () => ({ settings: shell.project }),
    importSettings: async (request: ImportRequest) => {
      shell.reviews.push(request.selection);
      return cliResult("import-settings", request);
    },
    pickGameFiles: async () => shell.pick,
    pickFile: async () => shell.pick[0],
    games: () => Promise.resolve([]),
    inspectGame: async (
      rom: string,
      _online: boolean,
      system?: string,
      files?: GameFiles,
    ) => {
      shell.identified.push(rom);
      await shell.lookup;
      shell.files = files?.added ?? [];
      return cliResult("inspect", {
        rom,
        online: false,
        cache: shell.cache,
        system,
        files,
      });
    },
  };
});
import { App } from "./App";
(
  globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLDivElement;
let cleanup = () => {};
afterEach(() => cleanup());

async function settle() {
  await act(async () => {
    for (let turn = 0; turn < 20; turn += 1) await Promise.resolve();
  });
}

describe("a file dropped on the window", () => {
  beforeEach(async () => {
    shell.identified = [];
    shell.files = [];
    shell.pick = [];
    shell.lookup = null;
    shell.reviews = [];
    container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    const elementFromPoint = document.elementFromPoint;
    cleanup = () => {
      document.elementFromPoint = elementFromPoint;
      act(() => root.unmount());
      container.remove();
    };
    act(() => root.render(<App />));
    await settle();
    document.elementFromPoint = () =>
      container.querySelector(".drop-zone") ?? container.querySelector("h1");
  });

  it("is not a game for the builder while the Installed games section covers it", async () => {
    const link = [...container.querySelectorAll("button")].find(
      (each) => each.textContent === "Installed games",
    )!;
    act(() => link.click());
    await settle();
    // jsdom lays nothing out, so we say what is under the drop.
    document.elementFromPoint = () => container.querySelector(".game-data h1");

    await act(async () => shell.drop(["/Games/Sonic.md"], { x: 400, y: 300 }));
    await settle();

    expect(shell.identified).toEqual([]);
  });

  async function drop(...paths: string[]) {
    await act(async () => shell.drop(paths, { x: 400, y: 300 }));
    await settle();
  }

  async function click(label: string) {
    const button = [...container.querySelectorAll("button")].find(
      (b) => b.textContent?.trim() === label,
    );
    if (!button) throw new Error("Missing button " + label);
    await act(async () => button.click());
    await settle();
  }

  describe("with a disc and an HD texture pack", () => {
    let root: string, game: string, pack: string, patch: string;
    const texture = "aabbccdd-00001111.png";
    beforeEach(() => {
      root = mkdtempSync(join(tmpdir(), "builder-drop-"));
      shell.cache = join(root, "cache");
      game = join(root, "Example.iso");
      patch = join(root, "Fix.ips");
      pack = join(root, "SLUS-25012");
      writeFileSync(game, "BOOT2 = cdrom0:\\SLUS_250.12;1");
      writeFileSync(patch, "PATCH\x00\x00\x00\x00\x01BEOF");
      mkdirSync(pack);
      writeFileSync(
        join(pack, texture),
        Buffer.from(
          "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
          "base64",
        ),
      );
    });
    afterEach(() => {
      unlinkSync(join(pack, texture));
      rmdirSync(pack);
      unlinkSync(game);
      unlinkSync(patch);
      rmdirSync(root);
    });

    it("lets the author select emulator codes dropped before a cartridge", async () => {
      const rom = join(root, "Example.md");
      const codes = join(root, "Camera.CHT");
      writeFileSync(rom, Buffer.alloc(512));
      writeFileSync(
        codes,
        'cheats = 1\ncheat0_desc = "Camera"\ncheat0_code = "AAAA-BBBB"\ncheat0_enable = false\n',
      );
      try {
        await drop(codes);
        expect(shell.identified).toEqual([]);
        await drop(rom);
        expect(shell.identified).toEqual([rom]);
        const label = container.querySelector<HTMLLabelElement>(
          ".native-patches label",
        )!;
        expect(label.textContent).toBe("Camera");
        const box = label.control as HTMLInputElement;
        expect(box.checked).toBe(false);
        await act(async () => box.click());
        expect(box.checked).toBe(true);
        expect(container.textContent).not.toContain("Use only my patch files");
      } finally {
        unlinkSync(codes);
        unlinkSync(rom);
      }
    });

    it("keeps a valid pack and names the broken archive from the same drop", async () => {
      const bad = join(root, "Broken.7z");
      writeFileSync(bad, "truncated");
      try {
        await drop(bad, game, pack);
        expect(container.querySelector(".pack-line strong")?.textContent).toBe(
          "SLUS-25012",
        );
        expect(container.textContent).toContain("Broken.7z");
      } finally {
        unlinkSync(bad);
      }
    });

    it("orders HD packs dropped with a game and keeps the remaining pack", async () => {
      const second = join(root, "Interface");
      mkdirSync(second);
      copyFileSync(join(pack, texture), join(second, texture));
      try {
        await drop(game, pack, second);
        const names = () =>
          [...container.querySelectorAll(".pack-line strong")].map(
            (n) => n.textContent,
          );
        expect(names()).toEqual(["SLUS-25012", "Interface"]);
        expect(container.querySelector(".texture-pack > .note")).toBeNull();
        await act(async () =>
          container
            .querySelector<HTMLButtonElement>(
              '[aria-label="Move Interface up"]',
            )!
            .click(),
        );
        expect(names()).toEqual(["Interface", "SLUS-25012"]);
        await click("Remove pack");
        expect(names()).toEqual(["SLUS-25012"]);
      } finally {
        unlinkSync(join(second, texture));
        rmdirSync(second);
      }
    });

    it("keeps the author's patch choices when switching between external and included patches", async () => {
      const iso = Buffer.alloc(26 * 2048);
      const entry = (
        offset: number,
        name: string,
        sector: number,
        length: number,
      ) => {
        iso[offset] = (34 + name.length) & ~1;
        iso.writeUInt32LE(sector, offset + 2);
        iso.writeUInt32LE(length, offset + 10);
        iso[offset + 32] = name.length;
        iso.write(name, offset + 33);
        return iso[offset];
      };
      iso.write("\x01CD001\x01", 16 * 2048);
      entry(16 * 2048 + 156, "\0", 20, 2048);
      iso[16 * 2048 + 156 + 25] = 2;
      const config = "BOOT2 = cdrom0:\\SCUS_974.81;1\r\n";
      const size = entry(20 * 2048, "SYSTEM.CNF;1", 23, config.length);
      entry(20 * 2048 + size, "SCUS_974.81;1", 24, 2048);
      iso.write(config, 23 * 2048);
      iso.write("\x7fELF", 24 * 2048);
      iso.writeUInt32LE(0x464c457f ^ 0x2f123fd8, 24 * 2048 + 4);
      writeFileSync(game, iso);
      const file = join(root, "Test.pnach");
      writeFileSync(file, "[Camera]\npatch=1,EE,00000020,word,00000000\n");
      try {
        await drop(file, game);
        const box = (text: string) =>
          [
            ...container.querySelectorAll<HTMLLabelElement>(
              ".native-patches label",
            ),
          ].find((label) => label.textContent === text)?.control as
            HTMLInputElement | undefined;
        expect(box("Camera")?.checked).toBe(true);
        expect(container.querySelector(".patch-scope .note")).toBeNull();
        expect(box("High-Res Mode")?.checked).toBe(true);
        expect(box("Widescreen 16:9")?.checked).toBe(true);
        await act(async () => box("High-Res Mode")!.click());
        await act(async () => box("Use only my patch files")!.click());
        expect(box("High-Res Mode")).toBeUndefined();
        expect(container.querySelector(".patch-scope .note")).toBeNull();
        expect(box("Camera")?.checked).toBe(true);
        await act(async () => box("Use only my patch files")!.click());
        expect(box("High-Res Mode")?.checked).toBe(false);
      } finally {
        unlinkSync(file);
      }
    });

    it("returns from Installed games with the pending texture pack intact", async () => {
      await drop(pack);
      const open = container.querySelector<HTMLButtonElement>(
        ".opening-heading button",
      )!;
      expect(open.textContent).toBe("View installed games");
      open.focus();
      await click("View installed games");
      const back = container.querySelector<HTMLButtonElement>(
        '.game-data [aria-label="Back to builder"]',
      )!;
      expect(back.textContent).toBe("Installed games");
      await act(async () => back.click());
      expect(document.activeElement).toBe(open);
      expect(container.querySelector(".game-data")).toBeNull();
      expect(container.textContent).toContain("HD texture pack · SLUS-25012");
      await drop(game);
      expectApplied();
    });

    it("accepts a game and patch together on the game drop zone", async () => {
      await drop(game, patch);
      expect(shell.identified).toEqual([game]);
      expect(shell.files).toEqual([patch]);
    });

    const applied = () =>
      container.querySelector(".texture-pack summary [role=status]")
        ?.textContent;
    const expectApplied = () => {
      expect(container.querySelector(".error")?.textContent).toBeUndefined();
      expect(applied()).toBe("SLUS-25012");
      expect(container.querySelector(".traveling")?.textContent).not.toContain(
        "SLUS-25012",
      );
    };

    it.each(["together", "before", "after"])(
      "recognizes a renamed PS2 BIOS dropped %s with the disc and pack",
      async (order) => {
        const bios = join(root, "Personal.rom");
        const image = Buffer.alloc(4194304);
        image.write("RESET", 256);
        image[268] = 16;
        image.write("ROMVER", 272);
        image[284] = 14;
        image.write("0100AC20000101", 16);
        writeFileSync(bios, image);
        try {
          if (order === "before") {
            await drop(bios);
            expect(shell.identified).toEqual([]);
            expect(container.textContent).toContain("BIOS · Personal.rom");
          }
          if (order === "together") await drop(bios, pack, game, patch);
          else await drop(game, pack, patch);
          if (order === "after") await drop(bios);
          expect(shell.identified).toEqual([game]);
          expect(shell.files).toEqual([patch]);
          expectApplied();
          expect(
            container.querySelector(".firmware-picker")?.textContent,
          ).toContain("Personal.rom");
          expect(container.textContent).toContain(
            "PlayStation 2 has the BIOS it needs.",
          );
          expect(container.textContent).not.toContain(
            "BIOS file is recommended",
          );
        } finally {
          unlinkSync(bios);
        }
      },
    );

    it("keeps the Android conversion warning when a desktop pack is added", async () => {
      const mobile = join(root, "Android.tar.zst");
      // One synthetic 4×4 KTX texture in a zstd-compressed tar.
      writeFileSync(
        mobile,
        Buffer.from(
          "KLUv/QRYpQQAwoYZJZArwwF4ZmZGf9pM4vNZ7Sa84Ngib4rmCi1CiGSghKWNURURIim/9+91OJuf8P/QFwR/yTxQAPBEhmigaaUGY4Ehv5ijVCjNkupUkqwqBUlucQ9E25LkwXIwamqC4iQt0iwGmbQrEgCoBXCDcwcbYAFwd4cR5AWsDQAKEEwAgAxOuB8kDzXCz2IAHCuXCaDgCVNl71E=",
          "base64",
        ),
      );
      try {
        await drop(mobile);
        await drop(game);
        expect(applied()).toBe("Android.tar.zst");
        const warning = () =>
          container.querySelector<HTMLButtonElement>(
            'button[aria-label="Texture pack conversion"]',
          );
        expect(warning()).not.toBeNull();
        await act(async () => warning()!.focus());
        expect(document.querySelector("[role=tooltip]")?.textContent).toContain(
          "DDS or PNG",
        );
        expect(document.querySelector("[role=tooltip]")?.textContent).toContain(
          "Some details may be lost",
        );
        expect(
          container.querySelector<HTMLDetailsElement>(".texture-pack")?.open,
        ).toBe(false);
        await drop(pack);
        expect(applied()).toBe("2 added");
        expect(warning()).not.toBeNull();
        await click("Remove pack");
        expectApplied();
        expect(warning()).toBeNull();
      } finally {
        unlinkSync(mobile);
      }
    });

    it.each(["pack", "game"])(
      "keeps the patch with the game when the %s comes first",
      async (first) => {
        await drop(
          ...(first === "game" ? [game, pack, patch] : [pack, patch, game]),
        );
        expect(shell.identified).toEqual([game]);
        expect(shell.files).toEqual([patch]);
        expectApplied();
      },
    );

    it("accepts a separate pack while still looking up the game", async () => {
      let finish!: () => void;
      shell.lookup = new Promise<void>((resolve) => {
        finish = resolve;
      });
      await drop(game);
      expect(container.querySelector("progress")).not.toBeNull();
      await drop(pack);
      await act(async () => finish());
      await settle();
      expectApplied();
    });

    it("waits for the game when the pack arrives alone", async () => {
      await drop(pack);
      expect(shell.identified).toEqual([]);
      expect(container.textContent).toContain(
        "Choose the game to apply this pack.",
      );
      expect(container.textContent).toContain("SLUS-25012");
      shell.pick = [game];
      await click("Choose a file");
      expectApplied();
    });

    it("forgets a removed pack and accepts one anywhere on Details", async () => {
      await drop(pack);
      await click("Remove pack");
      await drop(game);
      expect(applied()).toBe("");
      expect(container.querySelector(".texture-pack details")).toBeNull();
      await drop(pack);
      expectApplied();
      const section =
        container.querySelector<HTMLDetailsElement>(".texture-pack")!;
      expect(section.open).toBe(false);
      expect(
        section.nextElementSibling?.querySelector("summary")?.textContent,
      ).toBe("More details");
      await act(async () => section.querySelector("summary")!.click());
      const advanced = section.querySelector("details")!;
      expect(advanced.open).toBe(false);
      expect(advanced.querySelector("summary")?.textContent).toBe("Advanced");
      expect(advanced.textContent).toContain("When to load images");
      await click("Remove pack");
      expect(applied()).toBe("");
      expect(section.querySelector("details")).toBeNull();
    });

    it("explains an unrecognized drop on Details and keeps the applied pack", async () => {
      await drop(game, pack);
      expectApplied();
      await drop(patch);
      expect(container.querySelector(".error")?.textContent).toContain(
        "Add files",
      );
      expect(applied()).toBe("SLUS-25012");
      expect(shell.files).toEqual([]);
      await drop(pack);
      expectApplied();
    });

    it("refuses an unrelated Android archive without losing the game or pack", async () => {
      const archive = join(root, "Photos.tar.zst");
      writeFileSync(archive, "unrelated");
      try {
        await drop(archive);
        expect(shell.identified).toEqual([]);
        expect(container.querySelector(".error")?.textContent).toContain(
          "HD textures",
        );
        await drop(game, pack);
        expectApplied();
        await drop(archive);
        expect(container.querySelector(".error")?.textContent).toContain(
          "HD textures",
        );
        expect(applied()).toBe("SLUS-25012");
        expect(shell.identified).toEqual([game]);
        expect(shell.files).toEqual([]);
      } finally {
        unlinkSync(archive);
      }
    });

    it("offers BC7 conversion on drop and lets the author undo or replace it", async () => {
      const file = join(pack, "abcd-00001234.dds");
      const dds = Buffer.alloc(164);
      dds.write("DDS ");
      dds.write("DX10", 84);
      for (const [offset, field] of [
        [4, 124],
        [8, 0x81007],
        [12, 4],
        [16, 4],
        [20, 16],
        [76, 32],
        [80, 4],
        [128, 98],
        [132, 3],
        [140, 1],
      ])
        dds.writeUInt32LE(field, offset);
      writeFileSync(file, dds);
      try {
        await drop(pack, game);
        expectApplied();
        const notice = () =>
          container.querySelector(".texture-compatibility")?.textContent;
        expect(notice()).toContain("Some computers can’t display this pack.");
        const info = container.querySelector<HTMLButtonElement>(
          '[aria-label="About texture compatibility"]',
        )!;
        act(() => info.focus());
        expect(document.querySelector("[role=tooltip]")?.textContent).toContain(
          "BC3",
        );
        await click("Convert for wider compatibility");
        expect(notice()).toContain("will be converted when you export");
        await click("Undo");
        expect(notice()).toContain("Convert for wider compatibility");
        await click("Convert for wider compatibility");
        await click("Remove pack");
        expect(notice()).toBeUndefined();
        await drop(pack);
        expect(notice()).toContain("Convert for wider compatibility");
      } finally {
        unlinkSync(file);
      }
      await drop(pack);
      expectApplied();
      expect(container.querySelector(".texture-compatibility")).toBeNull();
    });

    it("applies the pack from Add files and keeps the other files", async () => {
      await drop(game);
      shell.pick = [patch, pack];
      await click("Add files…");
      expectApplied();
      expect(shell.files).toEqual([patch]);
    });

    it("checks a waiting pack against the disc before applying it", async () => {
      writeFileSync(game, "BOOT2 = cdrom0:\\SLUS_250.13;1");
      await drop(pack);
      await drop(game);
      expect(container.querySelector(".error")?.textContent).toContain(
        "SLUS-25013",
      );
      expect(applied()).toBe("");
    });

    it("keeps the imported settings and manual choices when removing a project pack", async () => {
      const imported = {
        adapter: "pcsx2",
        values: { "EmuCore/GS/upscale_multiplier": "4" },
      };
      const { title, system } = cliResult<{ title: string; system: string }>(
        "inspect",
        { rom: game, online: false, cache: shell.cache },
      );
      shell.project = {
        rom: game,
        title,
        system,
        target: "macos",
        enhancements: {
          texturePack: pack,
          choices: { resolution: "3", textureLoading: "false" },
          imported,
        },
      };
      await click("Open project");
      expectApplied();
      await click("Remove pack");
      expect(applied()).toBe("");
      expect(shell.reviews.at(-1)).toEqual({
        choices: { resolution: "3" },
        imported,
      });
    });
  });
});
