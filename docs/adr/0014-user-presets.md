---
status: accepted (built)
---

# User presets are JSON files in a per-user folder, next to the factory presets

Users can save the current settings as a preset of their own, load it later from the same **Preset** menu as the factory presets ([ADR 0011](0011-factory-presets.md)), and delete it. The design is the one [Open Lo-fi](https://github.com/hamelatoire-plugins/open-lofi) settled on in its ADR 0016, and the code is the same: `src/user_presets.rs` is copied unchanged from open-lofi, since the Hamelatoire plugins share no crate. Its header and tests refer to open-lofi's numbering, so read open-lofi's ADR 0016 for the reasons behind it. What is specific to Open Phaser is only what the plugin passes in: its name, its CLAP ID (`com.hamelatoire.phaser`), the parameters a preset leaves alone (`presets::KEPT`, which is Output) and its factory presets.

## Where the files go

One file per preset, `<name>.json`, in:

| System  | Folder                                                     |
| ------- | ---------------------------------------------------------- |
| Windows | `Documents\Hamelatoire\Open Phaser\Presets`                |
| Linux   | `~/Documents/Hamelatoire/Open Phaser/Presets` (the XDG documents folder, else `~/.local/share`) |
| macOS   | `~/Library/Audio/Presets/Hamelatoire/Open Phaser/Presets`  |

The Folder button in the menu opens it in the file manager. A preset is shared by sending its file.

## The file

```json
{
  "format": 1,
  "plugin": "com.hamelatoire.phaser",
  "name": "My Swirl",
  "values": { "stages": 1.0, "sync": 0.0, "rate": 0.4, "mix": 0.5, "feedback": 0.2, "...": "..." }
}
```

`values` has every parameter by its `#[id]`, in plain units (the units the knobs show, switches as 0 or 1, choices by their index), like the factory presets. A file dropped in another plugin's folder is skipped because its `plugin` ID doesn't match.

## Compatibility and behaviour

- Unknown IDs are ignored; missing IDs go back to their default. Unreadable, wrong-typed, newer-format or other-plugin files are skipped, and the menu counts them. Nothing panics on a bad file.
- Loading goes through the host (`GuiContext`), one gesture per parameter, so it can be undone and automated. Output is saved in the file but left where it is on loading, the same rule as the factory presets.
- The menu shows the selected user preset's name while every parameter matches it, then the factory preset that matches, then "Custom". The selected user preset's name is saved with the session as the `user-preset` persist key, so it survives closing the editor and reopening the project. Only the GUI thread writes it, and `process` never reads it.
- Save asks for a name and asks before replacing an existing file. The file is written to a temporary file and renamed, so a failed write never leaves half a preset. Delete asks first.
- All file access is on the GUI thread. The audio thread never touches it.

## Considered Options

- **The host's own preset system:** differs per host and format and doesn't move between hosts (ADR 0011).
- **Normalized values:** a range change would silently turn saved presets into different sounds.
- **A shared crate:** the plugins are separate repositories; a copied file with its tests keeps each one building alone.

## Consequences

- `user_presets.rs` is copied, so a fix to it has to be copied to every plugin. Don't edit the copy here.
- The `user-preset` persist key is permanent, like the parameter IDs (AGENTS.md).
- Changing `Plugin::NAME` moves the presets folder; don't, or move the files.
