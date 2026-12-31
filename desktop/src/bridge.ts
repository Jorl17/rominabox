import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getVersion } from "@tauri-apps/api/app";
import type { PatchFile, PatchFormat, PatchGroups } from "./patchFiles";
export { isPatchFile, pickPatches, type PatchFile } from "./patchFiles";
import type { Controls } from "./controls";
import type { Hotkeys, Refusal } from "./hotkeys";
import { SHADER_EXTENSIONS, baseName } from "./shaderFiles";

export const native = isTauri();
export type GameInfo = {
  title: string;
  system: string;
  filename: string;
  size: number;
  source: string;
  matched: boolean;
  catalogName?: string;
  iconPath?: string;
  warnings: string[];
};
export type Picture = { path: string; url: string };
export type PackChoice = { path: string; convertBc7?: boolean };
export type Enhancements = {
  additionalTexturePacks?: PackChoice[];
  patchFiles?: PatchFile[];
  onlyPatchFiles?: boolean;
  gamePatches?: PatchGroups;
  choices: Record<string, string>;
  texturePack?: string;
  convertBc7?: boolean;
  imported?: Imported;
};
type Adapter = "pcsx2" | "libretro";
export const settingsSources = {
  pcsx2: {
    name: "PCSX2",
    installation: true,
    extension: "ini",
    example: "[EmuCore/GS]\nupscale_multiplier = 4",
    compatibility: "[EmuCore]\nEnableGameFixes = true",
  },
  libretro: {
    name: "RetroArch",
    installation: false,
    extension: "opt",
    example: undefined,
    compatibility: undefined,
  },
} satisfies Record<
  Adapter,
  {
    name: string;
    installation: boolean;
    extension: string;
    example?: string;
    compatibility?: string;
  }
>;
export type ImportScope = "picture" | "compatibility";
export type Imported = { adapter: Adapter; values: Record<string, string> };
export type SettingsSource =
  | { kind: "installation"; rom: string; folder?: string; edition?: string }
  | { kind: "file"; path: string };
export type ImportRequest = Pick<OptionQuery, "system" | "target" | "rom"> & {
  selection: Enhancements;
  scope?: ImportScope;
  source?: SettingsSource;
  edits?: string;
};
export type Review = {
  patchFiles?: PatchFile[];
  imported: Imported;
  global: boolean;
  origin: "matched" | "legacy" | "selected" | "notFound" | "unknownDisc" | null;
  applied: {
    key: string;
    label: string;
    value: string;
    patch?: string;
    control?: string;
    choice?: string;
    group: GameOption["group"];
    overrides: boolean;
  }[];
  skipped: { key: string; reason: string }[];
};
export async function pickSettings(adapter: Adapter, directory = false) {
  const path = await open({
    multiple: false,
    directory,
    title: directory
      ? `Choose your ${settingsSources[adapter].name} folder`
      : "Choose game settings",
    filters: directory
      ? undefined
      : [
          {
            name: "Game settings",
            extensions: [settingsSources[adapter].extension],
          },
        ],
  });
  return typeof path === "string" ? path : null;
}
export function importSettings(request: ImportRequest): Promise<Review> {
  if (native) return invoke("import_settings", { request });
  return askWalkthrough(
    "import-settings",
    JSON.stringify(request),
    "Couldn’t read these settings.",
  );
}
export function splitDrop(paths: string[]): Promise<Dropped> {
  if (native) return invoke("split_drop", { paths });
  return askWalkthrough(
    "split-drop",
    new URLSearchParams({ request: JSON.stringify({ paths }) }),
    "Couldn’t read these files.",
  );
}
export function extras(drop: Dropped) {
  return [
    ...(drop.texturePack ? [drop.texturePack] : []),
    ...(drop.additionalTexturePacks ?? []),
    ...(drop.patchFiles ?? []),
  ];
}
export type Dropped = {
  additionalTexturePacks?: string[];
  patchFiles?: string[];
  firmware: string[];
  rom: string | null;
  added: string[];
  texturePack: string | null;
};
export type WindowsContent = {
  layout: "automatic" | "folder";
  installation: "prompt" | "automatic" | "off";
};
export function expectedFolder(request: ExportRequest): Promise<boolean> {
  if (native) return invoke("expected_folder", { request });
  return askWalkthrough(
    "expected-folder",
    JSON.stringify(request),
    "Couldn’t check the game size.",
  );
}

export type GameOption = {
  key: string;
  label: string;
  help: string;
  group: "picture" | "textures" | "compatibility";
  choices: [string, string][];
  default: string;
};
type EditorOptions = {
  edition?: string | null;
  quality: {
    name: string;
    description: string;
    choices: Record<string, string>;
  }[];
  controls: GameOption[];
  settingsImport: Adapter | null;
};
export type Available = EditorOptions & {
  patchFormat?: PatchFormat;
  patchFiles?: PatchFile[];
  defaultPatches?: string[];
  patchControls?: Record<string, string>;
  gamePatches?: PatchGroups;
  matchedPatches?: Record<string, boolean>;
  intelMacsAvailable: boolean;
  textures: {
    acceptsZip: boolean;
    accepts7z: boolean;
    images?: number;
    hasBc7?: boolean;
    conversion?: { suffix: string; warning: string };
  } | null;
};
export type OptionQuery = {
  patchFiles?: string[];
  rom?: string;
  readonly system: string;
  target: ExportTarget;
  intelMacs: boolean;
  bothPlatforms: boolean;
  pack?: { rom: string; path: string };
};

export function enhancements(request: OptionQuery): Promise<Available> {
  if (native) return invoke("enhancements", { request });
  return askWalkthrough(
    "enhancements",
    new URLSearchParams({ request: JSON.stringify(request) }),
    "The game options could not be read.",
  );
}

export function pickTextures(directory: boolean, extensions: string[]) {
  return open({
    multiple: !directory,
    directory,
    title: "Choose HD texture packs",
    filters: directory ? undefined : [{ name: "Texture pack", extensions }],
  });
}

export type ExportRequest = {
  enhancements?: Enhancements;
  windowsContent?: WindowsContent;
  /** Mac and Windows at once, in one zip. */
  bothPlatforms?: boolean;
  rom: string;
  title: string;
  system: string;
  icon: string | null;
  background: string | null;
  /** The background picture drawn in the palette's screen colour. */
  tintBackground: boolean;
  showMenu: boolean;
  includeAchievements: boolean;
  startAtMenu: boolean;
  splash: boolean;
  keepPlayingInBackground: boolean;
  fastForward: boolean;
  video: boolean;
  /** DATA in the game's Options, where the player exports and imports the
   * game's data. */
  gameData: boolean;
  brightness: number;
  contrast: number;
  fastForwardSpeed: number;
  fastForwardHold: boolean;
  autosaveOnQuit: boolean;
  /** Every connected pad plays as player 1. */
  everyPadIsPlayerOne: boolean;
  advancedEmulatorAccess: boolean;
  /** A Mac app also runs on Intel Macs. */
  intelMacs: boolean;
  /** What the author left out of, and added to, the files of the game. */
  files: GameFiles;
  shaders?: ShaderSelection;
  firmware: string[];
  theme: string;
  palette: string;
  menuSounds: string;
  controls: Controls;
  hotkeys: Hotkeys;
  /** The Options entries of the game, or null for those of the design. */
  menuEntries?: string[] | null;
  outputDir: string;
  /** Replace an app already at the destination. Without it we do nothing in
   * the export and fail with `AppExists`. */
  replace?: boolean;
  target: ExportTarget | null;
};
/** The platform of an export, by its name in the backend. */
export type ExportTarget = "macos" | "windows";
/** Our messages about cores in the export, when we fetch any or cannot. */
export type CoreActivity =
  | { kind: "fetching"; downloading: number; updating: number }
  | { kind: "failed"; missing: number };
export type ExportProgress = {
  stage: string;
  fraction: number;
  message: string;
  cores?: CoreActivity;
};
/** A required core is not cached, and we could not download it. */
export class CoreDownloadFailed extends Error {}
/** The stage of that failure in the exporter (`ErrorStage::Cores`). */
const CORES_STAGE = "cores";
/** An app is already where this one would go. We did nothing. */
/** A failure that comes from a bug in ROM-in-a-Box, with the technical
 * details for a bug report. */
export class ExportBug extends Error {
  constructor(
    sentence: string,
    readonly details: string,
  ) {
    super(sentence);
  }
}
export class AppExists extends Error {
  constructor(
    sentence: string,
    readonly app: string,
    readonly folder: string,
  ) {
    super(sentence);
  }
}
/** `ErrorStage::Exists`. */
const EXISTS_STAGE = "exists";
export type ExportResult = {
  appPath: string;
  supportingFolder?: string;
  installedBytes: number;
  runtimeBytes: number;
  contentBytes: number;
};
export async function pickFile(kind: "game" | "image"): Promise<string | null> {
  const path = await open({
    multiple: false,
    directory: false,
    title: kind === "game" ? "Choose a game" : "Choose an image",
    ...(kind === "image"
      ? {
          filters: [
            {
              name: "Images",
              extensions: [
                "png",
                "jpg",
                "jpeg",
                "webp",
                "gif",
                "bmp",
                "tif",
                "tiff",
                "ico",
              ],
            },
          ],
        }
      : {}),
  });
  return typeof path === "string" ? path : null;
}
export async function pickShader(): Promise<string | null> {
  const path = await open({
    multiple: false,
    directory: false,
    title: "Add a shader",
    filters: [{ name: "Shaders", extensions: SHADER_EXTENSIONS }],
  });
  return typeof path === "string" ? path : null;
}
export async function pickFolder(): Promise<string | null> {
  const path = await open({
    directory: true,
    multiple: false,
    title: "Save your game app",
  });
  return typeof path === "string" ? path : null;
}
export function inspectGame(
  path: string,
  online: boolean,
  systemOverride?: string,
  files?: GameFiles,
): Promise<GameInfo> {
  return invoke("inspect_game", { path, online, systemOverride, files });
}
/** A shader file of the author, with the name the player sees in the game. */
export type CustomShader = { name: string; path: string };
/** The filters in a game: the ids of the presets in the shader catalog, the
 * files of the author, and the filter at the start of the game, as an id or
 * the name of a file, or null for none. */
export type ShaderSelection = {
  bundled: string[];
  custom: CustomShader[];
  initial: string | null;
};
/** The ids of the filters we recommend for a game of the console `system`,
 * whose name in the No-Intro catalog is `catalogName` when we identified it. */
export function recommendedFilters(
  system: string,
  catalogName?: string,
): Promise<string[]> {
  if (native)
    return invoke("recommended_filters", {
      system,
      catalogName: catalogName ?? null,
    });
  const query = new URLSearchParams({ system });
  if (catalogName) query.set("catalogName", catalogName);
  return askWalkthrough<{ filters: string[] }>(
    "recommended-filters",
    query,
    "The filters for this console could not be read.",
  ).then((result) => result.filters);
}
// The name of an added shader file, from the engine, as for one without a
// name in a command-line request. The browser walkthrough has no engine, so
// there we show the name of the file.
export function customShaderName(path: string): Promise<string> {
  if (!native) return Promise.resolve(baseName(path));
  return invoke("custom_shader_name", { path });
}
/** What will happen to shaders that will not load, and in the tooltip of the
 * help button beside it, why and what to do about it (`shaders::Warning`). */
export type Warning = { text: string; detail: string };
/** What we show on the Menu step about the author's shaders: the files of
 * those that will not load on a platform, and one warning for each problem
 * on each platform (`shaders::ShaderWarnings`). */
export type ShaderWarnings = { warned: string[]; warnings: Warning[] };
// The browser walkthrough has no desktop shell, so we show none.
export function shaderWarnings(
  selection: ShaderSelection,
): Promise<ShaderWarnings> {
  if (!native) return Promise.resolve({ warned: [], warnings: [] });
  return invoke("shader_warnings", { selection });
}
/** What a file is to the game (content::FileRole). */
export type FileRole =
  | { kind: "game" }
  | { kind: "named" }
  | { kind: "companion"; required: boolean }
  | { kind: "added" };
export type TravelingFile = { name: string; role: FileRole };
/**
 * What the author left out of, and added to, the files of a game, and
 * whether they chose to decompress a compressed disc to include its patches.
 */
export type GameFiles = {
  leftOut: string[];
  added: string[];
  decompress?: boolean;
};
/** Patches for a compressed disc, and the game's size without and with. */
export type Compressed = {
  game: string;
  patches: string[];
  withoutBytes: number;
  withBytes: number;
  included: boolean;
};
export type Traveling = {
  entry: string;
  files: TravelingFile[];
  patches: string[];
  refused: string[];
  added: string[];
  compressed?: Compressed | null;
};
/** The game file, the files copied with it, then the patches applied to it. */
export function travelingNames(traveling: Traveling): string[] {
  return [...traveling.files.map((file) => file.name), ...traveling.patches];
}
/**
 * The browser walkthrough has no desktop shell. In its server we answer
 * `question` with the same CLI command as in the shell, because with a second
 * copy of a rule in the page, the page and the export could disagree.
 */
function askWalkthrough<T>(
  question: string,
  query: URLSearchParams | string,
  unread: string,
): Promise<T> {
  const endpoint = `/__rominabox/${question}`;
  const result =
    typeof query === "string"
      ? fetch(endpoint, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: query,
        })
      : fetch(`${endpoint}?${query}`);
  return result.then(async (response) => {
    if (!response.ok) {
      const body = (await response.json().catch(() => null)) as {
        message?: string;
      } | null;
      // We show this sentence on the page. Replacing it would hide the reason
      // from the exporter and make the drop look like a one-file game.
      const message =
        body && typeof body.message === "string" && body.message
          ? body.message
          : unread;
      throw new Error(message);
    }
    return response.json() as Promise<T>;
  });
}
// We ask with the console, as in the export, because a companion required
// for one console is optional for another. Without it, the Also importing
// line could list files that we do not copy in the export.
export function travelingFiles(
  path: string,
  system: string,
  files?: GameFiles,
): Promise<Traveling> {
  if (native) return invoke("traveling_files", { path, system, files });
  return askWalkthrough(
    "traveling",
    new URLSearchParams({ path, system, files: JSON.stringify(files ?? null) }),
    "The files that travel with this game could not be read.",
  );
}
export const FirmwareNoticeKind = {
  Required: "required",
  Duplicate: "duplicate",
  Unmatched: "unmatched",
  Incompatible: "incompatible",
  Optional: "optional",
  Recommended: "recommended",
  Ready: "ready",
} as const;
export type FirmwareNoticeKind =
  (typeof FirmwareNoticeKind)[keyof typeof FirmwareNoticeKind];
export type FirmwareAssessment = {
  canContinue: boolean;
  notices: { kind: FirmwareNoticeKind; text: string }[];
  files: { name: string; counted: boolean; reason: string | null }[];
};
export function assessFirmware(
  system: string,
  files: string[],
): Promise<FirmwareAssessment> {
  if (native) return invoke("assess_firmware", { system, files });
  const query = new URLSearchParams({ system });
  for (const file of files) query.append("file", file);
  return askWalkthrough(
    "firmware",
    query,
    "What this console needs could not be read.",
  );
}
/** The rule that `hotkeys` would break in the game's menu, with the game's
 * `controls` on `system`, as we would reject it in the export, or null. We
 * check none in the browser preview. */
export function checkHotkeys(
  hotkeys: Hotkeys,
  system: string,
  controls: Controls,
): Promise<Refusal | null> {
  if (!native) return Promise.resolve(null);
  return invoke("check_hotkeys", { hotkeys, system, controls }).then(
    () => null,
    (refusal: Refusal) => refusal,
  );
}
/** The hotkeys at the start of a game for `system`, the same as with
 * `rominabox-cli hotkey-defaults`. */
export function hotkeyDefaults(system: string): Promise<Hotkeys> {
  if (native) return invoke("hotkey_defaults", { system });
  return askWalkthrough<{ hotkeys: Hotkeys }>(
    "hotkey-defaults",
    new URLSearchParams({ system }),
    "The hotkeys for this console could not be read.",
  ).then((result) => result.hotkeys);
}
/**
 * Wait up to `seconds` for a press on a controller, a button or a moved stick
 * or trigger, and return its pad position. Return null on a timeout, when the
 * wait was cancelled, or when we cannot read a controller here (we read none
 * in the browser preview).
 */
export function capturePadPosition(seconds: number): Promise<string | null> {
  if (!native) return Promise.resolve(null);
  return invoke("capture_pad_position", { seconds });
}
export function cancelPadCapture(): Promise<void> {
  return native ? invoke("cancel_pad_capture") : Promise.resolve();
}
/** Files the author adds to a game: companions, patches, anything else. */
export async function pickGameFiles(): Promise<string[]> {
  const files = await open({
    multiple: true,
    directory: false,
    title: "Add files to the game",
  });
  return Array.isArray(files) ? files : files ? [files] : [];
}
export async function pickFirmware(): Promise<string[]> {
  const files = await open({
    multiple: true,
    directory: false,
    title: "Choose BIOS files",
  });
  return Array.isArray(files) ? files : files ? [files] : [];
}
export async function readImage(path: string): Promise<Picture> {
  const bytes = await invoke<number[]>("image_preview", { path });
  return {
    path,
    url: URL.createObjectURL(
      new Blob([new Uint8Array(bytes)], { type: "image/png" }),
    ),
  };
}
export async function menuPreview(
  background: string | null,
  tintBackground: boolean,
  palette: string,
  design: string,
): Promise<string> {
  const bytes = await invoke<number[]>("menu_preview", {
    background,
    tintBackground,
    palette,
    design,
  });
  return URL.createObjectURL(
    new Blob([new Uint8Array(bytes)], { type: "image/png" }),
  );
}
/** Export a game. For a request with both platforms we make it for Mac and
 * Windows, in one zip, and we keep that option out of the game. */
export async function exportGame(
  request: ExportRequest,
): Promise<ExportResult> {
  try {
    return await invoke<ExportResult>("export_game", { request });
  } catch (reason) {
    throw exportFailure(reason);
  }
}
/** One part of the pop-up on Create app (`shaders::NoticeSection`). */
export type NoticeSection = { heading: string | null; warnings: Warning[] };
/** What we ask about on Create app before exporting `request`
 * (`builder::BeforeExport`). In the browser walkthrough nobody can export,
 * so there we ask nothing. */
export async function beforeExport(request: ExportRequest): Promise<{
  notice: NoticeSection[];
  existing: { app: string; folder: string } | null;
}> {
  if (!native) return { notice: [], existing: null };
  const answer = await invoke<{
    notice: NoticeSection[];
    existing: { name: string; folder: string } | null;
  }>("before_export", { request });
  return {
    notice: answer.notice,
    existing: answer.existing && {
      app: answer.existing.name,
      folder: answer.existing.folder,
    },
  };
}
/**
 * The `{stage, sentence}` from the exporter (`export_error::AuthorError`). We
 * write the sentence in the exporter, and here we only pick the failures that
 * have separate controls in the builder.
 */
export function exportFailure(reason: unknown): unknown {
  if (
    typeof reason !== "object" ||
    reason === null ||
    !("stage" in reason) ||
    !("sentence" in reason)
  )
    return reason;
  const { stage, sentence, existing, bug } = reason as {
    stage: string;
    sentence: string;
    existing?: { name: string; folder: string };
    bug?: string;
  };
  if (stage === CORES_STAGE) return new CoreDownloadFailed(sentence);
  if (stage === EXISTS_STAGE && existing)
    return new AppExists(sentence, existing.name, existing.folder);
  if (bug) return new ExportBug(sentence, bug);
  return new Error(sentence);
}
export function cancelExport(): Promise<void> {
  return invoke("cancel_export");
}
/** The platform we export for on this machine, or null where we cannot. */
export function exportTarget(): Promise<ExportTarget | null> {
  return invoke("export_target");
}
/** Whether a new game also runs on Intel Macs: true for a builder on an
 * Intel Mac. In the browser preview it is null, and the declared default
 * applies. */
export function intelMacsDefault(): Promise<boolean | null> {
  if (!native) return Promise.resolve(null);
  return invoke("intel_macs_default");
}
export function defaultDestination(): Promise<string> {
  return invoke("default_destination");
}
export function reveal(path: string): Promise<void> {
  return revealItemInDir(path);
}
/** Call `callback` when someone chooses About in the macOS menu bar. */
export function onAboutRequested(callback: () => void) {
  return listen("about-requested", () => callback());
}
export function onExportProgress(callback: (value: ExportProgress) => void) {
  return listen<ExportProgress>("export-progress", (e) => callback(e.payload));
}
export function onNativeDrop(
  callback: (paths: string[], position: { x: number; y: number }) => void,
  hover: (value: boolean) => void,
) {
  return getCurrentWindow().onDragDropEvent(async (e) => {
    if (e.payload.type === "drop") {
      hover(false);
      const scale = await getCurrentWindow().scaleFactor();
      callback(e.payload.paths, {
        x: e.payload.position.x / scale,
        y: e.payload.position.y / scale,
      });
    } else hover(e.payload.type === "over" || e.payload.type === "enter");
  });
}

export type ProjectArchiveResult = {
  archivePath: string;
  archiveBytes: number;
};
export type OpenProject = {
  settings: Omit<ExportRequest, "outputDir">;
  extractionDir: string;
};
export async function pickProjectSave(title: string): Promise<string | null> {
  return save({
    title: "Save project — includes game and artwork",
    defaultPath: `${title.replace(/[\\/:*?"<>|]/g, "-")}.rominabox`,
    filters: [
      {
        name: "ROM-in-a-Box project (includes ROM)",
        extensions: ["rominabox"],
      },
    ],
  });
}
export async function pickProjectOpen(): Promise<string | null> {
  const path = await open({
    title: "Open project",
    multiple: false,
    directory: false,
    filters: [{ name: "ROM-in-a-Box project", extensions: ["rominabox"] }],
  });
  return typeof path === "string" ? path : null;
}
export function saveProject(
  archivePath: string,
  settings: ExportRequest,
): Promise<ProjectArchiveResult> {
  return invoke("save_project", { request: { archivePath, settings } });
}
export function openProject(archivePath: string): Promise<OpenProject> {
  return invoke("open_project", { archivePath });
}
/** One component of the builder and its games, as listed in the bundled
 * licence index. `file` is the name of its licence text. */
export type Component = {
  group:
    "native" | "cores" | "data" | "fonts" | "crates" | "npm" | "toolchains";
  title: string;
  version: string;
  licence: string;
  file: string;
  /** A copyright notice to show under the title, for ROM-in-a-Box itself. */
  copyright?: string;
};
/** Every component, for the About dialog: the bundled index in the app, the
 * repository's in the browser preview. */
export function aboutComponents(): Promise<Component[]> {
  if (native) return invoke("about_components");
  return fetch("/licenses/index.json").then((response) =>
    response.ok ? response.json() : [],
  );
}
export function licenceText(file: string): Promise<string> {
  if (native) return invoke("licence_text", { file });
  return fetch(`/licenses/${file}`).then((response) => response.text());
}
/** The builder's version; empty in the browser preview. */
export function appVersion(): Promise<string> {
  return native ? getVersion() : Promise.resolve("");
}
/** ROM-in-a-Box's web address, in the browser. */
export function openBugReport(): Promise<void> {
  if (native) return invoke("open_bug_report");
  window.open(__BUG_REPORTS__, "_blank", "noopener");
  return Promise.resolve();
}
export function openWebsite(): Promise<void> {
  if (native) return invoke("open_website");
  window.open(__WEBSITE__, "_blank", "noopener");
  return Promise.resolve();
}
/** A newer builder (`updates::UpdateOffer`). When it is not `installable`
 * where the builder is, we open the website to download it. */
export type BuilderUpdate = {
  version: string;
  notes: string | null;
  installable: boolean;
};
/** The newer builder, if there is one. The browser preview has none. */
export function checkBuilderUpdate(): Promise<BuilderUpdate | null> {
  if (!native) return Promise.resolve(null);
  return invoke("builder_update_check");
}
/** Download and install the newer builder, then start it. We call
 * `onProgress` with the bytes received and the size, when it is known. */
export function installBuilderUpdate(
  onProgress: (received: number, total: number | null) => void,
): Promise<void> {
  const progress = new Channel<{ received: number; total: number | null }>();
  progress.onmessage = ({ received, total }) => onProgress(received, total);
  return invoke("builder_update_install", { progress });
}

/** What a game's manifest says about it (`game_data::Game`). */
export type DataGame = {
  identity: string;
  title: string;
  system: string;
  console: string;
  content: string;
  app: string;
  madeWith: string;
  playerFiles: string[];
};
/** A game on this computer (`game_library::InstalledGame`). */
export type InstalledGame = DataGame & {
  icon: string | null;
  appPresent: boolean;
  editable?: boolean;
  running: boolean;
  /** The name we suggest for an export of its data alone, as in its menu. */
  fileName: string;
  data: string;
};
/** A game in a backup, and whether it is on this computer. */
export type BackupGame = DataGame & { here: boolean };
/** Whether a backup can go into a game (`game_data::Check`). */
export type DataCheck =
  | { kind: "sameGame" }
  | { kind: "otherGame"; detail: DataGame }
  | { kind: "refused"; detail: string };
export type BulkImport = {
  imported: DataGame[];
  notHere: DataGame[];
  refused: { game: DataGame; reason: string }[];
};
/** A game of the browser preview, which has no computer's games to list. */
function previewGame(
  identity: string,
  title: string,
  console: string,
  appPresent: boolean,
  folder: string,
): InstalledGame {
  return {
    identity,
    title,
    system: "",
    console,
    content: title,
    app: `${folder}\\${title}.exe`,
    madeWith: "",
    playerFiles: [],
    icon: null,
    appPresent,
    running: false,
    fileName: `${title} data.zip`,
    data: "",
  };
}
/** The games on this computer, or in the browser preview three examples:
 * one whose app is gone and two that are installed, one in a short path and
 * one in a long one. */
export function games(): Promise<InstalledGame[]> {
  if (native) return invoke("games");
  return Promise.resolve([
    previewGame(
      "000000000000000000000001",
      "Hotkey Isolation",
      "Mega Drive / Genesis",
      false,
      "C:\\Users\\you\\Downloads\\ROM-in-a-Box",
    ),
    previewGame(
      "000000000000000000000002",
      "Sonic 3 & Knuckles",
      "Mega Drive / Genesis",
      true,
      "C:\\Games",
    ),
    previewGame(
      "000000000000000000000003",
      "Sonic Advance",
      "Game Boy Advance",
      true,
      "C:\\Users\\you\\OneDrive - A Company With A Long Name\\Documents\\Emulation\\Game Boy Advance\\Platformers\\ROM-in-a-Box exports",
    ),
  ]);
}
/** Export the data of the games `identities`, or of every game, to `zip`. */
export function exportGameData(
  identities: string[] | null,
  zip: string,
): Promise<DataGame[]> {
  if (!native) return Promise.resolve([]);
  return invoke("game_data_export", { identities, zip });
}
export function openGameData(zip: string): Promise<BackupGame[]> {
  return native ? invoke("game_data_open", { zip }) : Promise.resolve([]);
}
export function checkGameData(
  zip: string,
  which: number,
  identity: string,
): Promise<DataCheck> {
  if (!native) return Promise.resolve({ kind: "sameGame" });
  return invoke("game_data_check", { zip, which, identity });
}
export function importGameData(
  zip: string,
  which: number,
  identity: string,
): Promise<void> {
  if (!native) return Promise.resolve();
  return invoke("game_data_import", { zip, which, identity });
}
export function importAllGameData(zip: string): Promise<BulkImport> {
  if (!native)
    return Promise.resolve({ imported: [], notHere: [], refused: [] });
  return invoke("game_data_import_all", { zip });
}
export function removeGameData(identity: string): Promise<void> {
  return native ? invoke("game_data_remove", { identity }) : Promise.resolve();
}
/** Delete a game's saves, states, memory cards, controls and settings, and
 * keep the game. */
export function resetGameData(identity: string): Promise<void> {
  return native ? invoke("game_data_reset", { identity }) : Promise.resolve();
}
/** Delete a game's app and all of its data. */
export function uninstallGame(identity: string): Promise<void> {
  return native ? invoke("game_uninstall", { identity }) : Promise.resolve();
}
export { beginCoreUpdates, updateCore, type CoreUpdate } from "./coreUpdates";
/** Build the game `identity` again from its recipe with the builder's engine. */
export function updateEngine(identity: string): Promise<void> {
  return native
    ? invoke("game_update_engine", { identity })
    : Promise.resolve();
}
export type PlayerSettings = {
  revision: string;
  target: ExportTarget;
  choices: Enhancements["choices"];
  defaults: Enhancements["choices"];
  options: EditorOptions;
};
export function gameSettings(identity: string): Promise<PlayerSettings> {
  return invoke("game_settings", { identity });
}
export function saveGameSettings(
  identity: string,
  revision: string,
  choices: Enhancements["choices"],
): Promise<void> {
  return invoke("save_game_settings", { identity, revision, choices });
}

export function playGame(identity: string): Promise<void> {
  return native ? invoke("game_play", { identity }) : Promise.resolve();
}
export async function pickDataSave(name: string): Promise<string | null> {
  return save({
    title: "Export game data",
    defaultPath: name,
    filters: [{ name: "Zip", extensions: ["zip"] }],
  });
}
export async function pickDataOpen(): Promise<string | null> {
  const path = await open({
    title: "Import game data",
    multiple: false,
    directory: false,
    filters: [{ name: "Zip", extensions: ["zip"] }],
  });
  return typeof path === "string" ? path : null;
}
