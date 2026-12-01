//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index). Any parameter a preset leaves out goes back to its default, so applying a
//! preset always lands on the same sound. The editor applies them through the host like any
//! other knob move, so they're undoable and automatable, and it shows a preset's name for as
//! long as every parameter still matches it.

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

// Stages: index 0 is 2 stages up to 5 for 12 (see `StagesParam`). Shape: 0 Sine, 1 Triangle.
// Division: 2 is 2 bars, 5 is 1/2, 11 is 1/8 (see `DivisionParam`).
pub const PRESETS: [Preset; 10] = [
    Preset {
        name: "Gentle Sweep",
        description: "Four stages drifting slowly with no feedback: a soft, airy movement for anything",
        values: &[
            ("stages", 1.0), ("sync", 0.0), ("rate", 0.3), ("shape", 0.0), ("depth", 0.5), ("center", 700.0),
            ("feedback", 0.0), ("stereo", 90.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Vintage Swirl",
        description: "The classic four-stage guitar phaser, with a little feedback for a vocal, liquid tone",
        values: &[
            ("stages", 1.0), ("sync", 0.0), ("rate", 0.5), ("shape", 0.0), ("depth", 0.6), ("center", 800.0),
            ("feedback", 0.35), ("stereo", 60.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Jet Sweep",
        description: "Twelve stages with strong feedback on a very slow triangle: a long, whooshing take-off",
        values: &[
            ("stages", 5.0), ("sync", 0.0), ("rate", 0.08), ("shape", 1.0), ("depth", 0.8), ("center", 1_000.0),
            ("feedback", 0.7), ("stereo", 30.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Funky Keys",
        description: "A resonant sweep locked to half notes, for clavinet, electric piano and rhythm guitar",
        values: &[
            ("stages", 1.0), ("sync", 1.0), ("division", 5.0), ("shape", 0.0), ("depth", 0.55), ("center", 1_200.0),
            ("feedback", 0.45), ("stereo", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Eighth Pulse",
        description: "A quick triangle sweep on every eighth note that makes sustained parts throb in time",
        values: &[
            ("stages", 2.0), ("sync", 1.0), ("division", 11.0), ("shape", 1.0), ("depth", 0.4), ("center", 1_500.0),
            ("feedback", 0.5), ("stereo", 90.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Two-Bar Drift",
        description: "Ten stages rising and falling over two bars, the channels apart, for pads and long chords",
        values: &[
            ("stages", 4.0), ("sync", 1.0), ("division", 2.0), ("shape", 0.0), ("depth", 0.9), ("center", 700.0),
            ("feedback", 0.55), ("stereo", 120.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Wide Pad",
        description: "The channels sweep in opposite directions, so a pad or synth moves around the stereo field",
        values: &[
            ("stages", 2.0), ("sync", 0.0), ("rate", 0.15), ("shape", 0.0), ("depth", 0.7), ("center", 600.0),
            ("feedback", 0.2), ("stereo", 180.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Hollow Tube",
        description: "Negative feedback through eight stages: a hollow, nasal sweep without the ringing peaks",
        values: &[
            ("stages", 3.0), ("sync", 0.0), ("rate", 0.6), ("shape", 1.0), ("depth", 0.5), ("center", 900.0),
            ("feedback", -0.6), ("stereo", 90.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Bass Phase",
        description: "A shallow, low sweep with the channels together, to move a bass line without thinning it",
        values: &[
            ("stages", 1.0), ("sync", 0.0), ("rate", 0.25), ("shape", 0.0), ("depth", 0.35), ("center", 250.0),
            ("feedback", 0.25), ("stereo", 0.0), ("mix", 0.4),
        ],
    },
    Preset {
        name: "Underwater Vibrato",
        description: "Fully wet and fast: no notches, just a wobbling pitch, as if heard from under the surface",
        values: &[
            ("stages", 2.0), ("sync", 0.0), ("rate", 5.0), ("shape", 0.0), ("depth", 0.25), ("center", 1_000.0),
            ("feedback", 0.0), ("stereo", 0.0), ("mix", 1.0),
        ],
    },
];

/// The parameters a preset doesn't set itself, which stay where the user put them. Only the
/// output level: a phaser's mix is part of its sound (50% makes the deepest notches, fully wet
/// is vibrato), so presets set it (ADR 0011).
pub const KEPT: [&str; 1] = ["output"];

impl Preset {
    /// The normalized value this preset gives the parameter, or `None` for one it keeps.
    ///
    /// # Safety
    ///
    /// `param` must point into parameters that are still alive.
    pub unsafe fn target(&self, id: &str, param: ParamPtr) -> Option<f32> {
        if KEPT.contains(&id) {
            return None;
        }
        unsafe {
            Some(match self.values.iter().find(|(i, _)| *i == id) {
                Some(&(_, plain)) => param.preview_normalized(plain),
                None => param.default_normalized_value(),
            })
        }
    }

    /// Whether every parameter matches this preset.
    pub fn matches(&self, params: &dyn Params) -> bool {
        params.param_map().into_iter().all(|(id, ptr, _)| unsafe {
            self.target(&id, ptr).is_none_or(|t| (ptr.unmodulated_normalized_value() - t).abs() < 1e-4)
        })
    }

    /// Sets every parameter through the host, as one gesture per parameter.
    pub fn apply(&self, params: &dyn Params, gui: &GuiContext) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = self.target(&id, ptr) {
                    gui.raw_begin_set_parameter(ptr);
                    gui.raw_set_parameter_normalized(ptr, t);
                    gui.raw_end_set_parameter(ptr);
                }
            }
        }
    }
}

/// The preset the parameters match, if any.
pub fn current(params: &dyn Params) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.matches(params))
}
