import {
  ChevronRight,
  FolderOpen,
  FileArchive,
  TriangleAlert,
} from "lucide-react";
import * as bridge from "./bridge";
import { Help } from "./Help";
import { baseName } from "./shaderFiles";
import { GameChoice, type Options } from "./GameOptions";

export function TexturePack({ options }: { options: Options }) {
  const { available, checking, value, add, remove, fail } = options;
  if (!available?.textures) return null;
  const { acceptsZip, conversion } = available.textures;
  const extensions = acceptsZip ? ["zip"] : [];
  if (conversion) extensions.push(conversion.suffix.split(".").at(-1)!);
  const warning =
    conversion && value.texturePack?.toLowerCase().endsWith(conversion.suffix)
      ? conversion.warning
      : null;
  const controls = available.controls.filter((c) => c.group === "textures");
  async function choose(directory: boolean) {
    if (!bridge.native) return;
    try {
      const file = await bridge.pickTextures(directory, extensions);
      if (file) await add(file);
    } catch (error) {
      fail(error);
    }
  }
  return (
    <details
      className="advanced texture-pack"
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
      <summary>
        <ChevronRight size={16} />
        HD texture pack
        <span role="status">
          {checking
            ? "Checking the pack…"
            : value.texturePack && <>Applied · {baseName(value.texturePack)}</>}
        </span>
        {!checking && warning && (
          <Help label="Texture pack conversion" icon={TriangleAlert}>
            {warning}
          </Help>
        )}
      </summary>
      <div className="texture-picker">
        <div>
          {extensions.length
            ? "Drop a texture pack or folder here."
            : "Drop a folder here."}{" "}
          <Help label="About HD texture packs">
            Replace artwork in the game with more detailed images. Choose a pack
            made for this edition. It can make the app larger and use more
            memory.
          </Help>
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
          {extensions.length > 0 && (
            <button
              className="secondary"
              disabled={checking}
              onClick={() => choose(false)}
            >
              <FileArchive size={16} />
              Choose file
            </button>
          )}
          {value.texturePack && (
            <button
              className="text-button"
              disabled={checking}
              onClick={remove}
            >
              Remove pack
            </button>
          )}
        </div>
      </div>
      {value.texturePack && controls.length > 0 && (
        <details className="advanced game-options">
          <summary>
            <ChevronRight size={16} />
            Advanced
          </summary>
          {controls.map((control) => (
            <GameChoice key={control.key} control={control} options={options} />
          ))}
        </details>
      )}
    </details>
  );
}
