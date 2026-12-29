import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

function cliBinary(): string {
  // Executables end in .exe on Windows and have no suffix on POSIX systems.
  const name =
    process.platform === "win32" ? "rominabox-cli.exe" : "rominabox-cli";
  const roots: string[] = [];
  if (process.env.CARGO_TARGET_DIR) roots.push(process.env.CARGO_TARGET_DIR);
  const here = dirname(fileURLToPath(import.meta.url));
  roots.push(resolve(here, "../target"));
  for (const root of roots) {
    for (const profile of ["debug", "release"]) {
      const candidate = join(root, profile, name);
      if (existsSync(candidate)) return candidate;
    }
  }
  throw new Error(
    "rominabox-cli is not built, so the builder cannot ask whether a BIOS is required",
  );
}

/** The result of `rominabox-cli command` for `request`. */
export function cliResult<T>(command: string, request: object): T {
  const { stdout, stderr, status, error } = spawnSync(cliBinary(), [command], {
    input: JSON.stringify(request),
    encoding: "utf8",
  });
  if (error) throw error;
  const line = stdout
    .trim()
    .split("\n")
    .find((row: string) => row.startsWith("{"));
  if (!line) throw new Error(stderr || stdout);
  const parsed = JSON.parse(line) as {
    type: string;
    result?: T;
    message?: string;
  };
  if (status !== 0 || parsed.type !== "result" || parsed.result === undefined) {
    throw new Error(parsed.message || stdout);
  }
  return parsed.result;
}
