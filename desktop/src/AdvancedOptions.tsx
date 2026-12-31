import { StartupOptions } from "./StartupOptions";
import { GameOptions, type Options } from "./GameOptions";
import type { Draft } from "./App";

import { Checkbox } from "./Help";
import { fastForwardSpeeds, speedWords } from "./fastForward";

export function AdvancedOptions({
  settings,
  options,
  update,
}: {
  settings: Draft;
  options: Options;
  update: <K extends keyof Draft>(key: K, value: Draft[K]) => void;
}) {
  return (
    <div className="advanced-page">
      <GameOptions options={options} />
      <div className="play-options">
        <h2>Game options</h2>
        <StartupOptions
          draft={settings}
          update={update}
          startAtMenu={settings.showMenu}
        />
        <Checkbox
          label="Every controller is player 1"
          checked={settings.everyPadIsPlayerOne}
          onChange={(value) => update("everyPadIsPlayerOne", value)}
          help="Turn off for games with a second player."
        />
        <Checkbox
          label="Advanced emulator access"
          checked={settings.advancedEmulatorAccess}
          onChange={(value) => update("advancedEmulatorAccess", value)}
          help="Restore RetroArch's native menus."
        />
        <Checkbox
          label="Export and import data"
          checked={settings.showMenu && settings.gameData}
          disabled={!settings.showMenu}
          onChange={(value) => update("gameData", value)}
          help="Let the player export and import their data (saves, settings, etc.) within the game itself. If off, the ROM-in-a-Box app can always be used to do the same."
        />
        <Checkbox
          label="Fast forward"
          checked={settings.fastForward}
          onChange={(value) => update("fastForward", value)}
          help="A hotkey runs the game faster."
        />
        {settings.fastForward && (
          <div className="labeled-choice fast-forward-speed">
            <label htmlFor="fast-forward-speed">Speed</label>
            <select
              id="fast-forward-speed"
              value={String(settings.fastForwardSpeed)}
              onChange={(e) =>
                update("fastForwardSpeed", Number(e.target.value))
              }
            >
              {fastForwardSpeeds.map((speed) => (
                <option value={String(speed)} key={speed}>
                  {speedWords(speed)}
                </option>
              ))}
            </select>
          </div>
        )}
      </div>
    </div>
  );
}
