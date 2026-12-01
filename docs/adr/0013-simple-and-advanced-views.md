---
status: accepted (built)
---

# Simple and advanced views

The window has two views, picked with SIMPLE and ADVANCED at the top, beside the Preset menu, which works the same in both:

- **Simple** (the default) shows Rate (or the synced rate) with its Hz/Sync switch and Depth under Modulation, Stages and Feedback under Phaser, and Mix and Output. These are what you reach for while playing: how fast, how far, how many notches, how sharp, how much.
- **Advanced** adds the LFO's Shape (Sine or Tri), the Stereo offset and the Center of the sweep.

Center stays out of the simple view because Depth and Stages already move the notches around, and its default (800 Hz) sits in the middle of the range, where most material wants it. Shape and Stereo are set-and-forget colour.

The graphs, meters and window size are the same in both views. The simple view's sections are narrower, so its knobs spread out across the same row.

The view only changes what's drawn. Every parameter stays the same in both views: hidden ones keep their values, keep shaping the sound, and stay automatable. Parameter IDs don't change, and switching views never changes the audio.

When a control the simple view hides is away from its default, the simple view says so in orange at the bottom of the Modulation section ("Also set in Advanced: Shape, Center"). Clicking that line opens the advanced view. `PhaserParams::hidden_changes` decides what counts. Nearly every factory preset sets the shape, center or stereo offset, so the line shows after most presets. That is intended: those presets do use the hidden controls.

The view is saved with the session in a `#[persist = "advanced_view"]` field, not a parameter, so hosts don't list it among the automatable parameters.

## Considered Options

- **Hide the advanced controls behind a collapsible panel that grows the window:** hosts handle a plugin resizing itself unevenly, and the window size is the user's choice.
- **Reset the hidden controls when switching to simple:** switching views would change the sound, and switching back would lose settings.
- **A parameter for the view:** it would show up in the host's automation list, and automating a view makes no sense.
- **Center in the simple view instead of Stages:** Stages changes how many notches there are, which is the phaser's biggest change of character; Center only moves them.

## Consequences

- `advanced_view` is a saved identity like the parameter IDs: renaming it resets every saved session to the simple view.
- A new control has to be put in one view or the other. If it goes in the advanced view only, add it to `hidden_changes`.
- `simple_view_flags_hidden_controls_that_shape_the_sound` and `the_view_is_saved_with_the_session` cover the warning and the saving. How the views look still needs checking in a host or the standalone.
- This follows the same pattern as the rest of the plugin family (open-compressor's ADR 0012).
