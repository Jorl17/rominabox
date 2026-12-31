import { act } from "react";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { button, click, container, openMenu } from "./App.testing";

describe("App workflow", () => {
  beforeAll(() => {
    vi.stubGlobal("__ROMINABOX_EXPORT_TARGET__", "macos");
  });
  afterAll(() => {
    vi.unstubAllGlobals();
  });
  it("keeps the preview disabled without desktop instructions", async () => {
    await openMenu();
    await act(async () => {});
    act(() => click(button("Next")));

    expect(container.querySelector("h1")?.textContent).toBe("Export your game");
    expect(container.textContent).not.toContain(
      "Export is available in the desktop app.",
    );
    expect(container.textContent?.toLowerCase() ?? "").not.toContain("zip");
    const saveHelp = container.querySelector(
      ".destination .help-button",
    ) as HTMLButtonElement;
    act(() => click(saveHelp));
    expect(document.body.textContent?.toLowerCase() ?? "").not.toContain("zip");
    expect(button("Create app").disabled).toBe(true);
    expect(container.querySelector("#folder-install")).toBeNull();
  });

  it("only asks about installation when a cartridge needs a folder", async () => {
    await openMenu();
    await act(async () => {});
    act(() => click(button("Next")));
    const change = container.querySelector(
      ".destination.platform > button",
    ) as HTMLButtonElement;
    act(() => change.click());
    const windows = Array.from(
      container.querySelectorAll(".platform-choices label"),
    ).find((l) => l.textContent?.trim() === "Windows") as HTMLLabelElement;
    await act(async () => windows.click());
    const advanced = container.querySelector(
      ".screen-3 details.advanced",
    ) as HTMLDetailsElement;
    act(() => advanced.querySelector("summary")!.click());
    expect(advanced.textContent).toContain("Always use a Data folder");
    expect(advanced.querySelector("#folder-install")).toBeNull();
    const force = advanced.querySelector(
      "input[type=checkbox]",
    ) as HTMLInputElement;
    // Revealing the installation choice grows the disclosure while it
    // is already open. The browser has no new toggle event to scroll it.
    const reveal = vi.fn();
    const original = HTMLElement.prototype.scrollIntoView;
    HTMLElement.prototype.scrollIntoView = reveal;
    try {
      await act(async () => force.click());
      expect(
        reveal.mock.contexts.some((node) =>
          (node as HTMLElement).contains(
            advanced.querySelector("#folder-install"),
          ),
        ),
      ).toBe(true);
    } finally {
      HTMLElement.prototype.scrollIntoView = original;
    }
    const policy = advanced.querySelector(
      "#folder-install",
    ) as HTMLSelectElement;
    expect(policy.labels?.[0].textContent).toBe(
      "Install data files on first launch",
    );
    expect(Array.from(policy.options, (o) => o.textContent)).toEqual([
      "Ask once",
      "Yes",
      "No",
    ]);
    expect(policy.value).toBe("prompt");
    expect(Array.from(policy.options).map((o) => o.value)).toEqual([
      "prompt",
      "automatic",
      "off",
    ]);
    await act(async () => force.click());
    expect(advanced.querySelector("#folder-install")).toBeNull();
  });
});
