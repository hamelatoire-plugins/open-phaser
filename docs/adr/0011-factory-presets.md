---
status: accepted (built)
---

# Factory presets set every parameter but the output, through the host

A blank phaser asks a lot of someone who just wants a classic guitar swirl or a slow jet sweep, so the editor's header has a **Preset** menu with ten factory presets across the stage counts, free and synced rates (ADR 0005) and positive and negative feedback: Gentle Sweep, Vintage Swirl, Jet Sweep, Funky Keys, Eighth Pulse, Two-Bar Drift, Wide Pad, Hollow Tube, Bass Phase and Underwater Vibrato. They live in `src/presets.rs` as lists of parameter values by ID, in plain units, and follow the same design as the other plugins in the family:

- **A preset sets every parameter except the kept ones.** One it doesn't list goes back to its default, so a preset always lands on the same sound whatever came before. The only kept parameter is **Output**: the level after the mix is about the track, not the sound. A phaser's **Mix** is part of its sound (50% makes the deepest notches, fully wet has no notches and is a vibrato), so presets set it.
- **Presets go through the host.** Applying one begins, sets and ends a gesture on each parameter through the `GuiContext`, exactly like turning the knobs, so the host records it for undo and automation and saves it with the session.
- **The menu shows the matching preset or "Custom".** It compares every non-kept parameter with each preset on every frame. Once a knob moves away from the preset, the menu reads "Custom". Nothing is stored about which preset was picked, so there's no state to get out of step with the knobs.

## Considered Options

- **The host's own preset system (VST3 programs, CLAP preset discovery):** each host handles these differently, and some not at all. A menu in the editor works the same everywhere.
- **Keeping Mix as well as Output:** what most effects do, but the vibrato preset would then need the user to turn Mix up by hand.
- **Setting the parameters directly without the host:** not undoable, and the host wouldn't know the parameters changed.

## Consequences

- A preset names parameters by `#[id]` and choices by index, so a renamed ID or reordered enum breaks it; `presets_name_real_parameters_in_range` catches IDs and values out of range along with duplicate names, and `nan_free_through_every_preset` runs each one through the engine.
- Applying a preset is one undo step per parameter in hosts that don't group gestures.
- The presets use generic names only; don't name them after products or brands.
- New presets go at the end of `PRESETS`; their order is the menu's order.
- The same menu also lists the user's own presets, saved as files; they follow the same Output rule and are described in [ADR 0014](0014-user-presets.md).
