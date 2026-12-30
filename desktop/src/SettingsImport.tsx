import { useEffect, useRef, useState } from "react";
import { ChevronRight, FileText, FolderOpen } from "lucide-react";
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
  review,
  remove,
}: {
  review: bridge.Review;
  remove?: (key: string) => void;
}) {
  const changes = [...review.applied].sort(
    (a, b) => Number(b.overrides) - Number(a.overrides),
  );
  function rows(items: typeof changes) {
    return (
      <ul>
        {items.map((item) => (
          <li key={item.key}>
            <div>
              {item.label} <strong>{item.value}</strong>
              {!remove && item.overrides && (
                <span className="settings-replace">Replaces your choice</span>
              )}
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
      {rows(changes.slice(0, 5))}
      {changes.length > 5 && (
        <details>
          <summary>More settings ({changes.length - 5})</summary>
          {rows(changes.slice(5))}
        </details>
      )}
      {review.skipped.length > 0 && (
        <details>
          <summary>What won’t be imported</summary>
          <ul>
            {review.skipped.map((item) => (
              <li key={item.key}>
                <div>
                  <strong>{item.key}</strong> {item.reason}
                </div>
              </li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

export function SettingsImport({ options }: { options: Options }) {
  const { request, rom, available, value, review, change, checking, fail } =
    options;
  const adapter = available?.settingsImport;
  const pcsx2 = adapter === "pcsx2";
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

  if (!adapter || !request) return null;
  const report = pending && origin(pending);
  const installed = value.imported;
  const count = installed ? Object.keys(installed.values).length : 0;
  const disabled = busy || checking;

  function remove(key: string) {
    if (!installed) return;
    const values = { ...installed.values };
    delete values[key];
    change({
      ...value,
      imported: Object.keys(values).length
        ? { ...installed, values }
        : undefined,
    });
  }

  async function check(kind: Source) {
    if (!request || !adapter) return;
    const token = ++serial.current;
    setBusy(true);
    try {
      let source: bridge.SettingsSource | undefined;
      if (kind === "installation") source = { kind, rom };
      if (kind === "folder" || kind === "file") {
        const path = await bridge.pickSettings(adapter, kind === "folder");
        if (!path || token !== serial.current) return;
        source =
          kind === "folder"
            ? { kind: "installation", rom, folder: path }
            : { kind, path };
      }
      const { system, target } = request;
      const result = await bridge.importSettings({
        system,
        target,
        rom,
        selection: value,
        source,
        edits: kind === "text" ? (text ?? "") : undefined,
      });
      if (token !== serial.current) return;
      // Keep every imported value for export, but show only the changes
      // since the last import in the preview.
      const applied = result.applied.filter(
        ({ key }) => result.imported.values[key] !== installed?.values[key],
      );
      setPending({ ...result, applied });
    } catch (reason) {
      if (token === serial.current) fail(reason);
    } finally {
      if (token === serial.current) setBusy(false);
    }
  }

  return (
    <details className="advanced settings-import">
      <summary>
        <ChevronRight size={16} />
        Game settings{count ? " · " + count + " imported" : ""}
      </summary>
      <div className="settings-body">
        {pending ? (
          <>
            <div role="status">
              <strong>Review settings</strong>
              {report && <p>{report}</p>}
              {!pending.applied.length && !count ? (
                <p>No compatible settings found.</p>
              ) : !pending.applied.length ? (
                <p>No changes to your imported settings.</p>
              ) : (
                <p>These settings take priority over your choices above.</p>
              )}
            </div>
            <SettingsList review={pending} />
            <div className="settings-actions">
              {!!pending.applied.length && (
                <button
                  type="button"
                  className="secondary"
                  disabled={disabled}
                  onClick={() =>
                    change({ ...value, imported: pending.imported })
                  }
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
              Paste or type {pcsx2 ? "PCSX2 settings" : "game options"}
            </label>
            <textarea
              id="settings-text"
              value={text}
              onChange={(e) => setText(e.target.value)}
              disabled={disabled}
              spellCheck={false}
              rows={4}
              placeholder={
                pcsx2 ? "[EmuCore/GS]\nupscale_multiplier = 4" : undefined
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
              {pcsx2
                ? "Copy settings from PCSX2 for this game."
                : "Copy settings from a RetroArch options file (.opt)."}{" "}
              <Help label="About importing game settings">
                {pcsx2 &&
                  "We look for your global preferences and settings for this edition. Choose your PCSX2 folder for a portable installation or a different location. "}
                Review the changes before applying them. You can remove imported
                settings to restore your earlier choices.
              </Help>
            </p>
            <div className="settings-actions">
              {pcsx2 && (
                <button
                  type="button"
                  className="secondary"
                  disabled={disabled || !bridge.native}
                  onClick={() => check("installation")}
                >
                  Use my PCSX2 settings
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
              {pcsx2 && (
                <button
                  type="button"
                  className="text-button"
                  disabled={disabled || !bridge.native}
                  onClick={() => check("folder")}
                >
                  <FolderOpen size={16} />
                  Choose PCSX2 folder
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
                    onClick={() => change({ ...value, imported: undefined })}
                  >
                    Remove all
                  </button>
                </div>
                {review && <SettingsList review={review} remove={remove} />}
              </>
            )}
          </>
        )}
        {busy && <p role="status">Checking settings…</p>}
      </div>
    </details>
  );
}
