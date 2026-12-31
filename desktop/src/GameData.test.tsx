import { act, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as bridge from "./bridge";

/** The answers we give in place of the engine, and the calls we receive. */
const engine = vi.hoisted(() => ({
  drop: undefined as ((files: string[]) => void) | undefined,
  games: [] as bridge.InstalledGame[],
  backups: [] as bridge.BackupGame[],
  check: { kind: "sameGame" } as bridge.DataCheck,
  bulk: { imported: [], notHere: [], refused: [] } as bridge.BulkImport,
  coreUpdate: "updated" as bridge.CoreUpdate,
  calls: [] as unknown[][],
}));

vi.mock("./bridge", async (importOriginal) => {
  const actual = await importOriginal<typeof bridge>();
  const called =
    <T,>(name: string, answer: (...args: never[]) => T) =>
    (...args: unknown[]) => {
      engine.calls.push([name, ...args]);
      return Promise.resolve(answer(...(args as never[])));
    };
  return {
    ...actual,
    native: true,
    onAboutRequested: async () => () => {},
    onNativeDrop: async (cb: (files: string[]) => void) => {
      engine.drop = cb;
      return () => {
        engine.drop = undefined;
      };
    },
    importSettings: called("importSettings", () => ({
      applied: [
        {
          group: "picture",
          key: "upscale_multiplier",
          label: "Resolution",
          value: "4×",
          choice: "4",
          control: "resolution",
          overrides: true,
        },
      ],
      imported: { adapter: "pcsx2", values: { upscale_multiplier: "4" } },
      global: false,
      origin: "selected",
    })),
    games: called("games", () => engine.games),
    readImage: (path: string) => Promise.resolve({ path, url: `blob:${path}` }),
    pickDataSave: called("pickDataSave", () => "/backups/out.zip"),
    pickDataOpen: called("pickDataOpen", () => "/backups/in.zip"),
    exportGameData: called("exportGameData", (identities: string[] | null) =>
      identities === null
        ? engine.games
        : engine.games.filter((game) => identities.includes(game.identity)),
    ),
    openGameData: called("openGameData", () => engine.backups),
    checkGameData: called("checkGameData", () => engine.check),
    importGameData: called("importGameData", () => undefined),
    importAllGameData: called("importAllGameData", () => engine.bulk),
    removeGameData: called("removeGameData", () => undefined),
    resetGameData: called("resetGameData", () => undefined),
    uninstallGame: called("uninstallGame", () => undefined),
    gameSettings: called("gameSettings", () => ({
      revision: "start",
      target: "windows",
      choices: { resolution: "6" },
      defaults: { resolution: "4" },
      options: {
        controls: [
          {
            key: "resolution",
            group: "picture",
            label: "Resolution",
            default: "1",
            help: "",
            choices: [
              ["1", "1×"],
              ["4", "4×"],
              ["6", "6×"],
            ],
          },
        ],
        quality: ["Original", "High", "Ultra"].map((name, index) => ({
          name,
          description: "",
          choices: { resolution: ["1", "4", "6"][index] },
        })),
        settingsImport: "pcsx2",
      },
    })),
    saveGameSettings: called("saveGameSettings", () => undefined),
    playGame: called("playGame", () => undefined),
    beginCoreUpdates: called("beginCoreUpdates", () => ({
      rid: 7,
      close: called("endCoreUpdates", () => undefined),
    })),
    updateCore: called("updateCore", () => engine.coreUpdate),
    updateEngine: called("updateEngine", () => undefined),
  };
});

import { AppHeader } from "./AppHeader";
import { GameData } from "./GameData";
import { RunningSettings } from "./InstalledSettings";
import { gameSettings } from "./bridge";
import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<typeof import("@tauri-apps/api/core")>()),
  invoke: vi.fn(),
}));

(
  globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

function game(
  identity: string,
  title: string,
  more: Partial<bridge.InstalledGame> = {},
): bridge.InstalledGame {
  return {
    identity,
    title,
    system: "megadrive",
    console: "Mega Drive / Genesis",
    content: title,
    app: `/Applications/${title}.app`,
    madeWith: "0.3.0",
    playerFiles: [],
    icon: null,
    appPresent: true,
    running: false,
    fileName: `${title} data.zip`,
    data: `/data/${identity}`,
    ...more,
  };
}
const SONIC = game("aaaa", "Sonic 3", { icon: "/data/aaaa/game-icon.png" });
const KNUCKLES = game("bbbb", "Knuckles", { appPresent: false });
const GOLD = game("cccc", "Pokemon Gold", { running: true });
const backup = (from: bridge.InstalledGame, here: boolean) => ({
  ...from,
  here,
});

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  engine.games = [KNUCKLES, GOLD, SONIC];
  engine.backups = [];
  engine.check = { kind: "sameGame" };
  engine.bulk = { imported: [], notHere: [], refused: [] };
  engine.coreUpdate = "updated";
  engine.calls = [];
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

async function shown() {
  await act(async () => root.render(<GameData onBack={() => {}} />));
}
function button(name: string): HTMLButtonElement {
  const found = [...document.querySelectorAll("button")].find(
    (element) => element.textContent === name,
  );
  if (!found) throw new Error(`no button ${name}`);
  return found;
}
/** The button that shows only an icon, by the words it has for a screen
 * reader. */
function labelled(name: string): HTMLButtonElement {
  const found = document.querySelector<HTMLButtonElement>(
    `button[aria-label="${name}"]`,
  );
  if (!found) throw new Error(`no button labelled ${name}`);
  return found;
}
/** The labels of the buttons in the row of `title`. */
function actions(title: string): string[] {
  const row = [...container.querySelectorAll("tbody tr")].find((element) =>
    element.textContent?.includes(title),
  )!;
  return [...row.querySelectorAll(".game-data-row-actions button")].map(
    (element) => element.getAttribute("aria-label") ?? "",
  );
}
async function click(element: HTMLElement) {
  await act(async () => element.click());
}
/** The entry `label` in the menu `menu`, once we have opened the menu. */
async function menuItem(
  menu: string,
  label: string,
): Promise<HTMLButtonElement> {
  await click(labelled(menu));
  const item = [
    ...document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'),
  ].find(
    (element) =>
      element.querySelector(".action-menu-label")?.textContent === label,
  );
  if (!item) throw new Error(`no entry ${label} in ${menu}`);
  return item;
}
function rows(): string[][] {
  return [...container.querySelectorAll("tbody tr")].map((row) =>
    [...row.querySelectorAll("td")].map((cell) => cell.textContent ?? ""),
  );
}
const asked = (name: string) =>
  engine.calls.filter((call) => call[0] === name).map((call) => call.slice(1));
const popUp = () =>
  document.querySelector<HTMLElement>(".pop-up")?.textContent ?? "";

describe("the Installed games section", () => {
  it("lists each game with the path of its app, its console and app, offers Remove for a game whose app is gone, and Play, Reset, Uninstall and the updates for one that is there", async () => {
    await shown();
    expect(rows()).toEqual([
      [
        "",
        "Knuckles/Applications/Knuckles.app",
        "Mega Drive / Genesis",
        "Not found",
        "",
      ],
      [
        "",
        "Pokemon Gold/Applications/Pokemon Gold.app",
        "Mega Drive / Genesis",
        "Running",
        "",
      ],
      [
        "",
        "Sonic 3/Applications/Sonic 3.app",
        "Mega Drive / Genesis",
        "Found",
        "",
      ],
    ]);
    expect(actions("Knuckles")).toEqual(["Remove the data of Knuckles"]);
    expect(actions("Sonic 3")).toEqual([
      "Play Sonic 3",
      "Uninstall Sonic 3",
      "More actions for Sonic 3",
    ]);
    expect(
      (await menuItem("More actions for Pokemon Gold", "Reset data")).disabled,
    ).toBe(true);
    expect(labelled("Uninstall Pokemon Gold").disabled).toBe(true);
    const icon = container.querySelector<HTMLImageElement>("tbody img");
    expect(icon?.getAttribute("src")).toBe("blob:/data/aaaa/game-icon.png");
  });

  it("reviews a dropped settings file before applying it to the editor draft", async () => {
    const settings = await gameSettings(SONIC.identity);
    const send = vi.mocked(invoke);
    send.mockResolvedValueOnce({ game: SONIC, settings });
    await act(async () => root.render(<RunningSettings />));
    await act(async () => engine.drop!(["/local/game.ini"]));
    expect(asked("importSettings").at(-1)?.[0]).toMatchObject({
      source: { kind: "file", path: "/local/game.ini" },
    });
    expect(button("Ultra").getAttribute("aria-pressed")).toBe("true");
    await click(button("Apply settings"));
    expect(button("High").getAttribute("aria-pressed")).toBe("true");
    expect(send.mock.calls.some(([cmd]) => cmd === "editor_reply")).toBe(false);
  });

  it("reviews and applies the same packaged defaults from the paused game", async () => {
    const settings = await gameSettings(SONIC.identity);
    const send = vi.mocked(invoke);
    send.mockResolvedValueOnce({ game: SONIC, settings });
    await act(async () => root.render(<RunningSettings />));
    expect(button("Ultra").getAttribute("aria-pressed")).toBe("true");
    await click(button("Restore defaults"));
    expect(button("High").getAttribute("aria-pressed")).toBe("true");
    expect(send).toHaveBeenCalledTimes(1);
    send.mockResolvedValueOnce(undefined);
    await click(button("Apply"));
    expect(send).toHaveBeenLastCalledWith("editor_reply", {
      choices: { resolution: "4" },
    });
    expect(asked("saveGameSettings")).toEqual([]);
  });

  it("edits a game from its own row and discards cancelled changes", async () => {
    engine.games = [
      { ...SONIC, editable: true },
      { ...GOLD, editable: true },
    ];
    await shown();
    expect(labelled("Edit settings for Pokemon Gold").disabled).toBe(true);
    await click(labelled("Edit settings for Sonic 3"));
    expect(button("Ultra").getAttribute("aria-pressed")).toBe("true");
    await click(button("Original"));
    await click(button("Cancel"));
    expect(engine.calls.some(([name]) => name === "saveGameSettings")).toBe(
      false,
    );
    await click(labelled("Edit settings for Sonic 3"));
    await click(button("Restore defaults"));
    expect(button("High").getAttribute("aria-pressed")).toBe("true");
    await click(button("Apply"));
    expect(engine.calls).toContainEqual([
      "saveGameSettings",
      "aaaa",
      "start",
      { resolution: "4" },
    ]);
    expect(
      container.querySelector<HTMLInputElement>(
        'input[aria-label="Choose Sonic 3"]',
      )?.checked,
    ).toBe(false);
  });

  it("opens a game with Play, also one that is running, which comes to the front", async () => {
    await shown();
    expect(labelled("Play Pokemon Gold").disabled).toBe(false);
    await click(labelled("Play Sonic 3"));
    expect(asked("playGame")).toEqual([["aaaa"]]);
  });

  it("says there are no games when there are none", async () => {
    engine.games = [];
    await shown();
    expect(container.textContent).toContain("No games on this computer yet.");
    expect(button("Export all").disabled).toBe(true);
  });

  it("exports the chosen games, or every game, to the zip picked", async () => {
    await shown();
    expect(button("Export chosen").disabled).toBe(true);
    await click(
      container.querySelector<HTMLInputElement>(
        '[aria-label="Choose Sonic 3"]',
      )!,
    );
    await click(button("Export chosen"));
    expect(asked("pickDataSave")).toEqual([["Sonic 3 data.zip"]]);
    expect(asked("exportGameData")).toEqual([[["aaaa"], "/backups/out.zip"]]);
    expect(container.textContent).toContain("Exported the data of 1 game.");

    await click(button("Export all"));
    expect(asked("exportGameData")[1]).toEqual([null, "/backups/out.zip"]);
    expect(container.textContent).toContain("Exported the data of 3 games.");
  });

  it("imports a backup of the same game into it after asking", async () => {
    engine.backups = [backup(SONIC, true)];
    await shown();
    await click(button("Import"));
    expect(document.querySelector("select")?.value).toBe("aaaa");
    expect(asked("checkGameData")).toEqual([["/backups/in.zip", 0, "aaaa"]]);
    expect(popUp()).toContain(
      "Importing this data will permanently replace the saves, states and settings of “Sonic 3”.",
    );
    expect(popUp()).not.toContain("This data is from");
    await click(button("Yes, import and replace my data"));
    expect(asked("importGameData")).toEqual([["/backups/in.zip", 0, "aaaa"]]);
    expect(container.textContent).toContain(
      "Imported the data into “Sonic 3”.",
    );
  });

  it("names the backup's game when the game picked is another", async () => {
    const other = game("dddd", "Sonic 3 (patched)");
    engine.backups = [backup(other, false)];
    engine.check = { kind: "otherGame", detail: other };
    await shown();
    await click(button("Import"));
    expect(button("Yes, import and replace my data").disabled).toBe(true);
    const select = document.querySelector("select")!;
    await act(async () => {
      select.value = "aaaa";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(popUp()).toContain("This data is from “Sonic 3 (patched)”.");
    await click(button("Yes, import and replace my data"));
    expect(asked("importGameData")).toEqual([["/backups/in.zip", 0, "aaaa"]]);
  });

  it("shows why a backup is refused and does not import it", async () => {
    engine.backups = [backup(SONIC, true)];
    engine.check = {
      kind: "refused",
      detail: "“Sonic 3” is open. Quit it, then try again.",
    };
    await shown();
    await click(button("Import"));
    expect(popUp()).toContain("“Sonic 3” is open. Quit it, then try again.");
    expect(button("Yes, import and replace my data").disabled).toBe(true);
    await click(button("No, keep my existing data"));
    expect(document.querySelector(".pop-up")).toBeNull();
    expect(asked("importGameData")).toEqual([]);
  });

  it("imports a bulk backup into the games here and says which are not", async () => {
    const elsewhere = game("eeee", "Streets of Rage");
    engine.backups = [backup(SONIC, true), backup(elsewhere, false)];
    engine.bulk = {
      imported: [SONIC],
      notHere: [elsewhere],
      refused: [{ game: GOLD, reason: "“Pokemon Gold” is open." }],
    };
    await shown();
    await click(button("Import"));
    expect(popUp()).toContain(
      "Importing this data will permanently replace the saves, states and settings ofSonic 3",
    );
    expect(popUp()).toContain("Not on this computerStreets of Rage");
    await click(button("Yes, import and replace my data"));
    expect(asked("importAllGameData")).toEqual([["/backups/in.zip"]]);
    const said = container.querySelector(".game-data-said")?.textContent;
    expect(said).toBe(
      "Imported the data of 1 game.\nNot on this computer: Streets of Rage.\n“Pokemon Gold”: “Pokemon Gold” is open.",
    );
  });

  it("removes a game whose app is gone only once confirmed", async () => {
    await shown();
    await click(labelled("Remove the data of Knuckles"));
    expect(popUp()).toContain("Remove “Knuckles”?");
    await click(button("No, keep its data"));
    expect(asked("removeGameData")).toEqual([]);
    await click(labelled("Remove the data of Knuckles"));
    await click(button("Yes, remove"));
    expect(asked("removeGameData")).toEqual([["bbbb"]]);
    expect(container.textContent).toContain("Removed “Knuckles”.");
  });

  it("resets a game's data only once confirmed", async () => {
    await shown();
    await click(await menuItem("More actions for Sonic 3", "Reset data"));
    expect(popUp()).toContain("Reset the data of “Sonic 3”?");
    await click(button("No, keep my data"));
    expect(asked("resetGameData")).toEqual([]);
    await click(await menuItem("More actions for Sonic 3", "Reset data"));
    await click(button("Yes, reset"));
    expect(asked("resetGameData")).toEqual([["aaaa"]]);
    expect(container.textContent).toContain("Reset the data of “Sonic 3”.");
  });

  it("updates a game's core only once the player accepts that save states might not load", async () => {
    await shown();
    await click(await menuItem("More actions for Sonic 3", "Update core"));
    expect(popUp()).toContain("Update the core of “Sonic 3”?");
    expect(popUp()).toContain(
      "Save states made with the current core might not load with the new one.",
    );
    await click(button("Cancel"));
    expect(asked("updateCore")).toEqual([]);
    await click(await menuItem("More actions for Sonic 3", "Update core"));
    await click(button("Update core"));
    expect(asked("updateCore")).toEqual([["aaaa"]]);
    expect(container.textContent).toContain("Updated the core of “Sonic 3”.");
    engine.coreUpdate = "current";
    await click(await menuItem("More actions for Sonic 3", "Update core"));
    await click(button("Update core"));
    expect(container.textContent).toContain(
      "“Sonic 3” already has the newest core.",
    );
  });

  it("builds a game again with the builder's engine", async () => {
    await shown();
    await click(await menuItem("More actions for Sonic 3", "Update engine"));
    expect(asked("updateEngine")).toEqual([["aaaa"]]);
    expect(container.textContent).toContain("Updated the engine of “Sonic 3”.");
  });

  it.each(["engines", "cores"] as const)(
    "blocks the builder and reports progress while updating all %s",
    async (kind) => {
      const api = await import("./bridge");
      const finish: Array<() => void> = [];
      const pending = () =>
        new Promise<never>((_, reject) => {
          finish.push(() => reject(new Error("Update failed")));
        });
      const update = vi.spyOn(
        api,
        kind === "cores" ? "updateCore" : "updateEngine",
      );
      update.mockImplementationOnce(pending).mockImplementationOnce(pending);
      try {
        engine.games.push(game("dddd", "Another game"));
        await shown();
        await click(await menuItem("Update every game", `Update all ${kind}`));
        if (kind === "cores") await click(button("Update all cores"));
        const dialog = () =>
          document.querySelector<HTMLDialogElement>("dialog[open]");
        expect(
          dialog(),
          "the update should open a modal dialog",
        ).not.toBeNull();
        expect(dialog()?.textContent).toContain(`Updating ${kind}`);
        expect(dialog()?.textContent).toContain("Sonic 3");
        const bar = () => dialog()!.querySelector("progress")!;
        expect(bar().max).toBe(2);
        expect(bar().value).toBe(0);
        const cancel = new Event("cancel", { cancelable: true });
        dialog()!.dispatchEvent(cancel);
        expect(cancel.defaultPrevented).toBe(true);
        await act(async () => finish.shift()!());
        expect(dialog()?.textContent).toContain("Another game");
        expect(bar().value).toBe(1);
        await act(async () => finish.shift()!());
        expect(dialog()).toBeNull();
        expect(container.textContent).toContain("“Sonic 3”: Update failed");
        expect(container.textContent).toContain(
          "“Another game”: Update failed",
        );
        expect(update.mock.calls).toEqual(
          kind === "cores"
            ? [
                ["aaaa", 7],
                ["dddd", 7],
              ]
            : [["aaaa"], ["dddd"]],
        );
        if (kind === "cores") expect(asked("endCoreUpdates")).toEqual([[]]);
      } finally {
        update.mockRestore();
      }
    },
  );

  it("shares one core check across the batch and closes it afterwards", async () => {
    engine.games.push(game("dddd", "Another game"));
    await shown();
    await click(await menuItem("Update every game", "Update all cores"));
    await click(button("Update all cores"));
    expect(asked("beginCoreUpdates")).toEqual([[]]);
    expect(asked("updateCore")).toEqual([
      ["aaaa", 7],
      ["dddd", 7],
    ]);
    expect(asked("endCoreUpdates")).toEqual([[]]);
  });

  it("can stop a batch after the current game without interrupting its update", async () => {
    const api = await import("./bridge");
    let finish!: () => void;
    const update = vi.spyOn(api, "updateEngine").mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          finish = resolve;
        }),
    );
    try {
      engine.games.push(game("dddd", "Another game"));
      await shown();
      await click(await menuItem("Update every game", "Update all engines"));
      await click(button("Stop after this game"));
      expect(document.querySelector("dialog[open]")).not.toBeNull();
      await act(async () => finish());
      expect(document.querySelector("dialog[open]")).toBeNull();
      expect(update.mock.calls).toEqual([["aaaa"]]);
      expect(container.textContent).toContain(
        "Updated the engine of “Sonic 3”.",
      );
      expect(container.textContent).toContain("Stopped");
    } finally {
      update.mockRestore();
    }
  });

  it("updates the core of every installed game that is not open, once the player accepts the warning, and says what happened to each", async () => {
    await shown();
    await click(await menuItem("Update every game", "Update all cores"));
    expect(popUp()).toContain(
      "Save states made with the current cores might not load with the new ones.",
    );
    await click(button("Cancel"));
    expect(asked("updateCore")).toEqual([]);
    await click(await menuItem("Update every game", "Update all cores"));
    await click(button("Update all cores"));
    expect(asked("updateCore")).toEqual([["aaaa"]]);
    expect(container.textContent).toContain(
      "“Pokemon Gold” is open, so we left it.",
    );
    expect(container.textContent).toContain("Updated the core of “Sonic 3”.");
  });

  it("updates the engine of every installed game that is not open", async () => {
    await shown();
    await click(await menuItem("Update every game", "Update all engines"));
    expect(asked("updateEngine")).toEqual([["aaaa"]]);
    expect(container.textContent).toContain("Updated the engine of “Sonic 3”.");
  });

  it("uninstalls a game only once confirmed, naming its app", async () => {
    await shown();
    await click(labelled("Uninstall Sonic 3"));
    expect(popUp()).toContain("Uninstall “Sonic 3”?");
    expect(popUp()).toContain("/Applications/Sonic 3.app");
    await click(button("No, keep my game"));
    expect(asked("uninstallGame")).toEqual([]);
    await click(labelled("Uninstall Sonic 3"));
    await click(button("Yes, uninstall"));
    expect(asked("uninstallGame")).toEqual([["aaaa"]]);
    expect(container.textContent).toContain("Uninstalled “Sonic 3”.");
  });

  it("opens from the header in place of the builder, and closes again", async () => {
    function Header() {
      const [gameData, setGameData] = useState(false);
      return <AppHeader gameData={gameData} setGameData={setGameData} />;
    }
    await act(async () => root.render(<Header />));
    expect(container.querySelector(".game-data")).toBeNull();
    await click(button("Installed games"));
    expect(container.querySelector(".game-data")).not.toBeNull();
    await click(button("Builder"));
    expect(container.querySelector(".game-data")).toBeNull();
  });
});
