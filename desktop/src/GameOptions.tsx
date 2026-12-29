import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronRight, FolderOpen, FileArchive } from "lucide-react";
import * as bridge from "./bridge";
import { Help } from "./Help";
import { baseName } from "./shaderFiles";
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
      system && target ? { system, target, bothPlatforms, intelMacs } : null,
    [system, target, bothPlatforms, intelMacs],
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
      .importSettings({ system, target, selection: value })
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
  const conflict =
    available &&
    (Object.keys(value.choices).some(
      (key) => !available.controls.some((c) => c.key === key),
    ) ||
      Boolean(value.texturePack && !available.textures));
  async function add(path: string) {
    if (!request || !available?.textures) return;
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
  return (
    <div className="labeled-choice">
      <div>
        <label htmlFor={id}>{control.label}</label>{" "}
        <Help label={"About " + control.label}>{control.help}</Help>
      </div>
      <select
        id={id}
        disabled={options.checking || !!imported}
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

function TexturePicker({ options }: { options: Options }) {
  const { available, checking, value, add, remove, fail } = options;
  const zip = available?.textures?.acceptsZip;
  async function choose(directory: boolean) {
    if (!bridge.native) return;
    try {
      const file = await bridge.pickTextures(directory);
      if (file) await add(file);
    } catch (error) {
      fail(error);
    }
  }
  return (
    <div
      className="texture-pack"
      data-drop="texture"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        const files = e.dataTransfer.files;
        if (files.length !== 1) return fail("Drop one texture pack at a time.");
        const path = (files[0] as File & { path?: string }).path;
        if (path) void add(path);
      }}
    >
      <div>
        HD texture pack{" "}
        <Help label="About HD texture packs">
          Replace artwork in the game with more detailed images. Choose a pack
          made for this edition. It can make the app larger and use more memory.
        </Help>
      </div>
      <div role="status">
        {checking
          ? "Checking the pack…"
          : value.texturePack
            ? baseName(value.texturePack)
            : zip
              ? "Drop a folder or ZIP file here."
              : "Drop a folder here."}
      </div>
      <div className="texture-actions">
        <button
          className="secondary"
          disabled={checking}
          onClick={() => choose(true)}
        >
          <FolderOpen size={16} />
          Choose folder
        </button>
        {zip && (
          <button
            className="secondary"
            disabled={checking}
            onClick={() => choose(false)}
          >
            <FileArchive size={16} />
            Choose ZIP
          </button>
        )}
        {value.texturePack && (
          <button className="text-button" disabled={checking} onClick={remove}>
            Remove pack
          </button>
        )}
      </div>
    </div>
  );
}

export function GameOptions({ options }: { options: Options }) {
  const { available, value } = options;
  if (!available) return null;
  const groups = [
    ["picture", "Game graphics"],
    ["textures", "HD textures"],
    ["compatibility", "Game compatibility"],
  ] as const;
  return (
    <>
      {groups.map(([group, title]) => {
        const controls = available.controls.filter((c) => c.group === group);
        if (group === "textures" ? !available.textures : !controls.length)
          return null;
        const body = (
          <>
            {group === "textures" && <TexturePicker options={options} />}
            {(group !== "textures" || value.texturePack) &&
              controls.map((control) => (
                <GameChoice
                  key={control.key}
                  control={control}
                  options={options}
                />
              ))}
          </>
        );
        return (
          <details key={group} className="advanced game-options">
            <summary>
              <ChevronRight size={16} />
              {title}
              {group === "textures" && value.texturePack ? " · added" : ""}
            </summary>
            {body}
          </details>
        );
      })}
    </>
  );
}
