# Saved authoring projects

In the shared Rust engine we save authoring work as a versioned ZIP archive (`.rominabox`, format version 3). It contains `manifest.json` and the files listed in the manifest: the game's files under `content/`, its patches, HD textures in separate folders starting with `content/texture-pack/`, any firmware under `firmware/`, custom shader files, and the icon and background under `assets/`. The manifest contains the portable authoring choices. It leaves out the output folder, the runtime kit, the core path, caches, saves, credentials and anything else that belongs to one computer.

`project-save` and `project-open` are commands of `rominabox-cli`, with JSON requests and JSON Lines results. We refuse to save over an existing archive. To open a project, you give a new extraction folder, whose parent must exist, and the settings in the result have paths into that extracted copy. When loading, we refuse path traversal, symbolic links, files not listed in the manifest, unsupported format versions, more than 65,536 entries, a manifest over 16 MiB, a game file over 8 GiB, a picture over 32 MiB and more than about 10 GiB of content in all. We limit what we actually read and check the extracted sizes instead of the sizes in the ZIP headers.

We keep the original disc in the project even if we compress it for a Windows export. We copy files as streams and store them without ZIP compression, so large disc images stay within bounds and the size of the archive is predictable. We write a save beside its destination and then publish it with a hard link, which never replaces an existing archive. Saving therefore needs a file system with hard links. We remove the staged copy once the archive is published.

## Game settings on the command line

Pass one JSON object on standard input to each [CLI command](../README.md#command-line). For example, save this request as `game.json`, adjust the paths and run `rominabox-cli export < game.json` in a shell with input redirection.

```json
{
  "rom": "Adventure.iso",
  "title": "Adventure",
  "system": "ps2",
  "target": "windows",
  "outputDir": ".",
  "firmware": ["bios.bin"],
  "enhancements": {
    "choices": {"resolution": "4", "widescreen": "enabled"},
    "texturePack": "Adventure.zip",
    "additionalTexturePacks": [{"path":"Interface.7z","convertBc7":true}]
  },
  "windowsContent": {"layout": "automatic", "installation": "prompt"}
}
```

With `rominabox-cli expected-folder < game.json` you can estimate the Windows layout without downloading anything or converting a disc. At export check `result.supportingFolder` for the actual folder name. If absent, the game needs no separate folder.

- List packs in order. The last pack supplying an image wins. Set `convertBc7` on the main selection for the first pack or on an additional pack for that pack alone.
- Omit `enhancements` to use the normal settings without a pack. Run `enhancements` with `system` and `target` to see the keys and values for a game. Add `"pack": {"rom":"Adventure.iso","path":"Adventure.zip"}` to that query to check a pack.
- Omit `windowsContent` to get the defaults above, including in older version 3 projects. Set `layout` to `folder` to use a folder regardless of size. For games with a folder, `installation` can be `prompt` (ask once), `automatic` (move the files on first launch) or `off` (leave them beside the program). These choices have no effect on a Mac app.

## Importing settings

To preview compatible PCSX2 settings for one disc, pass this request to `rominabox-cli import-settings`.

```json
{
  "system": "ps2",
  "target": "windows",
  "source": {"kind": "installation", "rom": "Adventure.iso"}
}
```

We read `inis/PCSX2.ini` under `PCSX2` in Documents on Windows or `~/Library/Application Support/PCSX2` on macOS. To use a different installation, add `folder` to `source`. We honour `portable.txt` there and the configured game settings directory. We apply global settings first, then the matching `<serial>_<checksum>.ini` or the older `<checksum>.ini` if available. We identify the disc by the boot executable and its checksum. If we cannot identify it, you can still review the global settings.

To read just one INI, use `"source": {"kind":"file","path":"Game.ini"}`. For consoles with `settingsImport` set to `libretro`, choose a `.opt` file instead. You can include the current `enhancements` as `selection` and provide settings text as `edits` to apply last.

Review `result.applied` and `result.skipped`. To accept the import, put `result.imported` in `enhancements.imported` in the export or project settings. Imported values take precedence over matching choices. We store only supported settings. We never include the source preferences file, paths from it or account details.

For PlayStation 2, include `rom` in the `enhancements` query. The `defaultPatches` names apply when you omit `gamePatches`. The `gamePatches` result gives the edition and its built-in patch groups. To select groups, copy the edition and the chosen names to `enhancements.gamePatches`. Use the separate widescreen and deinterlacing controls for those two options. The builder checks the edition and names again at export. Imported patch choices take precedence for the groups they name.

Pass `patchFiles` as a list of .pnach paths to the `enhancements` query, or use `import-settings` with an installation to find matching files. Copy the returned `patchFiles` snapshots to `enhancements.patchFiles`. Each snapshot includes the source text, edition and section names. Edit `enabled` and `useUnlabelled` to choose sections. Set `onlyPatchFiles` to true to exclude optional built-in patches. Projects keep the full snapshots. Exported games keep only selected commands.
