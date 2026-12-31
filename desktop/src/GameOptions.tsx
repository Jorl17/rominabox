import { EditionPatches } from "./EditionPatches";
import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronRight } from "lucide-react";
import * as bridge from "./bridge";
import { Help } from "./Help";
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
    enhancements.patchFiles?.length ||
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
export function packChoices(value: bridge.Enhancements): bridge.PackChoice[] {
  return value.texturePack
    ? [
        { path: value.texturePack, convertBc7: value.convertBc7 },
        ...(value.additionalTexturePacks ?? []),
      ]
    : [];
}
function withPacks(value: bridge.Enhancements, packs: bridge.PackChoice[]) {
  const [first, ...rest] = packs;
  return {
    ...value,
    texturePack: first?.path,
    convertBc7: first?.convertBc7,
    additionalTexturePacks: rest.length ? rest : undefined,
  };
}
export function useGameOptions(
  consoleId: string,
  target: bridge.ExportTarget | null,
  bothPlatforms: boolean,
  intelMacs: boolean,
  rom: string,
  value: bridge.Enhancements,
  change: (next: bridge.Enhancements) => void,
  fail: (reason: unknown) => void,
  installed?: bridge.Available,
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
    if (request && !installed)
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
  }, [request, rom, installed]);
  const available =
    installed ?? (reply?.query === request ? reply.options : null);
  const [checked, setChecked] = useState<Map<string, boolean>>(new Map());
  const [inspectingPacks, setInspectingPacks] = useState(false);
  const packs = packChoices(value);
  const inspection = useRef(new Map<string, boolean>());
  useEffect(() => {
    inspection.current.clear();
    setChecked(new Map());
  }, [request]);
  const paths = JSON.stringify(packs.map((p) => p.path));
  useEffect(() => {
    if (
      !request ||
      !available?.textures ||
      packs.every((p) => inspection.current.has(p.path))
    ) {
      setInspectingPacks(false);
      return;
    }
    let active = true;
    async function inspect() {
      for (const { path } of packs) {
        if (!request || !active || inspection.current.has(path)) continue;
        try {
          const { textures } = await bridge.enhancements({
            ...request,
            pack: { rom, path },
          });
          if (active) {
            inspection.current.set(path, !!textures?.hasBc7);
            setChecked(new Map(inspection.current));
          }
        } catch (e) {
          if (active) fail(e);
        }
      }
    }
    setInspectingPacks(true);
    void inspect().finally(() => {
      if (active) setInspectingPacks(false);
    });
    return () => {
      active = false;
    };
  }, [request, available, paths]);
  const fileConflict = value.patchFiles?.some(
    (f) => f.edition !== available?.gamePatches?.edition,
  );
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
      fileConflict ||
      !patchesMatch ||
      Boolean(value.texturePack && !available.textures));
  async function add(input: string | string[]) {
    if (!request) return;
    const token = ++serial.current;
    setChecking(true);
    const files = [...(value.patchFiles ?? [])];
    const next = [...packs];
    const errors: string[] = [];
    for (const path of new Set(typeof input === "string" ? [input] : input)) {
      try {
        if (bridge.isPatchFile(path)) {
          const response = await bridge.enhancements({
            ...request,
            patchFiles: [path],
          });
          const file = response.patchFiles?.[0];
          if (!file) throw Error("Choose a supported game for this patch.");
          const i = files.findIndex((f) => f.name === file.name);
          if (i < 0) files.push(file);
          else if (files[i].text !== file.text)
            throw Error("A different patch file already has this name.");
        } else {
          const { textures } = await bridge.enhancements({
            ...request,
            pack: { rom, path },
          });
          if (token !== serial.current) return;
          inspection.current.set(path, !!textures?.hasBc7);
          if (!next.some((p) => p.path === path)) next.push({ path });
        }
      } catch (e) {
        errors.push(
          path.split(/[\\/]/).pop() +
            " — " +
            (e instanceof Error ? e.message : String(e)),
        );
      }
      if (token !== serial.current) return;
    }
    setChecked(new Map(inspection.current));
    setChecking(false);
    change({
      ...withPacks(value, next),
      patchFiles: files.length ? files : undefined,
    });
    if (errors.length) fail(errors.join("\n"));
  }
  function updatePacks(next: bridge.PackChoice[]) {
    const choices = { ...value.choices };
    if (!next.length)
      for (const option of available?.controls ?? [])
        if (option.group === "textures") delete choices[option.key];
    change({ ...withPacks(value, next), choices });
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
      convertBc7: available.textures ? value.convertBc7 : undefined,
      additionalTexturePacks: available.textures
        ? value.additionalTexturePacks
        : undefined,
      patchFiles: fileConflict ? undefined : value.patchFiles,
      onlyPatchFiles: fileConflict ? undefined : value.onlyPatchFiles,
      gamePatches: patchesMatch ? selected : undefined,
    });
  }
  return {
    request,
    installed: !!installed,
    rom,
    review,
    available,
    conflict,
    clearUnsupported,
    checking,
    inspectingPacks,
    checked,
    packs,
    updatePacks,
    add,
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

export function GameOptions({ options }: { options: Options }) {
  const { available } = options;
  if (!available) return null;
  const controls = available.controls.filter(
    (c) => c.group === "compatibility",
  );
  return (
    <>
      {controls.length > 0 && (
        <details className="advanced game-options">
          <summary>
            <ChevronRight size={16} />
            Compatibility <small>Settings for this game</small>
          </summary>
          <div className="game-fields">
            {controls.map((control) => (
              <GameChoice
                key={control.key}
                control={control}
                options={options}
              />
            ))}
          </div>
        </details>
      )}
      <EditionPatches options={options} />
    </>
  );
}
