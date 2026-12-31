import { ChevronRight, FileText, Plus } from "lucide-react";
import * as bridge from "./bridge";
import { Checkbox } from "./Help";
import type { Options } from "./GameOptions";

function toggle(names: string[], name: string, on: boolean) {
  return on ? [...names, name] : names.filter((n) => n !== name);
}

export function EditionPatches({ options }: { options: Options }) {
  const { available, change, value, checking, review } = options;
  const patches = available?.gamePatches;
  if (!patches) return null;
  const files = value.patchFiles ?? [];
  const only = files.some((f) => f.useUnlabelled);
  const hide = only || value.onlyPatchFiles;
  const selected = value.gamePatches?.groups ?? available?.defaultPatches ?? [];
  const controls = available?.patchControls ?? {};
  const names = [...patches.groups, ...Object.keys(controls)].sort();
  function updateFiles(next: bridge.PatchFile[]) {
    change({
      ...value,
      patchFiles: next.length ? next : undefined,
      onlyPatchFiles: next.length ? value.onlyPatchFiles : undefined,
    });
  }
  function builtin(name: string) {
    const key = controls[name];
    const control = available?.controls.find((c) => c.key === key);
    const imported = review?.applied.find((item) =>
      key ? item.control === key : item.patch === name,
    );
    const manual = key
      ? (value.choices[key] ?? control?.default) === "enabled"
      : selected.includes(name);
    const checked = imported
      ? ["true", "enabled"].includes(imported.choice ?? "")
      : manual;
    return { name, key, control, checked, imported };
  }
  const included = hide
    ? []
    : names
        .filter((n) => !files.some((f) => f.enabled.includes(n)))
        .map(builtin);
  const total =
    included.filter((b) => b.checked).length +
    files.reduce((s, f) => s + f.enabled.length + Number(f.useUnlabelled), 0);
  async function pick() {
    try {
      const selection = await bridge.pickPatches(available?.patchFormat);
      if (selection?.length) await options.add(selection);
    } catch (error) {
      options.fail(error);
    }
  }
  return (
    <details
      className="advanced game-options native-patches"
      data-drop="patches"
    >
      <summary>
        <ChevronRight size={16} />
        Patches <small>{total} selected</small>
      </summary>
      {!!files.length && available?.patchFormat !== "cht" && (
        <div className="patch-scope">
          <Checkbox
            label="Use only my patch files"
            checked={!!hide}
            disabled={checking || only}
            help={
              only
                ? "An unnamed patch turns off the emulator’s optional patches."
                : undefined
            }
            onChange={(on) =>
              change({ ...value, onlyPatchFiles: on || undefined })
            }
          />
        </div>
      )}
      {files.map((file, i) => {
        function update(next: Partial<bridge.PatchFile>) {
          updateFiles(
            files.map((item, k) => (k === i ? { ...file, ...next } : item)),
          );
        }
        return (
          <div key={file.name} className="patch-block">
            <div className="pack-line">
              <FileText size={16} />
              <strong>{file.name}</strong>
              <button
                className="text-button"
                disabled={checking}
                onClick={() => updateFiles(files.filter((_, k) => k !== i))}
              >
                Remove
              </button>
            </div>
            {file.unlabelled && (
              <Checkbox
                label="Unnamed patches"
                checked={file.useUnlabelled}
                onChange={(on) => update({ useUnlabelled: on })}
              />
            )}
            {file.groups.map((name) => (
              <Checkbox
                key={name}
                label={name}
                checked={file.enabled.includes(name)}
                onChange={(on) =>
                  update({ enabled: toggle(file.enabled, name, on) })
                }
              />
            ))}
          </div>
        );
      })}
      {!!included.length && (
        <div className="patch-block">
          <strong>Included with the emulator</strong>
          {included.map(({ name, key, control, checked, imported }) => (
            <Checkbox
              key={name}
              label={name}
              help={control?.help}
              checked={checked}
              disabled={checking || !!options.conflict}
              onChange={(on) => {
                const next = { ...value };
                if (imported && value.imported) {
                  const values = { ...value.imported.values };
                  delete values[imported.key];
                  next.imported = Object.keys(values).length
                    ? { ...value.imported, values }
                    : undefined;
                }
                if (key)
                  next.choices = {
                    ...value.choices,
                    [key]: on ? "enabled" : "disabled",
                  };
                else
                  next.gamePatches = {
                    edition: patches.edition,
                    groups: toggle(selected, name, on),
                  };
                change(next);
              }}
            />
          ))}
        </div>
      )}
      <button
        className="secondary"
        disabled={checking || !bridge.native}
        onClick={pick}
      >
        <Plus size={16} />
        Add patch file
      </button>
    </details>
  );
}
