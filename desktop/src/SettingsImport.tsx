import { useEffect, useRef, useState } from "react";
import { Copy, FileText, FolderOpen, X } from "lucide-react";
import type { Options } from "./GameOptions";
import * as bridge from "./bridge";
import { Help } from "./Help";
import "./SettingsImport.css";

type Source = "installation" | "folder" | "file" | "text";

function origin({ global, origin }: bridge.Review) {
  switch (origin) {
    case "matched":
    case "legacy":
      return global
        ? "Found your global PCSX2 settings and settings for this edition. The game settings take priority."
        : "Found PCSX2 settings for this edition.";
    case "selected":
      return global
        ? "Using your global PCSX2 settings."
        : "Using the selected settings file.";
    case "unknownDisc":
      return global
        ? "Couldn’t identify this disc. Only global PCSX2 settings were found."
        : "Couldn’t identify this disc. Choose a settings file for this edition.";
    case "notFound":
      return global
        ? "Found global PCSX2 settings only. There’s no settings file for this edition."
        : "Couldn’t find PCSX2 settings. Choose your PCSX2 folder or a settings file.";
    default:
      return null;
  }
}

function SettingsList({
  items,
  remove,
  previous,
}: {
  items: bridge.Review["applied"];
  remove?: (key: string) => void;
  previous?: (item: bridge.Review["applied"][number]) => string | undefined;
}) {
  const changes = [...items].sort(
    (a, b) => Number(b.overrides) - Number(a.overrides),
  );
  function rows(items: typeof changes) {
    return (
      <ul>
        {items.map((item) => (
          <li key={item.key}>
            <div>
              {item.label}{" "}
              {previous?.(item) && (
                <span className="settings-before">{previous(item)} → </span>
              )}
              <strong>{item.value}</strong>
            </div>
            {remove && (
              <button
                type="button"
                className="text-button"
                aria-label={"Remove " + item.label}
                onClick={() => remove(item.key)}
              >
                Remove
              </button>
            )}
          </li>
        ))}
      </ul>
    );
  }
  return (
    <>
      {!!changes.length && rows(changes.slice(0, 5))}
      {changes.length > 5 && (
        <details>
          <summary>More settings ({changes.length - 5})</summary>
          {rows(changes.slice(5))}
        </details>
      )}
    </>
  );
}

export function SettingsImport({
  options,
  scope,
}: {
  options: Options;
  scope?: bridge.ImportScope;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [error, setError] = useState("");
  function close() {
    dialog.current?.close?.();
    dialog.current?.removeAttribute("open");
    serial.current++;
    setPending(null);
    setBusy(false);
    setText(null);
    setError("");
  }
  const { request, rom, available, value, review, change, checking } = options;
  const adapter = available?.settingsImport;

  const [text, setText] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<bridge.Review | null>(null);
  const serial = useRef(0);

  // The author can choose another game while a file dialog is open.
  useEffect(() => {
    setPending(null);
    setBusy(false);
    setText(null);
    return () => {
      serial.current++;
    };
  }, [request, rom, value]);

  const receive = useRef<(paths: string[]) => void>(() => {});
  useEffect(() => {
    if (!bridge.native || !options.installed || scope || !adapter) return;
    let active = true;
    const stop = bridge.onNativeDrop(
      (paths) => {
        if (active) receive.current(paths);
      },
      () => {},
    );
    return () => {
      active = false;
      void stop.then((unlisten) => unlisten());
    };
  }, [adapter, options.installed, scope]);

  if (!adapter || !request || !available) return null;
  const source = bridge.settingsSources[adapter];
  const scoped =
    review?.applied.filter((item) => !scope || item.group === scope) ?? [];
  if (
    scope &&
    !scoped.length &&
    !available.controls.some((c) => c.group === scope)
  )
    return null;
  const group =
    scope === "picture"
      ? "graphics settings"
      : scope === "compatibility"
        ? "compatibility settings"
        : "settings";
  const label = source.installation
    ? "Copy " + group + " from " + source.name
    : "Import " + group;
  const explanation =
    scope === "picture"
      ? "Copy only graphics for this game. Compatibility, filters and controls stay the same."
      : scope === "compatibility"
        ? "Copy only compatibility settings for this game. Graphics, menu and controls stay the same."
        : "Copy the supported graphics and game settings. Your menu and controls stay the same.";
  const report = pending && origin(pending);
  const installed = value.imported;
  const count = scope
    ? scoped.length
    : installed
      ? Object.keys(installed.values).length
      : 0;
  const disabled = busy || checking;

  function remove(key?: string) {
    if (!installed) return;
    const values = { ...installed.values };
    if (key) delete values[key];
    else if (!scope) {
      change({ ...value, imported: undefined });
      return;
    } else for (const item of scoped) delete values[item.key];
    change({
      ...value,
      imported: Object.keys(values).length
        ? { ...installed, values }
        : undefined,
    });
  }

  function before(item: bridge.Review["applied"][number]) {
    const last = review?.applied.find((c) => c.key === item.key);
    if (last) return last.value;
    const control = available?.controls.find((c) => c.key === item.control);
    if (!control) return undefined;
    return control.choices.find(
      ([id]) => id === (value.choices[control.key] ?? control.default),
    )?.[1];
  }
  function show() {
    const el = dialog.current;
    if (el?.open) return;
    if (el?.showModal) el.showModal();
    else el?.setAttribute("open", "");
  }

  receive.current = (paths) => {
    if (disabled || dialog.current?.closest("fieldset:disabled")) return;
    if (
      paths.length !== 1 ||
      !paths[0].toLowerCase().endsWith("." + source.extension)
    ) {
      options.fail("Drop one settings file (." + source.extension + ").");
      return;
    }
    show();
    setPending(null);
    setText(null);
    void check("file", paths[0]);
  };

  async function check(kind: Source, dropped?: string) {
    if (!request || !adapter) return;
    const token = ++serial.current;
    setBusy(true);
    setError("");
    try {
      let source: bridge.SettingsSource | undefined;
      if (kind === "installation") source = { kind, rom };
      if (kind === "folder" || kind === "file") {
        const path =
          dropped ?? (await bridge.pickSettings(adapter, kind === "folder"));
        if (!path || token !== serial.current) return;
        source =
          kind === "folder"
            ? { kind: "installation", rom, folder: path }
            : { kind, path };
      }
      if (source?.kind === "installation" && available?.edition) {
        source.edition = available.edition;
      }
      const { system, target } = request;
      const result = await bridge.importSettings({
        system,
        target,
        rom,
        selection: value,
        scope,
        source,
        edits: kind === "text" ? (text ?? "") : undefined,
      });
      if (token !== serial.current) return;
      // Keep existing overrides in other sections. A matching default or
      // manual choice must stay editable after applying this review.
      const values = { ...installed?.values };
      const applied = result.applied.filter((item) => {
        if (
          options.installed &&
          (!item.control ||
            !item.choice ||
            !available?.controls.some((c) => c.key === item.control))
        )
          return false;
        const previous = installed?.values[item.key];
        if (previous !== undefined)
          return previous !== result.imported.values[item.key];
        return item.overrides || (!item.control && !item.patch);
      });
      for (const { key } of applied) values[key] = result.imported.values[key];
      const patchFiles = options.installed
        ? undefined
        : result.patchFiles?.filter((file) => {
            const previous = value.patchFiles?.find(
              (f) => f.name === file.name,
            );
            return (
              !previous ||
              previous.text !== file.text ||
              previous.useUnlabelled !== file.useUnlabelled ||
              file.enabled.length !== previous.enabled.length ||
              file.enabled.some((name) => !previous.enabled.includes(name))
            );
          });
      setPending({
        ...result,
        patchFiles,
        imported: { ...result.imported, values },
        applied,
      });
    } catch (reason) {
      if (token === serial.current)
        setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      if (token === serial.current) setBusy(false);
    }
  }

  return (
    <div className="settings-import">
      <div className="import-link">
        <button type="button" className="text-button" onClick={show}>
          <Copy size={16} />
          {label}
        </button>
        <Help label={"About " + label}>{explanation}</Help>
      </div>
      {count > 0 && <small>{count} imported</small>}
      <dialog
        className="pop-up settings-dialog"
        aria-label={label}
        ref={dialog}
        onCancel={close}
      >
        <div className="settings-heading">
          <h2>{pending ? "Review settings" : label}</h2>
          <button
            className="icon-button"
            aria-label="Close settings"
            onClick={close}
          >
            <X size={20} />
          </button>
        </div>
        <p className="import-scope">{explanation}</p>
        <div className="settings-body">
          {pending ? (
            <>
              <div role="status">
                {pending.patchFiles?.map((file) => (
                  <p key={file.name}>
                    {file.name} ·{" "}
                    {file.enabled.length + Number(file.useUnlabelled)} selected
                  </p>
                ))}
                {report && <p>{report}</p>}
                {!pending.applied.length && !pending.patchFiles?.length && (
                  <p>No changes to apply.</p>
                )}
              </div>
              {(["picture", "compatibility", "textures"] as const).map(
                (group) => {
                  const applied = pending.applied.filter(
                    (item) => item.group === group,
                  );
                  if (!applied.length) return null;
                  return (
                    <section className="changes" key={group}>
                      <h3>
                        {
                          {
                            picture: "Visual enhancements",
                            compatibility: "Compatibility",
                            textures: "Texture pack",
                          }[group]
                        }
                      </h3>
                      <SettingsList items={applied} previous={before} />
                    </section>
                  );
                },
              )}
              <div className="settings-actions">
                {(!!pending.applied.length || !!pending.patchFiles?.length) && (
                  <button
                    type="button"
                    className="secondary"
                    disabled={disabled}
                    onClick={() => {
                      if (options.installed) {
                        const choices = { ...value.choices };
                        for (const item of pending.applied) {
                          if (item.control && item.choice)
                            choices[item.control] = item.choice;
                        }
                        change({ ...value, choices });
                        close();
                        return;
                      }
                      const files = new Map(
                        value.patchFiles?.map((f) => [f.name, f]),
                      );
                      for (const file of pending.patchFiles ?? [])
                        files.set(file.name, file);
                      change({
                        ...value,
                        imported: Object.keys(pending.imported.values).length
                          ? pending.imported
                          : undefined,
                        patchFiles: files.size
                          ? [...files.values()]
                          : undefined,
                      });
                      close();
                    }}
                  >
                    Apply settings
                  </button>
                )}
                <button
                  type="button"
                  className="text-button"
                  onClick={() => setPending(null)}
                >
                  {text !== null ? "Back to editing" : "Cancel"}
                </button>
              </div>
            </>
          ) : text !== null ? (
            <>
              <label htmlFor="settings-text">
                Paste or type {source.name} settings
              </label>
              <textarea
                id="settings-text"
                value={text}
                onChange={(e) => setText(e.target.value)}
                disabled={disabled}
                spellCheck={false}
                rows={4}
                placeholder={
                  scope === "compatibility"
                    ? source.compatibility
                    : source.example
                }
              />
              <div className="settings-actions">
                <button
                  type="button"
                  className="secondary"
                  disabled={disabled || !text.trim()}
                  onClick={() => check("text")}
                >
                  Preview settings
                </button>
                <button
                  type="button"
                  className="text-button"
                  disabled={disabled}
                  onClick={() => setText(null)}
                >
                  Cancel
                </button>
              </div>
            </>
          ) : (
            <>
              <p>
                {source.installation
                  ? "Use your " +
                    source.name +
                    " preferences, including any changes you made for this game."
                  : "Choose a " +
                    source.name +
                    " options file (." +
                    source.extension +
                    ") for this game."}{" "}
                You can review the changes before applying them.
              </p>
              <div className="settings-actions">
                {source.installation && (
                  <button
                    type="button"
                    className="secondary"
                    disabled={disabled || !bridge.native}
                    onClick={() => check("installation")}
                  >
                    Use my {source.name} settings
                  </button>
                )}
                <button
                  type="button"
                  className="secondary"
                  disabled={disabled || !bridge.native}
                  onClick={() => check("file")}
                >
                  <FileText size={16} />
                  Choose file
                </button>
                {source.installation && (
                  <button
                    type="button"
                    className="text-button"
                    disabled={disabled || !bridge.native}
                    onClick={() => check("folder")}
                  >
                    <FolderOpen size={16} />
                    Choose {source.name} folder
                  </button>
                )}
                <button
                  type="button"
                  className="text-button"
                  disabled={disabled}
                  onClick={() => setText("")}
                >
                  Paste or type
                </button>
              </div>
              {!!count && (
                <>
                  <div className="settings-actions">
                    <strong>Imported settings</strong>
                    <button
                      type="button"
                      className="text-button"
                      disabled={disabled}
                      onClick={() => remove()}
                    >
                      Remove all
                    </button>
                  </div>
                  {review && <SettingsList items={scoped} remove={remove} />}
                </>
              )}
            </>
          )}
          {busy && <p role="status">Checking settings…</p>}
          {error && (
            <p role="alert" className="error">
              {error}
            </p>
          )}
        </div>
      </dialog>
    </div>
  );
}
