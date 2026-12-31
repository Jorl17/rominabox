import { ChevronRight, FolderOpen, LoaderCircle, Plus } from "lucide-react";
import * as bridge from "./bridge";
import { IconArt } from "./ExportDetails";
import { Checkbox, Help } from "./Help";
import { formatBytes } from "./inspection";
import { baseName } from "./shaderFiles";

type OpeningProps = {
  selection: { name: string; size?: number } | null;
  pendingBios: string[];
  removeBios: (path: string) => void;
  pendingPack: string[];
  removePack: (file: string) => void;
  busy: string | null;
  dragging: boolean;
  setDragging: (value: boolean) => void;
  online: boolean;
  setOnline: (value: boolean) => void;
  chooseGame: () => void;
  browserChoose: (files: FileList) => void;
  openProject: () => void;
};

export function OpeningStep({
  selection,
  pendingBios,
  removeBios,
  pendingPack,
  removePack,
  busy,
  dragging,
  setDragging,
  online,
  setOnline,
  chooseGame,
  browserChoose,
  openProject,
}: OpeningProps) {
  return (
    <>
      <div
        className={`drop-zone ${dragging ? "dragging" : ""} ${selection ? "has-file" : ""}`}
        data-drop="game"
        onDragOver={(e) => {
          e.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragging(false);
          browserChoose(e.dataTransfer.files);
        }}
      >
        <IconArt />
        <h2>{selection ? selection.name : "Drop your game here"}</h2>
        {selection?.size !== undefined && (
          <span className="file-size">{formatBytes(selection.size)}</span>
        )}
        {pendingBios.map((file) => (
          <div className="waiting-pack" key={file} role="status">
            BIOS · {baseName(file)}
            <button className="text-button" onClick={() => removeBios(file)}>
              Remove
            </button>
          </div>
        ))}
        {pendingPack.map((path) => {
          const patch = bridge.isPatchFile(path);
          return (
            <div key={path} className="waiting-pack" role="status">
              {patch ? "Patch" : "HD texture pack"} · {baseName(path)}
              <button className="text-button" onClick={() => removePack(path)}>
                Remove {patch ? "patch" : "pack"}
              </button>
              <div>
                Choose the game to apply this {patch ? "patch" : "pack"}.
              </div>
            </div>
          );
        })}
        <button className="secondary" onClick={chooseGame}>
          {selection ? "Change file" : "Choose a file"}
          <Plus size={17} />
        </button>
      </div>
      <div className="opening-tools">
        <details className="advanced lookup-settings">
          <summary>
            <ChevronRight size={16} />
            Advanced
          </summary>
          <Checkbox
            label="Look up game details"
            checked={online}
            onChange={setOnline}
            help="Use established game catalogs and artwork. Only the matched title is sent to look up the cover. The ROM stays on your computer."
          />
        </details>
        {bridge.native && (
          <div className="project-action">
            <button
              className="text-button"
              disabled={!!busy}
              onClick={openProject}
            >
              {busy === "project" ? (
                <LoaderCircle size={16} className="spin" />
              ) : (
                <FolderOpen size={16} />
              )}{" "}
              Open project
            </button>
            <Help label="About opening projects">
              Open a saved build, including its game, images and settings, to
              make changes or export again.
            </Help>
          </div>
        )}
      </div>
    </>
  );
}
