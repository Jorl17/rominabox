import { LoaderCircle } from "lucide-react";
import designs from "../designs.json";
import { IconArt } from "./ExportDetails";
export function MenuPreview({
  design,
  choose,
  palette,
  setPalette,
  preview,
  previewBusy,
  previewError,
  clearPreview,
}: {
  design: string;
  choose: (value: string) => void;
  palette: string;
  setPalette: (value: string) => void;
  preview: string;
  previewBusy: boolean;
  previewError: string;
  clearPreview: () => void;
}) {
  const enabled = design !== "none";
  return (
    <div className="menu-preview">
      <div className="preview-label">
        <label className="design-select">
          Menu design{" "}
          <select
            aria-label="Menu design"
            value={design}
            onChange={(e) => choose(e.target.value)}
          >
            {designs.designs.map((design) => (
              <option value={design.id} key={design.id}>
                {design.name}
              </option>
            ))}
            <option value="none">None</option>
          </select>
        </label>
        {enabled && (
          <>
            <div
              className="palette-picker"
              role="group"
              aria-label="Colour palette"
            >
              {designs.palettes.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  aria-pressed={palette === p.id}
                  className={palette === p.id ? "active" : ""}
                  onClick={() => setPalette(p.id)}
                >
                  <span
                    className="palette-swatch"
                    style={{
                      background: p.screen,
                      borderColor: p.surface,
                    }}
                  />
                  <span>{p.name}</span>
                </button>
              ))}
            </div>
            <span
              className="preview-status"
              role="status"
              aria-label={previewBusy ? "Updating preview" : undefined}
            >
              {previewBusy && <LoaderCircle size={16} className="spin" />}
            </span>
          </>
        )}
      </div>
      {enabled ? (
        <>
          <div className="menu-frame">
            {preview && (
              <img
                src={preview}
                alt="Game menu with six save slots, Continue, Save, Load and Quit"
                onError={clearPreview}
              />
            )}
          </div>
          {previewError && <p className="error">{previewError}</p>}
        </>
      ) : (
        <div className="menu-off">
          <IconArt />
          <p>No in-game menu.</p>
        </div>
      )}
    </div>
  );
}
