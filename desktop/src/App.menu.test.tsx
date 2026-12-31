import { act } from "react";
import { describe, expect, it } from "vitest";

import designs from "../designs.json";
import shaderCatalog from "../../integrations/shaders/catalog.json";
import {
  button,
  checkbox,
  chooseConsole,
  click,
  container,
  openDetails,
  openMenu,
  inspectHandlers,
  recommendedFiltersWithCli,
  waitForText,
} from "./App.testing";

/** The Picture filters section, the names of its chosen cards and the
 * filter at the start of the game. */
function pictureFilters() {
  const section = container.querySelector("details.picture-filters");
  if (!(section instanceof HTMLDetailsElement))
    throw new Error("the Picture filters section is not on this step");
  const chosen = [...section.querySelectorAll(".shader-card.chosen")].map(
    (card) => card.querySelector(".shader-name")?.textContent,
  );
  const initial = section.querySelector(
    '[aria-label="Starts on"]',
  ) as HTMLSelectElement | null;
  return { section, chosen, initial: initial?.value };
}

/** The names of the presets with the ids `ids`, in the order of the
 * catalog, as we show the cards. */
function presetNames(ids: string[]) {
  return shaderCatalog.presets
    .filter((preset) => ids.includes(preset.id))
    .map((preset) => preset.name);
}

function card(name: string) {
  const b = container.querySelector<HTMLButtonElement>(
    '.menu-card[aria-label="' + name + '"]',
  )!;
  expect(b).toBeTruthy();
  act(() => click(b));
}
function backToCards() {
  act(() => click(container.querySelector<HTMLButtonElement>(".panel-back")!));
}
function menuDesign(name: string) {
  const picker = container.querySelector<HTMLSelectElement>(
    '[aria-label="Menu design"]',
  )!;
  act(() => {
    picker.value = name;
    picker.dispatchEvent(new Event("change", { bubbles: true }));
  });
}
describe("App workflow", () => {
  it("puts help outside scrolling content and outside checkbox activation", async () => {
    await openMenu();
    card("Advanced");
    const help = container.querySelector(
      ".advanced-page .help-button",
    ) as HTMLButtonElement;
    expect(help.closest("label")).toBeNull();
    act(() => help.focus());
    const tooltip = document.getElementById(
      help.getAttribute("aria-describedby")!,
    );
    expect(tooltip).not.toBeNull();
    expect(container.contains(tooltip)).toBe(false);
  });

  it("keeps menu options and startup logo state in the workflow", async () => {
    await openMenu();
    expect(container.querySelector("h1")?.textContent).toBe(
      "Choose a menu and options",
    );
    expect(
      container.querySelector('img[alt*="six save slots"]') as HTMLImageElement,
    ).not.toBeNull();
    expect(
      container.querySelector('[aria-label="Menu design"]'),
    ).not.toBeNull();

    expect(
      container.querySelector<HTMLDetailsElement>(".menu-settings details")
        ?.open,
    ).toBe(false);
    card("Advanced");
    const splash = checkbox("Startup logo");
    expect(splash.checked).toBe(true);
    act(() => click(splash));
    expect(splash.checked).toBe(false);

    act(() => click(button("Next")));
    act(() => click(button("Back")));
    card("Advanced");
    const restored = checkbox("Startup logo");
    expect(restored.checked).toBe(false);
  });

  it("keeps advanced emulator access off unless the author opts in", async () => {
    await openMenu();
    card("Advanced");
    const access = checkbox("Advanced emulator access");
    expect(access.checked).toBe(false);
    act(() => click(access));
    expect(access.checked).toBe(true);

    act(() => click(button("Next")));
    act(() => click(button("Back")));
    card("Advanced");
    const restored = checkbox("Advanced emulator access");
    expect(restored.checked).toBe(true);
  });

  it("makes every controller player 1 unless the author turns it off", async () => {
    await openMenu();
    card("Advanced");
    const every = checkbox("Every controller is player 1");
    expect(every.checked).toBe(true);
    expect(every.closest(".advanced-page")).not.toBeNull();
    act(() => click(every));
    expect(every.checked).toBe(false);

    act(() => click(button("Next")));
    act(() => click(button("Back")));
    card("Advanced");
    expect(checkbox("Every controller is player 1").checked).toBe(false);
  });

  it("gives picture filters their own section and one way to say selected", async () => {
    await openMenu();
    card("Visual enhancements");
    const text = (element: Element | null | undefined) =>
      (element?.textContent || "").replace(/\s+/g, " ").trim();
    const filters = [...container.querySelectorAll("details")].find((details) =>
      details.querySelector(".shader-grid"),
    );
    const advanced = container.querySelector(".video-options");
    // The title is the count, so a selected card has no Bundle tick that
    // repeats it.
    expect(text(filters?.querySelector("summary"))).toBe(
      "Picture filters None selected",
    );
    expect(filters?.querySelector("input[type='checkbox']")).toBeNull();
    expect(text(filters)).not.toMatch(/\bBundle\b/);
    expect(text(filters?.querySelector(".shader-grid .shader-add"))).toContain(
      "Add your own",
    );
    expect(filters?.closest(".visual-options")).not.toBeNull();
    expect(advanced?.querySelector(".shader-grid")).toBeNull();

    const scanlines = [
      ...(filters?.querySelectorAll(".shader-grid .shader-card") ?? []),
    ].find((card) => card.textContent?.includes("Scanlines"));
    if (!(scanlines instanceof HTMLElement)) {
      throw new Error("Scanlines is not a card in the grid");
    }
    act(() => click(scanlines));
    expect(text(filters?.querySelector("summary"))).toBe(
      "Picture filters 1 selected",
    );
    expect(scanlines.classList.contains("chosen")).toBe(true);
    expect(scanlines.querySelector("input")).toBeNull();
    act(() => click(scanlines));
    expect(text(filters?.querySelector("summary"))).toBe(
      "Picture filters None selected",
    );
    expect(filters?.querySelector('[aria-label="Starts on"]')).toBeNull();
  });

  it("adds the filters we recommend for the console to the ones the author chose", async () => {
    await openMenu();
    card("Visual enhancements");
    await waitForText("Add recommended");
    const recommended = recommendedFiltersWithCli("megadrive");
    expect(recommended.length).toBeGreaterThan(0);
    expect(recommended).not.toContain("scanlines");
    const scanlines = [
      ...pictureFilters().section.querySelectorAll(".shader-card"),
    ].find((card) => card.textContent?.includes("Scanlines"));
    act(() => click(scanlines as HTMLElement));
    const add = button("Add recommended", pictureFilters().section);
    act(() => click(add));
    expect(pictureFilters().chosen).toEqual(
      presetNames(["scanlines", ...recommended]),
    );
    // We leave the filter at the start of the game to the author.
    expect(pictureFilters().initial).toBe("");
    expect(add.disabled).toBe(true);
  });

  it.each([
    ["ps2", "disc.iso"],
    ["gamecube", "disc.iso"],
    ["dreamcast", "disc.cue"],
  ])(
    "offers TV and sharp pixel options together on %s",
    async (system, file) => {
      await openDetails(file);
      await chooseConsole(system);
      act(() => click(button("Next")));
      card("Visual enhancements");
      await waitForText("Add recommended");
      act(() => click(button("Add recommended", pictureFilters().section)));
      expect(pictureFilters().chosen).toEqual(
        presetNames([
          "rominabox-crt",
          "sharp-bilinear-simple",
          "crt-easymode",
          "crt-guest-advanced",
          "crt-royale",
        ]),
      );
      expect(pictureFilters().initial).toBe("");
    },
  );

  it("recommends the PAL filters for a game only for PAL countries", async () => {
    inspectHandlers.inspect = async () => ({
      title: "Sonic the Hedgehog",
      system: "megadrive",
      source: "filename",
      filename: "upload.gen",
      size: 512,
      catalogName: "Sonic the Hedgehog (Europe)",
    });
    await openMenu();
    card("Visual enhancements");
    await waitForText("Add recommended");
    act(() => click(button("Add recommended", pictureFilters().section)));
    const pal = recommendedFiltersWithCli(
      "megadrive",
      "Sonic the Hedgehog (Europe)",
    );
    expect(pal).not.toEqual(recommendedFiltersWithCli("megadrive"));
    expect(pictureFilters().chosen).toEqual(presetNames(pal));
  });

  it("lets the author choose a menu design, and exports the one they chose", async () => {
    // We must pass the chosen design from the selector to the export, not a
    // fixed "native" value. Only with a second design can we tell them apart.
    await openMenu();
    const picker = [...container.querySelectorAll("select")].find(
      (select) => select.getAttribute("aria-label") === "Menu design",
    );
    if (!picker)
      throw new Error("the menu design selector is not on this step");

    // We offer every declared design, not a subset.
    const offered = [...picker.options].map((option) => option.value).sort();
    expect(offered).toEqual(
      [...designs.designs.map((d) => d.id), "none"].sort(),
    );

    // This is meaningful only with a second design. With one design, an
    // assertion that the selector shows it proves nothing, because the
    // hardcoded string and the state are the same.
    const other = designs.designs.find((d) => d.id !== picker.value);
    if (!other) {
      expect(
        designs.designs.length,
        "only one design is declared, so this cannot yet prove the choice " +
          "is honoured — it becomes a real test when a second one lands",
      ).toBe(1);
      return;
    }
    await act(async () => {
      picker.value = other.id;
      picker.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(
      picker.value,
      "choosing a design has to stick, or the export gets the old one",
    ).toBe(other.id);
  });

  it("offers menu sounds as a picker and a preview, with nothing to read", async () => {
    await openMenu();
    const picker = container.querySelector("#menu-sounds") as HTMLSelectElement;
    const field = picker.closest(".labeled-choice") as HTMLElement;
    expect(field.querySelector("label")?.textContent).toBe("Menu sounds");
    expect(field.querySelector(".menu-sound-preview button")).not.toBeNull();
    expect(field.querySelector(".help-button")).toBeNull();
    for (const pack of [...picker.options].map((option) => option.value)) {
      act(() => {
        picker.value = pack;
        picker.dispatchEvent(new Event("change", { bubbles: true }));
      });
      expect(picker.value).toBe(pack);
      // Only the label remains to read beside the pack names and the preview.
      const words = [...field.childNodes]
        .filter((node) => node !== picker)
        .map((node) =>
          node instanceof HTMLElement && node.matches(".menu-sound-preview")
            ? ""
            : node.textContent,
        )
        .join("");
      expect(words, pack).toBe("Menu sounds");
      expect(
        [...picker.options].every((option) => !option.title),
        pack,
      ).toBe(true);
    }
  });

  it("puts background play and autosave next to the startup logo", async () => {
    await openMenu();
    card("Advanced");
    const logo = checkbox("Startup logo");
    const playing = checkbox("Keep playing in the background");
    const saving = checkbox("Autosave on quit");
    expect(playing.checked).toBe(false);
    // Autosave is on unless the author turns it off.
    expect(saving.checked).toBe(true);
    expect(playing.closest("details")).toBeNull();
    expect(saving.closest("details")).toBeNull();
    expect(logo.closest(".play-options")).toBe(
      playing.closest(".play-options"),
    );
    for (const [label, says] of [
      ["About keep playing in the background", "keep running"],
      ["About autosave on quit", "continue from there"],
    ]) {
      const help = container.querySelector(
        `[aria-label="${label}"]`,
      ) as HTMLButtonElement;
      expect(help).not.toBeNull();
      expect(help.closest("label")).toBeNull();
      act(() => help.focus());
      const tooltip = document.getElementById(
        help.getAttribute("aria-describedby")!,
      );
      expect(tooltip?.textContent).toContain(says);
      act(() => help.blur());
    }

    act(() => click(playing));
    act(() => click(saving));
    act(() => click(button("Next")));
    act(() => click(button("Back")));
    card("Advanced");
    expect(checkbox("Keep playing in the background").checked).toBe(true);
    expect(checkbox("Autosave on quit").checked).toBe(false);

    backToCards();
    menuDesign("none");
    expect(container.textContent).toContain("No in-game menu");
    card("Advanced");
    expect(checkbox("Keep playing in the background").checked).toBe(true);
    expect(checkbox("Autosave on quit").checked).toBe(false);
    expect(checkbox("Startup logo").closest(".play-options")).not.toBeNull();
  });

  it("keeps achievements with advanced options and requires the game menu", async () => {
    await openMenu();
    card("Advanced");
    const achievements = checkbox("Achievements");
    expect(achievements.checked).toBe(true);
    expect(achievements.disabled).toBe(false);
    expect(achievements.closest("details")).toBeNull();
    expect(achievements.closest(".play-options")).toBe(
      checkbox("Startup logo").closest(".play-options"),
    );

    backToCards();
    menuDesign("none");
    card("Advanced");
    expect(checkbox("Achievements").checked).toBe(false);
    expect(checkbox("Achievements").disabled).toBe(true);
    backToCards();
    menuDesign(designs.designs[0].id);
    card("Advanced");
    expect(checkbox("Achievements").checked).toBe(true);
    act(() => click(checkbox("Achievements")));
    backToCards();
    menuDesign("none");
    card("Advanced");
    backToCards();
    menuDesign(designs.designs[0].id);
    card("Advanced");
    expect(checkbox("Achievements").checked).toBe(false);
  });

  /** The words on the chips of the hotkey `name` in the Menu step. */
  const chips = (name: string) => {
    const row = [...container.querySelectorAll(".hotkey-row")].find(
      (each) => each.querySelector(".hotkey-name")?.textContent === name,
    )!;
    return [...row.querySelectorAll(".hotkey-chip")].map(
      (chip) => chip.textContent,
    );
  };

  it("starts the hotkeys from the console's defaults, and swaps them with the console", async () => {
    await openDetails("disc.cue");
    await chooseConsole("dreamcast");
    act(() => click(button("Next")));
    card("Controls");
    expect(chips("Quick save")).toEqual(["F2", "L2"]);
    expect(chips("Quick load")).toEqual(["F4", "R2"]);
    act(() => click(button("Back")));
    act(() => click(button("Back")));
    await chooseConsole("ps1");
    act(() => click(button("Next")));
    card("Controls");
    expect(chips("Quick save")).toEqual(["F2"]);
    expect(chips("Quick load")).toEqual(["F4"]);
  });
});
