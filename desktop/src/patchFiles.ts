import { open } from "@tauri-apps/plugin-dialog";

const formats = {
  pnach: "PCSX2 patches",
  cht: "RetroArch codes",
};

export type PatchFormat = keyof typeof formats;
export type PatchGroups = { edition: string; groups: string[] };
export type PatchFile = {
  name: string;
  edition: string;
  text: string;
  groups: string[];
  enabled: string[];
  unlabelled: boolean;
  useUnlabelled: boolean;
};

export function isPatchFile(path: string) {
  const lower = path.toLowerCase();
  return Object.keys(formats).some((format) => lower.endsWith("." + format));
}

export function pickPatches(format: PatchFormat = "pnach") {
  return open({
    multiple: true,
    title: "Choose patch files",
    filters: [{ name: formats[format], extensions: [format] }],
  });
}
