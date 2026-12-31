import { useState, useEffect, useRef } from "react";
import { exportProduct, type Platform } from "./ExportChoices";
import { Check, ChevronRight, FolderOpen } from "lucide-react";
import { Help, Checkbox } from "./Help";
import * as bridge from "./bridge";
import { formatBytes } from "./inspection";
import type { Options } from "./GameOptions";

export function ExportDetails({
  request,
  value,
  change,
  options,
}: {
  request: bridge.ExportRequest;
  value: bridge.WindowsContent;
  change: (next: bridge.WindowsContent) => void;
  options: Options;
}) {
  const windows = request.target === "windows" || !!request.bothPlatforms;
  const [expected, setExpected] = useState(false);
  const advanced = useRef<HTMLDetailsElement>(null);
  const showInstallation = expected || value.layout === "folder";
  useEffect(() => {
    if (showInstallation && advanced.current?.open)
      advanced.current.scrollIntoView({ block: "nearest" });
  }, [showInstallation]);
  const input =
    windows && request.rom
      ? JSON.stringify({
          ...request,
          target: "windows",
          windowsContent: { installation: "prompt", layout: "automatic" },
        })
      : "";
  useEffect(() => {
    let current = true;
    setExpected(false);
    if (input)
      bridge
        .expectedFolder(JSON.parse(input))
        .then((needed) => {
          if (current) setExpected(needed);
        })
        .catch((error) => {
          if (current && bridge.native) options.fail(error);
        });
    return () => {
      current = false;
    };
  }, [input]);
  return (
    <>
      {options.conflict && (
        <p role="alert">
          Some game options aren’t available for this computer. Change the
          computer above or{" "}
          <button className="text-button" onClick={options.clearUnsupported}>
            reset unavailable options
          </button>
          .
        </p>
      )}
      {windows && (
        <details className="advanced game-options" ref={advanced}>
          <summary>
            <ChevronRight size={16} />
            Advanced
          </summary>
          {expected ? (
            <p className="note">
              The Windows app will come with a Data folder for the game files.
            </p>
          ) : (
            <Checkbox
              label="Always use a Data folder"
              checked={value.layout === "folder"}
              onChange={(checked) =>
                change({ ...value, layout: checked ? "folder" : "automatic" })
              }
              help="Normally the Windows app is a single file. Large games get a separate folder automatically. Turn this on to use a folder even for small games."
            />
          )}
          {showInstallation && (
            <div className="labeled-choice">
              <div>
                <label htmlFor="folder-install">
                  Install data files on first launch
                </label>{" "}
                <Help label="About installing game files">
                  Installing moves the Data folder to a fixed location on the
                  player’s PC so they can move the app on its own. Choose No to
                  keep the folder beside the app, or Ask once to let the player
                  decide.
                </Help>
              </div>
              <select
                id="folder-install"
                value={value.installation}
                onChange={(event) =>
                  change({
                    ...value,
                    installation: event.target
                      .value as bridge.WindowsContent["installation"],
                  })
                }
              >
                <option value="prompt">Ask once</option>
                <option value="automatic">Yes</option>
                <option value="off">No</option>
              </select>
            </div>
          )}
        </details>
      )}
    </>
  );
}

export function ExportComplete({
  result,
  fail,
}: {
  result: bridge.ExportResult;
  fail: (reason: unknown) => void;
}) {
  return (
    <>
      <div className="result">
        <dl>
          <div>
            <dt>{result.supportingFolder ? "Game" : "App"}</dt>
            <dd>{formatBytes(result.installedBytes)}</dd>
          </div>
        </dl>
        <button
          className="secondary"
          onClick={() => bridge.reveal(result.appPath).catch(fail)}
        >
          <FolderOpen size={18} />
          Show app
        </button>
      </div>
      {result.supportingFolder && (
        <p className="note">
          Keep the <strong>{result.supportingFolder}</strong> folder beside the
          Windows app when you move or share it.
        </p>
      )}
    </>
  );
}

import largeIcon from "../src-tauri/icons/icon-large.png";
/** The ROM-in-a-Box icon, for a game until the author chooses an icon. */
export function IconArt() {
  return <img className="icon-art" src={largeIcon} alt="" />;
}
export function ExportSummary({
  icon,
  title,
  systemName,
  platform,
  complete,
}: {
  icon?: string;
  title: string;
  systemName: string;
  platform: Platform | null;
  complete: boolean;
}) {
  return (
    <div className="export-summary">
      <div className="summary-icon">
        {icon ? <img src={icon} alt="" /> : <IconArt />}
      </div>
      <div>
        <h2>{title}</h2>
        <p>{systemName}</p>
        <span className="export-format">{exportProduct(platform)}</span>
      </div>
      {complete && <Check className="complete-mark" size={38} />}
    </div>
  );
}
export function PackagingProgress({
  progress,
  fail,
}: {
  progress: bridge.ExportProgress | null;
  fail: (reason: unknown) => void;
}) {
  const progressPercent = Math.round(
    Math.max(0, Math.min(1, progress?.fraction || 0)) * 100,
  );
  return (
    <div className="export-progress" role="status">
      <div>
        <span>{progress?.message}</span>
        <b>{progressPercent}%</b>
      </div>
      <progress
        max={1}
        value={progress?.fraction || 0}
        aria-label="Packaging progress"
      />
      <button
        className="text-button"
        onClick={() => bridge.cancelExport().catch(fail)}
      >
        Cancel
      </button>
    </div>
  );
}
