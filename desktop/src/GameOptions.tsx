import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronRight } from "lucide-react";
import * as bridge from "./bridge";
import { Checkbox, Help } from "./Help";
import "./GameOptions.css";

export const gameDefaults = {
  enhancements: { choices: {} } as bridge.Enhancements,
  windowsContent: {
    layout: "automatic",
    installation: "prompt",
  } as bridge.WindowsContent,
};

/** Leave unmodified options absent, as in projects saved before these controls. */
export function projectOptions<T extends typeof gameDefaults>({
  enhancements,
  windowsContent,
  ...other
}: T) {
  return {
    ...other,
    ...(enhancements.imported ||
    enhancements.gamePatches ||
    enhancements.texturePack ||
    Object.keys(enhancements.choices).length
      ? { enhancements }
      : {}),
    ...(windowsContent.layout !== gameDefaults.windowsContent.layout ||
    windowsContent.installation !== gameDefaults.windowsContent.installation
      ? { windowsContent }
      : {}),
  };
}

/** The author can switch platforms on the last page or reopen a project.
 * Discard stale replies, but never silently remove choices on a platform change. */
export function useGameOptions(
  consoleId: string,
  target: bridge.ExportTarget | null,
  bothPlatforms: boolean,
  intelMacs: boolean,
  rom: string,
  value: bridge.Enhancements,
  change: (next: bridge.Enhancements) => void,
  fail: (reason: unknown) => void,
) {
  const system = consoleId;
  const request = useMemo(
    () =>
      system && target
        ? { system, target, bothPlatforms, intelMacs, rom }
        : null,
    [system, target, bothPlatforms, intelMacs, rom],
  );
  const [reply, setReply] = useState<{
    query: typeof request;
    options: bridge.Available;
  } | null>(null);
  const [reviewed, setReviewed] = useState<{
    query: typeof request;
    selection: bridge.Enhancements;
    review: bridge.Review;
  } | null>(null);
  useEffect(() => {
    if (!request || !value.imported) return;
    let current = true;
    const { system, target } = request;
    bridge
      .importSettings({ system, target, rom, selection: value })
      .then((review) => {
        if (current) setReviewed({ query: request, selection: value, review });
      })
      .catch((error) => {
        if (current) fail(error);
      });
    return () => {
      current = false;
    };
  }, [request, value]);
  const review =
    reviewed?.query === request && reviewed.selection === value
      ? reviewed.review
      : null;
  const [checking, setChecking] = useState(false);
  const serial = useRef(0);
  useEffect(() => {
    let current = true;
    setChecking(false);
    if (request)
      bridge
        .enhancements(request)
        .then((options) => {
          if (current) setReply({ query: request, options });
        })
        .catch((reason) => {
          if (current && bridge.native) fail(reason);
        });
    return () => {
      current = false;
      serial.current++;
    };
  }, [request, rom]);
  const available = reply?.query === request ? reply.options : null;
  const selected = value.gamePatches;
  const patchesMatch =
    !selected ||
    (available?.gamePatches?.edition === selected.edition &&
      selected.groups.every((name) =>
        available.gamePatches?.groups.includes(name),
      ));
  const conflict =
    available &&
    (Object.keys(value.choices).some(
      (key) => !available.controls.some((c) => c.key === key),
    ) ||
      !patchesMatch ||
      Boolean(value.texturePack && !available.textures));
  async function add(path: string) {
    if (!request) return;
    const token = ++serial.current;
    setChecking(true);
    try {
      await bridge.enhancements({ ...request, pack: { rom, path } });
      if (token === serial.current) change({ ...value, texturePack: path });
    } catch (error) {
      if (token === serial.current) fail(error);
    } finally {
      if (token === serial.current) setChecking(false);
    }
  }
  function remove() {
    const choices = { ...value.choices };
    for (const option of available?.controls ?? [])
      if (option.group === "textures") delete choices[option.key];
    change({ ...value, choices, texturePack: undefined });
  }
  function clearUnsupported() {
    if (!available) return;
    const choices = Object.fromEntries(
      Object.entries(value.choices).filter(([key]) =>
        available.controls.some((c) => c.key === key),
      ),
    );
    change({
      ...value,
      choices,
      texturePack: available.textures ? value.texturePack : undefined,
      gamePatches: patchesMatch ? selected : undefined,
    });
  }
  return {
    request,
    rom,
    review,
    available,
    conflict,
    clearUnsupported,
    checking,
    add,
    remove,
    change,
    value,
    fail,
  };
}

export type Options = ReturnType<typeof useGameOptions>;

export function GameChoice({
  control,
  options,
}: {
  control: bridge.GameOption;
  options: Options;
}) {
  const { value, change } = options;
  const imported = options.review?.applied.find(
    (item) => item.control === control.key,
  );
  const id = "game-option-" + control.key;
  const matched = options.available?.matchedPatches?.[control.key];
  return (
    <div className="labeled-choice">
      <div>
        <label htmlFor={id}>{control.label}</label>{" "}
        <Help label={"About " + control.label}>
          {control.help}
          {matched !== undefined &&
            (matched
              ? " This patch is available for this edition."
              : " No matching patch was found for this edition.")}
        </Help>
      </div>
      <select
        id={id}
        disabled={
          options.checking ||
          !!imported ||
          (matched === false && !value.choices[control.key])
        }
        value={
          imported?.choice ?? value.choices[control.key] ?? control.default
        }
        onChange={(event) => {
          const choices = { ...value.choices };
          if (event.target.value === control.default)
            delete choices[control.key];
          else choices[control.key] = event.target.value;
          change({ ...value, choices });
        }}
      >
        {control.choices.map(([key, label]) => (
          <option key={key} value={key}>
            {label}
          </option>
        ))}
      </select>
    </div>
  );
}

function EditionPatches({ options }: { options: Options }) {
  const { available, change, value } = options;
  const choices = available?.gamePatches;
  if (!choices?.groups.length) return null;
  const selected = value.gamePatches?.groups ?? [];
  return (
    <details className="advanced game-options">
      <summary>
        <ChevronRight size={16} />
        Patches for this edition
      </summary>
      <p className="hint">
        Choose only the changes you want. Some alternatives, such as different
        frame rates, can’t work together.
      </p>
      {choices.groups.map((name) => {
        const imported = options.review?.applied.find(
          (item) => item.patch === name,
        );
        return (
          <Checkbox
            key={name}
            label={name}
            checked={
              imported ? imported.choice === "true" : selected.includes(name)
            }
            disabled={options.checking || !!options.conflict || !!imported}
            onChange={(on) => {
              const groups = on
                ? [...selected, name]
                : selected.filter((item) => item !== name);
              change({
                ...value,
                gamePatches: groups.length
                  ? { edition: choices.edition, groups }
                  : undefined,
              });
            }}
          />
        );
      })}
    </details>
  );
}

export function GameOptions({ options }: { options: Options }) {
  const { available } = options;
  if (!available) return null;
  const groups = [
    ["picture", "Game graphics"],
    ["compatibility", "Game compatibility"],
  ] as const;
  return (
    <>
      {groups.map(([group, title]) => {
        const controls = available.controls.filter((c) => c.group === group);
        if (!controls.length) return null;
        return (
          <details key={group} className="advanced game-options">
            <summary>
              <ChevronRight size={16} />
              {title}
            </summary>
            {controls.map((control) => (
              <GameChoice
                key={control.key}
                control={control}
                options={options}
              />
            ))}
          </details>
        );
      })}
      <EditionPatches options={options} />
    </>
  );
}
