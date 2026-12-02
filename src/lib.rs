use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

mod editor;
pub mod lfo;
pub mod phaser;
pub mod presets;
pub mod user_presets;

use lfo::{Division, Rate, Shape};
use phaser::{BlockSettings, Phaser, SampleSettings, MAX_CENTER_HZ, MAX_CHANNELS, MAX_FEEDBACK, MIN_CENTER_HZ};

/// The meters' floor, in dB.
pub const FLOOR_DB: f32 = -120.0;

pub fn gain_to_db(gain: f32) -> f32 {
    if gain > 0.0 {
        (20.0 * gain.log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The peak of each input and output channel since the editor last read it, in dB. The
    /// editor swaps them back to the floor, so peaks between frames aren't lost.
    pub input_peak: [AtomicF32; MAX_CHANNELS],
    pub output_peak: [AtomicF32; MAX_CHANNELS],
    /// Each channel's swept corner frequency at the end of the last block.
    pub corner_hz: [AtomicF32; MAX_CHANNELS],
    /// The left channel's LFO phase, 0 to 1.
    pub phase: AtomicF32,
    pub sample_rate: AtomicF32,
    pub channels: AtomicUsize,
    /// The host's tempo, or 0 when it gives none.
    pub tempo: AtomicF32,
    pub playing: AtomicBool,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            input_peak: std::array::from_fn(|_| AtomicF32::new(FLOOR_DB)),
            output_peak: std::array::from_fn(|_| AtomicF32::new(FLOOR_DB)),
            corner_hz: std::array::from_fn(|_| AtomicF32::new(800.0)),
            phase: AtomicF32::new(0.0),
            sample_rate: AtomicF32::new(48_000.0),
            channels: AtomicUsize::new(2),
            tempo: AtomicF32::new(0.0),
            playing: AtomicBool::new(false),
        }
    }
}

fn store_max(atomic: &AtomicF32, value: f32) {
    if value > atomic.load(Ordering::Relaxed) {
        atomic.store(value, Ordering::Relaxed);
    }
}

/// The number of all-pass stages: even, so each pair makes one notch (ADR 0003).
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagesParam {
    #[id = "2"]
    #[name = "2"]
    Two,
    #[id = "4"]
    #[name = "4"]
    Four,
    #[id = "6"]
    #[name = "6"]
    Six,
    #[id = "8"]
    #[name = "8"]
    Eight,
    #[id = "10"]
    #[name = "10"]
    Ten,
    #[id = "12"]
    #[name = "12"]
    Twelve,
}

impl StagesParam {
    pub fn stages(self) -> usize {
        2 * (self as usize + 1)
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeParam {
    #[id = "sine"]
    #[name = "Sine"]
    Sine,
    #[id = "triangle"]
    #[name = "Triangle"]
    Triangle,
}

impl ShapeParam {
    pub fn shape(self) -> Shape {
        match self {
            Self::Sine => Shape::Sine,
            Self::Triangle => Shape::Triangle,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DivisionParam {
    #[id = "8bar"]
    #[name = "8 bars"]
    Bars8,
    #[id = "4bar"]
    #[name = "4 bars"]
    Bars4,
    #[id = "2bar"]
    #[name = "2 bars"]
    Bars2,
    #[id = "1bar"]
    #[name = "1 bar"]
    Bar1,
    #[id = "2d"]
    #[name = "1/2 dotted"]
    HalfDotted,
    #[id = "2"]
    #[name = "1/2"]
    Half,
    #[id = "2t"]
    #[name = "1/2 triplet"]
    HalfTriplet,
    #[id = "4d"]
    #[name = "1/4 dotted"]
    QuarterDotted,
    #[id = "4"]
    #[name = "1/4"]
    Quarter,
    #[id = "4t"]
    #[name = "1/4 triplet"]
    QuarterTriplet,
    #[id = "8d"]
    #[name = "1/8 dotted"]
    EighthDotted,
    #[id = "8"]
    #[name = "1/8"]
    Eighth,
    #[id = "8t"]
    #[name = "1/8 triplet"]
    EighthTriplet,
    #[id = "16d"]
    #[name = "1/16 dotted"]
    SixteenthDotted,
    #[id = "16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "16t"]
    #[name = "1/16 triplet"]
    SixteenthTriplet,
    #[id = "32d"]
    #[name = "1/32 dotted"]
    ThirtySecondDotted,
    #[id = "32"]
    #[name = "1/32"]
    ThirtySecond,
    #[id = "32t"]
    #[name = "1/32 triplet"]
    ThirtySecondTriplet,
}

impl DivisionParam {
    pub fn division(self) -> Division {
        use DivisionParam as D;
        match self {
            D::Bars8 => Division::Bars8,
            D::Bars4 => Division::Bars4,
            D::Bars2 => Division::Bars2,
            D::Bar1 => Division::Bar1,
            D::HalfDotted => Division::HalfDotted,
            D::Half => Division::Half,
            D::HalfTriplet => Division::HalfTriplet,
            D::QuarterDotted => Division::QuarterDotted,
            D::Quarter => Division::Quarter,
            D::QuarterTriplet => Division::QuarterTriplet,
            D::EighthDotted => Division::EighthDotted,
            D::Eighth => Division::Eighth,
            D::EighthTriplet => Division::EighthTriplet,
            D::SixteenthDotted => Division::SixteenthDotted,
            D::Sixteenth => Division::Sixteenth,
            D::SixteenthTriplet => Division::SixteenthTriplet,
            D::ThirtySecondDotted => Division::ThirtySecondDotted,
            D::ThirtySecond => Division::ThirtySecond,
            D::ThirtySecondTriplet => Division::ThirtySecondTriplet,
        }
    }
}

#[derive(Params)]
pub struct PhaserParams {
    #[id = "stages"]
    pub stages: EnumParam<StagesParam>,
    /// Lock the LFO's rate to the host's tempo instead of Hz.
    #[id = "sync"]
    pub sync: BoolParam,
    #[id = "rate"]
    pub rate: FloatParam,
    #[id = "division"]
    pub division: EnumParam<DivisionParam>,
    #[id = "shape"]
    pub shape: EnumParam<ShapeParam>,
    /// How far the LFO sweeps, as a fraction of `MAX_DEPTH_OCTAVES` either side of the center.
    #[id = "depth"]
    pub depth: FloatParam,
    /// The stages' corner frequency in the middle of the sweep.
    #[id = "center"]
    pub center: FloatParam,
    #[id = "feedback"]
    pub feedback: FloatParam,
    /// How far ahead the right channel's LFO runs, in degrees.
    #[id = "stereo"]
    pub stereo: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
    /// Whether the window shows every control. Saved with the session, not a parameter, so
    /// hosts don't list it for automation (ADR 0013).
    #[persist = "advanced_view"]
    pub advanced_view: Arc<AtomicBool>,
    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0014).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

pub fn hz_to_string(v: f32) -> String {
    if v >= 1000.0 {
        format!("{:.2} kHz", v / 1000.0)
    } else if v >= 100.0 {
        format!("{v:.0} Hz")
    } else {
        format!("{v:.1} Hz")
    }
}

fn string_to_hz(text: &str) -> Option<f32> {
    let t = text.trim().to_lowercase();
    if let Some(k) = t.strip_suffix("khz").or_else(|| t.strip_suffix('k')) {
        return k.trim().parse::<f32>().ok().map(|v| v * 1000.0);
    }
    t.trim_end_matches("hz").trim().parse().ok()
}

fn percent(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for PhaserParams {
    fn default() -> Self {
        Self {
            stages: EnumParam::new("Stages", StagesParam::Four),
            sync: BoolParam::new("Sync", false),
            rate: FloatParam::new("Rate", 0.4, FloatRange::Skewed { min: 0.02, max: 10.0, factor: FloatRange::skew_factor(-2.0) })
                .with_unit(" Hz")
                .with_value_to_string(Arc::new(|v| if v < 1.0 { format!("{v:.3}") } else { format!("{v:.2}") })),
            division: EnumParam::new("Sync rate", DivisionParam::Bar1),
            shape: EnumParam::new("Shape", ShapeParam::Sine),
            depth: percent("Depth", 0.5, 0.0, 1.0),
            center: FloatParam::new(
                "Center",
                800.0,
                FloatRange::Skewed { min: MIN_CENTER_HZ, max: MAX_CENTER_HZ, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_smoother(SmoothingStyle::Logarithmic(50.0))
            .with_value_to_string(Arc::new(hz_to_string))
            .with_string_to_value(Arc::new(string_to_hz)),
            feedback: percent("Feedback", 0.0, -MAX_FEEDBACK, MAX_FEEDBACK),
            stereo: FloatParam::new("Stereo", 90.0, FloatRange::Linear { min: 0.0, max: 180.0 })
                .with_step_size(1.0)
                .with_unit("°"),
            mix: percent("Mix", 0.5, 0.0, 1.0),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_unit(" dB"),
            advanced_view: Arc::new(AtomicBool::new(false)),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl PhaserParams {
    /// The names of the controls only the advanced view shows that are away from their
    /// defaults, so the simple view can say that something it hides is shaping the sound.
    pub fn hidden_changes(&self) -> Vec<&'static str> {
        fn changed<P: Param>(param: &P) -> bool {
            param.unmodulated_normalized_value() != param.default_normalized_value()
        }
        [("Shape", changed(&self.shape)), ("Center", changed(&self.center)), ("Stereo", changed(&self.stereo))]
            .into_iter()
            .filter_map(|(name, changed)| changed.then_some(name))
            .collect()
    }

    pub fn lfo_rate(&self) -> Rate {
        if self.sync.value() {
            Rate::Sync(self.division.value().division())
        } else {
            Rate::Hz(self.rate.value())
        }
    }

    pub fn block_settings(&self) -> BlockSettings {
        BlockSettings {
            stages: self.stages.value().stages(),
            rate: self.lfo_rate(),
            shape: self.shape.value().shape(),
            stereo_phase: self.stereo.value() / 360.0,
        }
    }

    /// The smoothed settings for the next sample, advancing every smoother by one.
    fn next_sample_settings(&self) -> SampleSettings {
        SampleSettings {
            center_hz: self.center.smoothed.next(),
            depth: self.depth.smoothed.next(),
            feedback: self.feedback.smoothed.next(),
            mix: self.mix.smoothed.next(),
            output_gain: util::db_to_gain(self.output.smoothed.next()),
        }
    }
}

pub struct OpenPhaser {
    params: Arc<PhaserParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate()`, once the sample rate is known.
    engine: Option<Phaser>,
}

impl Default for OpenPhaser {
    fn default() -> Self {
        Self {
            params: Arc::new(PhaserParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            engine: None,
        }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenPhaser {
    const NAME: &'static str = "Open Phaser";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // The dry signal is never delayed and the all-passes need no look-ahead (ADR 0003).
        context.set_latency_samples(0);
        self.engine = Some(Phaser::new(buffer_config.sample_rate));
        self.shared.sample_rate.store(buffer_config.sample_rate, Ordering::Relaxed);
        let channels = audio_io_layout.main_output_channels.map_or(2, |c| c.get() as usize);
        self.shared.channels.store(channels.min(MAX_CHANNELS), Ordering::Relaxed);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let params = &*self.params;
        let shared = &*self.shared;

        let transport = context.transport();
        let host = lfo::Transport { playing: transport.playing, tempo: transport.tempo, pos_beats: transport.pos_beats() };
        shared.tempo.store(host.tempo.unwrap_or(0.0) as f32, Ordering::Relaxed);
        shared.playing.store(host.playing, Ordering::Relaxed);
        engine.set_block(&params.block_settings(), &host);

        let mut input = [0.0; MAX_CHANNELS];
        let mut output = [0.0; MAX_CHANNELS];
        let mut in_peak = [0.0f32; MAX_CHANNELS];
        let mut out_peak = [0.0f32; MAX_CHANNELS];
        let mut frame = None;
        for mut samples in buffer.iter_samples() {
            let settings = params.next_sample_settings();
            let channels = samples.len().min(MAX_CHANNELS);
            for c in 0..channels {
                input[c] = samples.get_mut(c).copied().unwrap_or(0.0);
                in_peak[c] = in_peak[c].max(input[c].abs());
            }
            frame = Some(engine.process(&settings, &input[..channels], &mut output[..channels]));
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = output[c];
                }
                out_peak[c] = out_peak[c].max(output[c].abs());
            }
        }

        for c in 0..MAX_CHANNELS {
            store_max(&shared.input_peak[c], gain_to_db(in_peak[c]));
            store_max(&shared.output_peak[c], gain_to_db(out_peak[c]));
        }
        if let Some(frame) = frame {
            for c in 0..MAX_CHANNELS {
                shared.corner_hz[c].store(frame.corner_hz[c], Ordering::Relaxed);
            }
            shared.phase.store(frame.phase, Ordering::Relaxed);
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenPhaser {
    const CLAP_ID: &'static str = "com.hamelatoire.phaser";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A stereo phaser with 2 to 12 all-pass stages, tempo sync, feedback and a stereo LFO offset");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Phaser,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for OpenPhaser {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoirePhsr_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nice_export_clap!(OpenPhaser);
nice_export_vst3!(OpenPhaser);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hz_text_round_trips() {
        assert_eq!(hz_to_string(800.0), "800 Hz");
        assert_eq!(hz_to_string(1500.0), "1.50 kHz");
        assert_eq!(hz_to_string(65.0), "65.0 Hz");
        assert_eq!(string_to_hz("2k"), Some(2000.0));
        assert_eq!(string_to_hz("150 Hz"), Some(150.0));
    }

    #[test]
    fn every_division_param_maps_to_its_division() {
        for i in 0..DivisionParam::variants().len() {
            assert!(DivisionParam::from_index(i).division().beats() > 0.0);
        }
        assert_eq!(DivisionParam::EighthTriplet.division(), Division::EighthTriplet);
    }

    #[test]
    fn stage_params_are_two_to_twelve() {
        let all: Vec<usize> = (0..StagesParam::variants().len()).map(|i| StagesParam::from_index(i).stages()).collect();
        assert_eq!(all, [2, 4, 6, 8, 10, 12]);
    }

    #[test]
    fn defaults() {
        let params = PhaserParams::default();
        assert_eq!(params.lfo_rate(), Rate::Hz(0.4));
        let block = params.block_settings();
        assert_eq!(block.stages, 4);
        assert_eq!(block.stereo_phase, 0.25);
        assert_eq!(block.shape, Shape::Sine);
        assert_eq!(params.feedback.value(), 0.0);
        assert_eq!(params.output.value(), 0.0);
    }

    /// Sets every parameter a preset gives a value straight, as a host loading it would.
    fn load_preset(params: &PhaserParams, preset: &presets::Preset) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
    }

    fn set_plain<P: Param>(param: &P, plain: P::Plain) {
        let ptr = param.as_ptr();
        unsafe { ptr._internal_set_normalized_value(param.preview_normalized(plain)) };
    }

    #[test]
    fn simple_view_flags_hidden_controls_that_shape_the_sound() {
        let params = PhaserParams::default();
        assert!(params.hidden_changes().is_empty());
        set_plain(&params.center, 2_000.0);
        set_plain(&params.shape, ShapeParam::Triangle);
        assert_eq!(params.hidden_changes(), ["Shape", "Center"]);
        // Controls the simple view shows don't count.
        set_plain(&params.feedback, 0.5);
        set_plain(&params.stages, StagesParam::Eight);
        assert_eq!(params.hidden_changes().len(), 2);
    }

    #[test]
    fn the_view_is_saved_with_the_session() {
        let params = PhaserParams::default();
        params.advanced_view.store(true, Ordering::Relaxed);
        let saved = params.serialize_fields();
        let loaded = PhaserParams::default();
        assert!(!loaded.advanced_view.load(Ordering::Relaxed));
        loaded.deserialize_fields(&saved);
        assert!(loaded.advanced_view.load(Ordering::Relaxed));
    }

    #[test]
    fn nan_free_through_every_preset() {
        for preset in &presets::PRESETS {
            let params = PhaserParams::default();
            load_preset(&params, preset);
            let s = SampleSettings {
                center_hz: params.center.value(),
                depth: params.depth.value(),
                feedback: params.feedback.value(),
                mix: params.mix.value(),
                output_gain: util::db_to_gain(params.output.value()),
            };
            let mut engine = Phaser::new(48_000.0);
            let transport = lfo::Transport { playing: true, tempo: Some(120.0), pos_beats: Some(0.0) };
            engine.set_block(&params.block_settings(), &transport);
            let mut state = 1u32;
            let mut heard = false;
            for i in 0..96_000 {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let x = if i < 48_000 { (state >> 8) as f32 / (1u32 << 24) as f32 - 0.5 } else { 0.0 };
                let mut y = [0.0; 2];
                engine.process(&s, &[x, -x], &mut y);
                for v in y {
                    assert!(v.is_finite() && (v == 0.0 || v.abs() >= f32::MIN_POSITIVE), "{}: {v:e} at {i}", preset.name);
                    heard |= v != 0.0;
                }
            }
            assert!(heard, "{}", preset.name);
        }
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = PhaserParams::default();
        let map = params.param_map();
        let names: Vec<_> = presets::PRESETS.iter().map(|p| p.name).collect();
        let unique: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(names.len(), unique.len(), "{names:?}");
        for preset in &presets::PRESETS {
            for &(id, plain) in preset.values {
                assert!(!presets::KEPT.contains(&id), "{}: sets kept parameter {id}", preset.name);
                let (_, ptr, _) =
                    map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
            }
        }
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = PhaserParams::default();
        assert!(presets::current(&params).is_none());
        for preset in &presets::PRESETS {
            load_preset(&params, preset);
            assert_eq!(presets::current(&params).map(|p| p.name), Some(preset.name));
            // The output level doesn't count.
            set_plain(&params.output, -6.0);
            assert_eq!(presets::current(&params).map(|p| p.name), Some(preset.name));
        }
        set_plain(&params.depth, 0.95);
        assert!(presets::current(&params).is_none());
    }

    #[test]
    fn unity_output_gain_is_exact() {
        // Mix 0 is only bit-transparent if 0 dB is exactly 1.
        assert_eq!(util::db_to_gain(0.0), 1.0);
    }
}
