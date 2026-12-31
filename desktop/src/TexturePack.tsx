import {
  ArrowUp,
  ArrowDown,
  Check,
  ChevronRight,
  FolderOpen,
  FileArchive,
  GripVertical,
  LoaderCircle,
  TriangleAlert,
} from "lucide-react";
import { usePackDrag } from "./usePackDrag";
import * as bridge from "./bridge";
import { Help } from "./Help";
import { baseName } from "./shaderFiles";
import { GameChoice, type Options } from "./GameOptions";

export function TexturePack({ options }: { options: Options }) {
  const { available, checking, value, add, fail, packs, checked, updatePacks } =
    options;
  const multiple = packs.length > 1;
  const drag = usePackDrag(multiple && !checking, move);
  if (!available?.textures) return null;
  const { conversion, acceptsZip, accepts7z } = available.textures;
  const extensions: string[] = [];
  if (acceptsZip) extensions.push("zip");
  if (accepts7z) extensions.push("7z");
  if (conversion) extensions.push(conversion.suffix.split(".").at(-1)!);
  const mobile = (path: string) =>
    conversion && path.toLowerCase().endsWith(conversion.suffix);
  const warning = (path: string) =>
    mobile(path) && (
      <Help label="Texture pack conversion" icon={TriangleAlert}>
        {conversion?.warning}
      </Help>
    );
  function move(from: number, to: number) {
    const next = [...packs];
    next.splice(to, 0, ...next.splice(from, 1));
    updatePacks(next);
  }
  function row({ path }: bridge.PackChoice, i: number) {
    const name = baseName(path);
    return (
      <div key={path} className="pack-slot">
        <div
          className={drag.moving === i ? "pack-item moving" : "pack-item"}
          style={{ translate: `0 ${drag.offset(i)}px` }}
        >
          <div className="pack-line">
            {multiple && (
              <span
                className="pack-grip"
                aria-hidden="true"
                aria-disabled={checking}
                {...drag.grip(i)}
              >
                <GripVertical size={16} />
              </span>
            )}
            <strong>{name}</strong>
            {multiple && warning(path)}
            {multiple && (
              <>
                <button
                  className="icon-button"
                  disabled={checking || !i}
                  aria-label={"Move " + name + " up"}
                  onClick={() => move(i, i - 1)}
                >
                  <ArrowUp size={16} />
                </button>
                <button
                  className="icon-button"
                  disabled={checking || i === packs.length - 1}
                  aria-label={"Move " + name + " down"}
                  onClick={() => move(i, i + 1)}
                >
                  <ArrowDown size={16} />
                </button>
              </>
            )}
            <button
              className="text-button"
              disabled={checking}
              onClick={() => updatePacks(packs.filter((p) => p.path !== path))}
            >
              Remove pack
            </button>
          </div>
          {multiple && checked.get(path) && (
            <Compatibility options={options} index={i} />
          )}
        </div>
      </div>
    );
  }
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
    <>
      <details
        className="advanced texture-pack"
        data-drop="texture"
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          const paths = Array.from(e.dataTransfer.files).flatMap(
            (f) => (f as File & { path?: string }).path ?? [],
          );
          if (paths.length) void add(paths);
        }}
      >
        <summary>
          <ChevronRight size={16} />
          HD texture packs
          <span role="status">
            {checking || options.inspectingPacks ? (
              <>
                <LoaderCircle size={16} className="spin" aria-hidden="true" />
                Checking textures…
              </>
            ) : multiple ? (
              packs.length + " added"
            ) : value.texturePack ? (
              baseName(value.texturePack)
            ) : (
              ""
            )}
          </span>
          {!multiple && value.texturePack && warning(value.texturePack)}
          {multiple &&
            packs.some((p) => mobile(p.path) || checked.get(p.path)) && (
              <Help label="Texture pack compatibility" icon={TriangleAlert}>
                Open the list to check conversion options for each pack.
              </Help>
            )}
        </summary>
        <div ref={drag.list}>{packs.map(row)}</div>
        <div className="texture-picker">
          <div>
            {extensions.length
              ? "Drop a texture pack or folder here."
              : "Drop a folder here."}{" "}
            <Help label="About HD texture packs">
              Replace artwork in the game with more detailed images. Choose a
              pack made for this edition. It can make the app larger and use
              more memory.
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
          </div>
        </div>
        {value.texturePack && controls.length > 0 && (
          <details className="advanced game-options">
            <summary>
              <ChevronRight size={16} />
              Advanced
            </summary>
            {controls.map((control) => (
              <GameChoice
                key={control.key}
                control={control}
                options={options}
              />
            ))}
          </details>
        )}
      </details>
      {!multiple &&
        value.texturePack &&
        checked.get(value.texturePack) &&
        !checking && <Compatibility options={options} index={0} />}
    </>
  );
}

function Compatibility({
  options,
  index,
}: {
  options: Options;
  index: number;
}) {
  const { packs, updatePacks } = options;
  const convert = packs[index].convertBc7;
  return (
    <div className="texture-compatibility">
      {convert ? <Check size={16} /> : <TriangleAlert size={16} />}
      <span aria-live="polite">
        {convert
          ? "This pack will be converted when you export."
          : "Some computers can’t display this pack."}
      </span>
      <Help label="About texture compatibility">
        This pack uses BC7. Converting to BC3 lets more computers display these
        textures, may soften fine details, and leaves your original pack
        unchanged.
      </Help>
      <button
        className="text-button"
        onClick={() =>
          updatePacks(
            packs.map((p, i) =>
              i === index
                ? { ...p, convertBc7: convert ? undefined : true }
                : p,
            ),
          )
        }
      >
        {convert ? "Undo" : "Convert for wider compatibility"}
      </button>
    </div>
  );
}
