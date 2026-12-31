import { useRef, useState, type ReactNode } from "react";
import {
  Check,
  ChevronRight,
  Gamepad2,
  Settings,
  Sparkles,
} from "lucide-react";
import { BackHeading } from "./BackHeading";
import { GameChoice, type Options } from "./GameOptions";
import { SettingsImport } from "./SettingsImport";
import "./MenuCards.css";

const cards = {
  visual: { name: "Visual enhancements", icon: Sparkles },
  controls: { name: "Controls", icon: Gamepad2 },
  advanced: { name: "Advanced", icon: Settings },
};
export type MenuPage = keyof typeof cards;
export function MenuCards({
  showMenu,
  options,
  visit,
}: {
  showMenu: boolean;
  options: Options;
  visit: (page: MenuPage) => void;
}) {
  const picture = options.available?.controls.some(
    (c) => c.group === "picture",
  );
  const scales = !!options.available?.quality.length;
  const subtitles = {
    visual: !showMenu
      ? scales
        ? "Resolution and game graphics"
        : "Game graphics"
      : scales
        ? "Resolution, filters, and others"
        : picture
          ? "Filters and game graphics"
          : "Filters and picture settings",
    controls: "Button layout",
    advanced: "Advanced emulator settings",
  };
  return (
    <div className="menu-cards">
      {(Object.keys(cards) as MenuPage[]).map((id) => {
        if (id === "visual" && !showMenu && !picture) return null;
        const { icon: Icon, name } = cards[id];
        return (
          <button
            key={id}
            type="button"
            className="menu-card"
            aria-label={name}
            onClick={() => visit(id)}
          >
            <Icon size={23} />
            <span>
              {name}
              <small>{subtitles[id]}</small>
            </span>
            <ChevronRight size={17} />
          </button>
        );
      })}
    </div>
  );
}

export function MenuPanel({
  page,
  back,
  options,
  children,
}: {
  page: MenuPage;
  back: () => void;
  options: Options;
  children: ReactNode;
}) {
  return (
    <div className="menu-panel">
      <div className="panel-title">
        <h1>
          <BackHeading label="Back to menu and options" onBack={back}>
            {cards[page].name}
          </BackHeading>
        </h1>
        {page !== "controls" && (
          <SettingsImport
            options={options}
            scope={page === "visual" ? "picture" : "compatibility"}
          />
        )}
      </div>
      {children}
    </div>
  );
}

export function VisualOptions({
  options,
  children,
}: {
  options: Options;
  children: ReactNode;
}) {
  const { available, review, change, value } = options;
  const graphics = useRef<HTMLDetailsElement>(null);
  const [custom, setCustom] = useState(false);
  const controls =
    available?.controls.filter(
      (c) =>
        c.group === "picture" &&
        !(available.gamePatches && c.key in (available.matchedPatches ?? {})),
    ) ?? [];
  const levels = available?.quality ?? [];
  const resolution = controls.find((c) => c.key === "resolution");
  const copied = review?.applied.filter((c) => c.group === "picture") ?? [];
  const scale =
    copied.find((c) => c.control === "resolution")?.choice ??
    value.choices.resolution ??
    resolution?.default;
  const factor = resolution?.choices
    .find(([id]) => id === scale)?.[1]
    .replace(" (Original)", "");
  const selected =
    custom || copied.length
      ? undefined
      : controls.every((c) => value.choices[c.key] === undefined)
        ? levels[0]
        : levels.find((level) =>
            controls.every(
              (c) =>
                (value.choices[c.key] ?? c.default) ===
                (level.choices[c.key] ?? c.default),
            ),
          );
  function choose(preset: typeof selected) {
    if (!graphics.current) return;
    graphics.current.open = !preset;
    setCustom(!preset);
    if (!preset) return;
    const choices = { ...value.choices };
    for (const c of controls) delete choices[c.key];
    change({ ...value, choices: { ...choices, ...preset.choices } });
  }
  return (
    <div className="visual-options">
      {levels.length > 0 && (
        <section className="quality">
          <h2>Quality</h2>
          <div className="preset-row" role="group" aria-label="Quality">
            {[...levels, undefined].map((level) => {
              const active = level === selected;
              return (
                <button
                  type="button"
                  key={level?.name ?? "Custom"}
                  disabled={!!level && (!!copied.length || options.checking)}
                  aria-pressed={active}
                  onClick={() => choose(level)}
                >
                  {active && <Check size={16} />}
                  {level?.name ?? "Custom"}
                </button>
              );
            })}
          </div>
          <p aria-live="polite">
            <strong>{factor} resolution</strong>{" "}
            {copied.length
              ? "Using imported graphics settings. Remove them to choose a preset."
              : (selected?.description ?? "Your own graphics settings.")}
          </p>
        </section>
      )}
      {children}
      {controls.length > 0 && (
        <details ref={graphics} className="advanced game-options">
          <summary>
            <ChevronRight size={16} />
            Advanced <small>Game graphics</small>
          </summary>
          <div className="game-fields" onChange={() => setCustom(true)}>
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
    </div>
  );
}
