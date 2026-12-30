import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ExportProgress, ExportRequest, ExportResult } from "./bridge";

// The desktop shell, answered here: we open the project below in the builder
// and pass whatever we save to `saved`.
const shell = vi.hoisted(() => ({
  opened: null as Omit<ExportRequest, "outputDir"> | null,
  saved: [] as ExportRequest[],
  progress: (_event: ExportProgress) => {},
  exportGame: vi.fn<() => Promise<ExportResult>>(),
}));
vi.mock("./bridge", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./bridge")>();
  return {
    ...actual,
    native: true,
    onNativeDrop: () => Promise.resolve(() => {}),
    onExportProgress: (progress: typeof shell.progress) => {
      shell.progress = progress;
      return Promise.resolve(() => {});
    },
    beforeExport: async () => ({ notice: [] }),
    exportGame: shell.exportGame,
    onAboutRequested: () => Promise.resolve(() => {}),
    defaultDestination: () => Promise.resolve("/Games"),
    exportTarget: () => Promise.resolve("macos"),
    assessFirmware: () =>
      Promise.resolve({ canContinue: true, notices: [], files: [] }),
    travelingFiles: (path: string) =>
      Promise.resolve({ entry: path, files: [] }),
    readImage: (path: string) => Promise.resolve({ path, url: `blob:${path}` }),
    pickProjectOpen: () => Promise.resolve("/Projects/Every Setting.rominabox"),
    openProject: () =>
      Promise.resolve({ settings: shell.opened, extractionDir: "/opened" }),
    pickProjectSave: () => Promise.resolve("/Projects/Again.rominabox"),
    saveProject: (archivePath: string, settings: ExportRequest) => {
      shell.saved.push(settings);
      return Promise.resolve({ archivePath, archiveBytes: 1 });
    },
  };
});
import { App } from "./App";
(
  globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

/** Every setting a project keeps, none of them the builder's default. */
const everySetting = {
  rom: "/opened/content/Game.md",
  files: { leftOut: [], added: ["/opened/content/Manual.txt"] },
  title: "Every Setting",
  system: "megadrive",
  icon: "/opened/assets/icon.png",
  background: "/opened/assets/background.png",
  tintBackground: true,
  showMenu: true,
  startAtMenu: true,
  theme: "disc",
  palette: "amber",
  menuSounds: "bell",
  controls: { bindings: { a: { label: "Jump", key: "space" } } },
  hotkeys: {
    menu: ["key:f1", "pad:home"],
    confirm: ["key:enter"],
    back: ["key:backspace", "pad:b"],
    "previous-page": ["key:pageup"],
    "next-page": ["pad:r"],
    "quick-save": ["key:f5", "pad:r2"],
    "quick-load": ["key:f8"],
    "previous-slot": [],
    "next-slot": ["key:f12"],
    "previous-shader": ["key:f9"],
    "next-shader": ["key:f10"],
    "fast-forward": ["key:tab"],
    fullscreen: ["key:f11"],
  },
  firmware: ["/opened/firmware/bios.bin"],
  splash: false,
  includeAchievements: false,
  advancedEmulatorAccess: true,
  keepPlayingInBackground: true,
  fastForward: true,
  fastForwardSpeed: 4,
  video: true,
  gameData: false,
  brightness: 1.2,
  contrast: 0.9,
  fastForwardHold: false,
  autosaveOnQuit: true,
  everyPadIsPlayerOne: false,
  menuEntries: ["controls"],
  shaders: {
    bundled: ["scanlines", "phosphor"],
    custom: [{ name: "Mine", path: "/opened/shaders/mine.glsl" }],
    initial: "phosphor",
  },
  target: "windows",
  intelMacs: true,
} as Omit<ExportRequest, "outputDir">;

let cleanup = () => {};
afterEach(() => {
  cleanup();
  shell.saved.length = 0;
});

async function settle() {
  await act(async () => {
    for (let turn = 0; turn < 20; turn += 1) await Promise.resolve();
  });
}

function pressButton(container: HTMLElement, words: string) {
  const button = [...container.querySelectorAll("button")].find(
    (each) =>
      each.textContent?.trim() === words ||
      each.getAttribute("aria-label") === words,
  );
  if (!button) throw new Error(`No ${words} button`);
  act(() => button.click());
}

async function openAtExport(opened: Omit<ExportRequest, "outputDir">) {
  shell.opened = opened;
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  cleanup = () => {
    act(() => root.unmount());
    container.remove();
  };
  act(() => root.render(<App />));
  await settle();
  pressButton(container, "Open project");
  await settle();
  pressButton(container, "Export");
  await settle();
  return container;
}

async function reopenAndSave(opened: Omit<ExportRequest, "outputDir">) {
  const container = await openAtExport(opened);
  pressButton(container, "Save project");
  await settle();
  expect(shell.saved).toHaveLength(1);
  const { outputDir, ...saved } = shell.saved[0];
  void outputDir;
  return saved;
}

describe("a project in the builder", () => {
  it("removes the core notice and backdrop before the rest of the export", async () => {
    const container = await openAtExport({ ...everySetting, target: "macos" });
    let finish!: (result: ExportResult) => void;
    shell.exportGame.mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    pressButton(container, "Create app");
    await settle();
    const fetching: ExportProgress = {
      stage: "validate",
      fraction: 0.01,
      message: "Downloading 2 cores",
      cores: { kind: "fetching", downloading: 2, updating: 0 },
    };
    act(() => shell.progress(fetching));
    expect(container.querySelector(".pop-up-layer")?.textContent).toBe(
      "Downloading 2 cores",
    );
    act(() =>
      shell.progress({
        stage: "validate",
        fraction: 0.02,
        message: "Checking export inputs",
      }),
    );
    expect(container.querySelector(".export-progress")?.textContent).toContain(
      "Checking export inputs",
    );
    expect(container.querySelector(".pop-up-layer")).toBeNull();
    expect(container.textContent).not.toContain("Downloading 2 cores");
    act(() =>
      shell.progress({
        stage: "stage",
        fraction: 0.1,
        message: "Copying the game runtime",
      }),
    );
    expect(container.querySelector("progress")?.value).toBe(0.1);
    await act(async () =>
      finish({
        appPath: "/Games/Example.app",
        contentBytes: 1,
        runtimeBytes: 2,
        installedBytes: 3,
      }),
    );
    act(() => shell.progress(fetching));
    expect(container.querySelector(".pop-up-layer")).toBeNull();
  });

  it("saves again with every setting it was opened with", async () => {
    expect(await reopenAndSave(everySetting)).toEqual({
      ...everySetting,
      bothPlatforms: false,
    });
  });

  it("keeps explicit game and folder choices", async () => {
    const configured = {
      ...everySetting,
      bothPlatforms: false,
      enhancements: { choices: { reduceFlicker: "enabled" } },
      windowsContent: {
        layout: "folder" as const,
        installation: "off" as const,
      },
    };
    expect(await reopenAndSave(configured)).toEqual(configured);
  });

  it("stays a game for Mac and Windows", async () => {
    const both = { ...everySetting, target: "macos", bothPlatforms: true };
    expect(await reopenAndSave(both as typeof everySetting)).toEqual(both);
  });
});
