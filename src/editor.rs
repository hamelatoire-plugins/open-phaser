use crate::lfo::shape_value;
use crate::phaser::{notch_frequencies, response, MAX_DEPTH_OCTAVES};
use crate::presets::{current, KEPT, PRESETS};
use crate::user_presets::{Factory, PresetMenu};
use crate::{OpenPhaser, PhaserParams, ShapeParam, Shared, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

const BACKGROUND: Color32 = Color32::from_rgb(18, 22, 28);
const PANEL: Color32 = Color32::from_rgb(27, 34, 43);
const GRAPH: Color32 = Color32::from_rgb(13, 17, 23);
const GRID: Color32 = Color32::from_rgb(44, 53, 66);
const FAINT: Color32 = Color32::from_rgb(28, 35, 45);
const LABEL: Color32 = Color32::from_rgb(130, 142, 158);
const TEXT: Color32 = Color32::from_gray(220);
const ACCENT: Color32 = Color32::from_rgb(200, 140, 245);
const RIGHT: Color32 = Color32::from_rgb(110, 200, 220);
const NEGATIVE: Color32 = Color32::from_rgb(240, 160, 70);
const LEVEL: Color32 = Color32::from_rgb(90, 200, 130);
const HOT: Color32 = Color32::from_rgb(235, 80, 70);
const DIM: Color32 = Color32::from_gray(80);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 640.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(960.0, 600.0);

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// How many frames of sweep the notch trail keeps.
const HISTORY: usize = 240;
/// The frequency axis.
const LOW_HZ: f32 = 20.0;
const HIGH_HZ: f32 = 20_000.0;
/// The response's dB axis.
const RESPONSE_MIN_DB: f32 = -36.0;
const RESPONSE_MAX_DB: f32 = 18.0;

pub type Editor = EguiEditor<PhaserEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<PhaserParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        PhaserEditor {
            presets: PresetMenu::new(OpenPhaser::NAME, OpenPhaser::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            meters: Meters::default(),
            history: VecDeque::with_capacity(HISTORY),
        },
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], last: None }
    }
}

impl Meters {
    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let fall = self.last.map_or(0.0, |t| (now - t).as_secs_f32()) * FALL_DB_PER_SECOND;
        self.last = Some(now);
        for c in 0..2 {
            self.input[c] = (self.input[c] - fall).max(shared.input_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
            self.output[c] = (self.output[c] - fall).max(shared.output_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
        }
    }
}

pub struct PhaserEditor {
    params: Arc<PhaserParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// Each channel's corner frequency at each editor frame, the newest at the back.
    history: VecDeque<[f32; 2]>,
    /// The preset menu, with the factory presets and the user's own (ADR 0014).
    presets: PresetMenu,
}

impl NiceEguiApp for PhaserEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        ctx.set_global_style(style);
        self.gui = Some(gui);
        self.presets.refresh();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
        self.history.clear();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        self.meters.update(shared);
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(std::array::from_fn(|c| shared.corner_hz[c].load(Ordering::Relaxed)));
        let (meters, history) = (&self.meters, &self.history);
        let presets = &mut self.presets;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    top_bar(ui, gui, params, shared, presets);
                    ui.add_space(6.0);

                    let full = ui.available_rect_before_wrap();
                    ui.allocate_rect(full, Sense::hover());
                    let gap = 10.0;
                    let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 150.0), full.max);
                    let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                    let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 120.0, top.top()), top.max);
                    let lfo_rect = Rect::from_min_max(
                        Pos2::new(meters_rect.left() - gap - 210.0, top.top()),
                        Pos2::new(meters_rect.left() - gap, top.bottom()),
                    );
                    let spectrum_rect = Rect::from_min_max(top.min, Pos2::new(lfo_rect.left() - gap, top.bottom()));

                    spectrum_view(ui, spectrum_rect, params, shared, history);
                    lfo_view(ui, lfo_rect, params, shared);
                    level_meters(ui, meters_rect, meters, shared, params);
                    controls(ui, setter, bottom, params, shared);
                });
            });
    }
}

fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn top_bar(ui: &mut egui::Ui, gui: &GuiContext, params: &PhaserParams, shared: &Shared, presets: &mut PresetMenu) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("OPEN PHASER").size(17.0).strong().color(Color32::from_gray(225)));
        ui.add_space(20.0);
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: the LFO's shape, the center of the sweep and the stereo offset"),
        ] {
            if ui.add_sized([84.0, 22.0], egui::Button::selectable(advanced == value, text)).on_hover_text(hover).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(20.0);
        ui.label(RichText::new("PRESET").color(LABEL));
        let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let tempo = shared.tempo.load(Ordering::Relaxed);
            let playing = shared.playing.load(Ordering::Relaxed);
            let text = if tempo > 0.0 { format!("{tempo:.1} BPM") } else { "no host tempo (120 BPM)".to_owned() };
            ui.label(RichText::new(text).color(if playing { ACCENT } else { LABEL }));
        });
    });
}

fn x_of_hz(plot: Rect, hz: f32) -> f32 {
    plot.left() + ((hz / LOW_HZ).log2() / (HIGH_HZ / LOW_HZ).log2()).clamp(0.0, 1.0) * plot.width()
}

/// The response as it is now, with a dot at each notch, over a trail of where the notches have
/// been: time runs down the lower part, the newest at its top.
fn spectrum_view(ui: &mut egui::Ui, rect: Rect, params: &PhaserParams, shared: &Shared, history: &VecDeque<[f32; 2]>) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, GRAPH);
    let inner = Rect::from_min_max(rect.min + Vec2::new(40.0, 32.0), rect.max - Vec2::new(14.0, 24.0));
    let split = inner.top() + inner.height() * 0.6;
    let plot = Rect::from_min_max(inner.min, Pos2::new(inner.right(), split));
    let trail = Rect::from_min_max(Pos2::new(inner.left(), split + 14.0), inner.max);

    let sample_rate = shared.sample_rate.load(Ordering::Relaxed);
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let stages = params.stages.value().stages();
    let (feedback, mix) = (params.feedback.value(), params.mix.value());
    let y_of = |db: f32| plot.bottom() - ((db - RESPONSE_MIN_DB) / (RESPONSE_MAX_DB - RESPONSE_MIN_DB)).clamp(0.0, 1.0) * plot.height();

    // The grid: decades and dB.
    for hz in [20.0, 50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 20_000.0] {
        let x = x_of_hz(plot, hz);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, trail.bottom())], Stroke::new(1.0, FAINT));
        let text = if hz >= 1_000.0 { format!("{}k", hz / 1_000.0) } else { format!("{hz}") };
        painter.text(Pos2::new(x, trail.bottom() + 6.0), Align2::CENTER_TOP, text, FontId::proportional(10.0), DIM);
    }
    let mut db = RESPONSE_MIN_DB;
    while db <= RESPONSE_MAX_DB {
        let y = y_of(db);
        let stroke = if db == 0.0 { Stroke::new(1.0, GRID) } else { Stroke::new(1.0, FAINT) };
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], stroke);
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db:.0}"), FontId::proportional(10.0), DIM);
        db += 12.0;
    }
    painter.text(Pos2::new(plot.left() - 6.0, y_of(RESPONSE_MAX_DB)), Align2::RIGHT_CENTER, "dB", FontId::proportional(10.0), DIM);

    // The sweep's range, shaded across both parts.
    let (center, depth) = (params.center.value(), params.depth.value());
    let reach = (depth * MAX_DEPTH_OCTAVES).exp2();
    let span = x_of_hz(plot, center / reach)..=x_of_hz(plot, center * reach);
    painter.rect_filled(Rect::from_x_y_ranges(span, plot.top()..=trail.bottom()), 0.0, ACCENT.gamma_multiply(0.05));

    // The trail of notches.
    let n = history.len();
    painter.rect_stroke(trail, 0.0, Stroke::new(1.0, GRID), egui::StrokeKind::Inside);
    for (age, corners) in history.iter().rev().enumerate() {
        let y = trail.top() + age as f32 / (HISTORY - 1) as f32 * trail.height();
        let fade = 1.0 - age as f32 / n.max(1) as f32;
        for c in (0..if stereo { 2 } else { 1 }).rev() {
            let color = if c == 0 { ACCENT } else { RIGHT };
            for hz in notch_frequencies(corners[c], stages, sample_rate) {
                painter.circle_filled(Pos2::new(x_of_hz(trail, hz), y), 1.6, color.gamma_multiply(0.15 + 0.6 * fade));
            }
        }
    }

    // The response now, right channel first so the left is on top.
    let corners: [f32; 2] = std::array::from_fn(|c| shared.corner_hz[c].load(Ordering::Relaxed));
    for c in (0..if stereo { 2 } else { 1 }).rev() {
        let points: Vec<Pos2> = (0..=400)
            .map(|i| {
                let hz = LOW_HZ * (HIGH_HZ / LOW_HZ).powf(i as f32 / 400.0);
                let gain = response(hz.min(0.499 * sample_rate), corners[c], stages, feedback, mix, sample_rate);
                Pos2::new(x_of_hz(plot, hz), y_of(20.0 * gain.max(1e-6).log10()))
            })
            .collect();
        let (color, width) = if c == 0 { (ACCENT, 2.2) } else { (RIGHT.gamma_multiply(0.7), 1.4) };
        painter.add(Path::line(points, Stroke::new(width, color)));
        for hz in notch_frequencies(corners[c], stages, sample_rate) {
            let x = x_of_hz(plot, hz);
            painter.line_segment([Pos2::new(x, plot.bottom() - 6.0), Pos2::new(x, plot.bottom())], Stroke::new(2.0, color));
        }
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "RESPONSE", FontId::proportional(12.0), LABEL);
    painter.text(
        rect.left_top() + Vec2::new(90.0, 8.0),
        Align2::LEFT_TOP,
        if stereo { "notches over time below  (left violet, right cyan)" } else { "notches over time below" },
        FontId::proportional(12.0),
        DIM,
    );
    let notches = stages / 2;
    painter.text(
        rect.right_top() + Vec2::new(-12.0, 8.0),
        Align2::RIGHT_TOP,
        format!("{stages} stages  {notches} notch{}", if notches == 1 { "" } else { "es" }),
        FontId::proportional(12.0),
        TEXT,
    );
    painter.text(Pos2::new(trail.left() - 6.0, trail.top()), Align2::RIGHT_TOP, "now", FontId::proportional(10.0), DIM);
}

/// One cycle of the LFO with a dot where each channel is in it.
fn lfo_view(ui: &mut egui::Ui, rect: Rect, params: &PhaserParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, GRAPH);
    let plot = Rect::from_min_max(rect.min + Vec2::new(12.0, 34.0), rect.max - Vec2::new(12.0, 40.0));
    let shape = params.shape.value().shape();
    let y_of = |v: f32| plot.center().y - v * plot.height() * 0.5;
    painter.line_segment([Pos2::new(plot.left(), plot.center().y), Pos2::new(plot.right(), plot.center().y)], Stroke::new(1.0, GRID));
    for v in [-1.0, 1.0] {
        painter.line_segment([Pos2::new(plot.left(), y_of(v)), Pos2::new(plot.right(), y_of(v))], Stroke::new(1.0, FAINT));
    }
    let points: Vec<Pos2> = (0..=300)
        .map(|i| {
            let p = i as f32 / 300.0;
            Pos2::new(plot.left() + p * plot.width(), y_of(shape_value(shape, p as f64)))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, LABEL.gamma_multiply(0.6))));

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let phase = shared.phase.load(Ordering::Relaxed);
    let offset = params.stereo.value() / 360.0;
    if stereo {
        let p = (phase + offset).rem_euclid(1.0);
        painter.circle_filled(Pos2::new(plot.left() + p * plot.width(), y_of(shape_value(shape, p as f64))), 5.0, RIGHT);
    }
    painter.circle_filled(Pos2::new(plot.left() + phase * plot.width(), y_of(shape_value(shape, phase as f64))), 5.5, ACCENT);

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "LFO", FontId::proportional(12.0), LABEL);
    let rate = if params.sync.value() { params.division.to_string() } else { params.rate.to_string() };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, rate, FontId::proportional(12.0), TEXT);
    let legend = if stereo { "violet: left   cyan: right" } else { "where the sweep is" };
    painter.text(Pos2::new(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_BOTTOM, legend, FontId::proportional(11.0), DIM);
}

/// The three sections of knobs along the bottom. The simple view leaves out Stereo, Center and
/// the LFO's shape, and says so when one of them is away from its default.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &PhaserParams, shared: &Shared) {
    let advanced = params.advanced_view.load(Ordering::Relaxed);
    let gap = 10.0;
    let cell = (rect.width() - 2.0 * gap) / if advanced { 10.0 } else { 8.0 };
    let mut left = rect.left();
    let mut section = |cells: f32| {
        let r = Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(left + cells * cell, rect.bottom()));
        left = r.right() + gap;
        r
    };
    let mod_rect = section(if advanced { 5.0 } else { 4.0 });
    let phaser_rect = section(if advanced { 3.0 } else { 2.0 });
    let out_rect = section(2.0);
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 30.0), Vec2::new(cell, 84.0));

    for (r, title) in [(mod_rect, "MODULATION"), (phaser_rect, "PHASER"), (out_rect, "OUTPUT")] {
        ui.painter().rect_filled(r, 6.0, PANEL);
        ui.painter().text(r.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, title, FontId::proportional(12.0), LABEL);
    }
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;

    let sync = params.sync.value();
    if sync {
        knob(ui, setter, &params.division, "RATE", "The LFO's cycle as a note length at the host's tempo. A bar is four beats", true, 0.0, knob_area(mod_rect, 0));
    } else {
        knob(ui, setter, &params.rate, "RATE", "The LFO's speed in cycles per second", true, 0.0, knob_area(mod_rect, 0));
    }
    knob(ui, setter, &params.depth, "DEPTH", "How far the LFO sweeps the notches: 100% is three octaves either side of the center", true, 0.0, knob_area(mod_rect, 1));
    if advanced {
        knob(ui, setter, &params.stereo, "STEREO", "How far ahead the right channel's LFO runs of the left's. 180° sweeps them in opposite directions", stereo, 0.0, knob_area(mod_rect, 2));
    }
    {
        let buttons_cell = if advanced { 3.0 } else { 2.0 };
        let area = Rect::from_min_max(Pos2::new(mod_rect.left() + cell * buttons_cell + 8.0, mod_rect.top() + 34.0), Pos2::new(mod_rect.right() - 12.0, mod_rect.top() + 100.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        child.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
        let w = (area.width() - 6.0) / 2.0;
        child.horizontal(|ui| {
            if ui.add_sized([w, 24.0], egui::Button::selectable(!sync, "Hz")).on_hover_text("A free rate in Hz").clicked() && sync {
                set(setter, &params.sync, false);
            }
            if ui
                .add_sized([w, 24.0], egui::Button::selectable(sync, "SYNC"))
                .on_hover_text("Lock the rate to the host's tempo, and the LFO to the song position while it plays")
                .clicked()
                && !sync
            {
                set(setter, &params.sync, true);
            }
        });
        let shape = params.shape.value();
        if advanced {
            child.horizontal(|ui| {
                for (s, text, hover) in [
                    (ShapeParam::Sine, "SINE", "A smooth sweep that lingers at the ends"),
                    (ShapeParam::Triangle, "TRI", "A sweep at an even speed, turning sharply at the ends"),
                ] {
                    if ui.add_sized([w, 24.0], egui::Button::selectable(shape == s, text)).on_hover_text(hover).clicked() && shape != s {
                        set(setter, &params.shape, s);
                    }
                }
            });
        }
    }

    knob(ui, setter, &params.stages, "STAGES", "How many all-pass stages: every two make one notch", true, 0.0, knob_area(phaser_rect, 0));
    if advanced {
        knob(ui, setter, &params.center, "CENTER", "The stages' frequency in the middle of the sweep", true, 0.0, knob_area(phaser_rect, 1));
    }
    let zero = params.feedback.preview_normalized(0.0);
    let feedback_cell = if advanced { 2 } else { 1 };
    knob(ui, setter, &params.feedback, "FEEDBACK", "Feeds the stages' output back into them: sharper notches and resonant peaks between them. Negative moves the peaks", true, zero, knob_area(phaser_rect, feedback_cell));

    knob(ui, setter, &params.mix, "MIX", "The phased sound against the dry one. 50% makes the deepest notches, 0% is the dry signal untouched", true, 0.0, knob_area(out_rect, 0));
    let zero = params.output.preview_normalized(0.0);
    knob(ui, setter, &params.output, "OUTPUT", "The level after the mix", true, zero, knob_area(out_rect, 1));

    if !advanced {
        hidden_note(ui, Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.bottom() - 26.0), Pos2::new(phaser_rect.right() - 12.0, rect.bottom() - 6.0)), params);
    }
}

/// In the simple view, names the hidden controls that are away from their defaults, since they
/// still shape the sound. Clicking it opens the advanced view.
fn hidden_note(ui: &mut egui::Ui, rect: Rect, params: &PhaserParams) {
    let hidden = params.hidden_changes();
    if hidden.is_empty() {
        return;
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let text = format!("Also set in Advanced: {}", hidden.join(", "));
    let label = egui::Label::new(RichText::new(text).size(11.0).color(NEGATIVE)).truncate().sense(Sense::click());
    if child.add(label).on_hover_text("These controls are hidden here but still shape the sound. Click to show them").clicked() {
        params.advanced_view.store(true, Ordering::Relaxed);
    }
}

fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared, params: &PhaserParams) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, PANEL);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    // The mix as a dry/wet bar along the bottom.
    let mix_bar = Rect::from_min_max(Pos2::new(rect.left() + 10.0, rect.bottom() - 18.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 12.0));
    let bars = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), Pos2::new(rect.right() - 8.0, mix_bar.top() - 44.0));
    let column = bars.width() / 2.0;
    let y_of = |db: f32| bars.bottom() - ((db - METER_MIN) / (METER_MAX - METER_MIN)).clamp(0.0, 1.0) * bars.height();
    for (index, (title, values)) in [("IN", &meters.input), ("OUT", &meters.output)].into_iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * index as f32, bars.top()), Vec2::new(column, bars.height()));
        let width = (column - 14.0) / channels as f32;
        for (c, &db) in values[..channels].iter().enumerate() {
            let left = area.left() + 5.0 + c as f32 * (width + 3.0);
            let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width, area.bottom()));
            painter.rect_filled(bar, 2.0, GRAPH);
            let color = if db > 0.0 { HOT } else if db > -6.0 { Color32::from_rgb(230, 200, 80) } else { LEVEL };
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_of(db)), bar.max), 2.0, color);
        }
        let y0 = y_of(0.0);
        painter.line_segment([Pos2::new(area.left() + 3.0, y0), Pos2::new(area.right() - 3.0, y0)], Stroke::new(1.0, LABEL));
        painter.text(Pos2::new(area.center().x, rect.top() + 10.0), Align2::CENTER_TOP, title, FontId::proportional(12.0), LABEL);
        let peak = values[..channels].iter().copied().fold(FLOOR_DB, f32::max);
        let text = if peak <= METER_MIN { "-∞".to_owned() } else { format!("{peak:.1}") };
        painter.text(Pos2::new(area.center().x, bars.bottom() + 6.0), Align2::CENTER_TOP, text, FontId::proportional(12.0), TEXT);
    }
    let mix = params.mix.value();
    painter.text(Pos2::new(mix_bar.left(), mix_bar.top() - 4.0), Align2::LEFT_BOTTOM, "DRY", FontId::proportional(10.0), LABEL);
    painter.text(Pos2::new(mix_bar.right(), mix_bar.top() - 4.0), Align2::RIGHT_BOTTOM, "WET", FontId::proportional(10.0), LABEL);
    painter.rect_filled(mix_bar, 2.0, GRAPH);
    painter.rect_filled(Rect::from_min_max(mix_bar.min, Pos2::new(mix_bar.left() + mix * mix_bar.width(), mix_bar.bottom())), 2.0, ACCENT);
}

/// A knob with its name and value under it. Drag up and down to turn it (hold Shift for fine
/// steps), double-click to reset it. The arc fills from `origin`, a normalized value.
#[allow(clippy::too_many_arguments)]
fn knob<P: Param>(ui: &mut egui::Ui, setter: &ParamSetter, param: &P, label: &str, hover: &str, enabled: bool, origin: f32, area: Rect) {
    let size = 44.0;
    let knob_rect = Rect::from_center_size(Pos2::new(area.center().x, area.top() + size / 2.0), Vec2::splat(size));
    let id = ui.scope_id().with(label);
    let response = ui.interact(knob_rect, id, Sense::click_and_drag()).on_hover_text(hover);

    if response.double_clicked() {
        set(setter, param, param.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(param);
        let start = param.unmodulated_normalized_value();
        ui.data_mut(|d| d.insert_temp(id, start));
    } else if response.dragged() {
        // Accumulate the drag separately, since the parameter rounds to its step size.
        let fine = ui.input(|i| i.modifiers.shift);
        let delta = -response.drag_delta().y / if fine { 1000.0 } else { 200.0 };
        let normalized = ui.data_mut(|d| {
            let value = d.get_temp_mut_or(id, param.unmodulated_normalized_value());
            *value = (*value + delta).clamp(0.0, 1.0);
            *value
        });
        setter.set_parameter_normalized(param, normalized);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }

    let painter = ui.painter();
    let centre = knob_rect.center();
    let radius = size / 2.0 - 3.0;
    let (start, sweep) = (0.75 * PI, 1.5 * PI);
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=32)
            .map(|i| centre + Vec2::angled(start + sweep * (from + (to - from) * i as f32 / 32.0)) * radius)
            .collect()
    };
    let value = param.unmodulated_normalized_value();
    let accent = if !enabled {
        DIM
    } else if value < origin {
        NEGATIVE
    } else {
        ACCENT
    };
    painter.add(Path::line(arc(0.0, 1.0), Stroke::new(4.0, GRID)));
    painter.add(Path::line(arc(origin.min(value), origin.max(value)), Stroke::new(4.0, accent)));
    let hovered = response.hovered() || response.dragged();
    painter.circle_filled(centre, radius - 6.0, Color32::from_gray(if hovered { 70 } else { 55 }));
    let angle = start + sweep * value;
    painter.line_segment(
        [centre + Vec2::angled(angle) * (radius - 14.0), centre + Vec2::angled(angle) * (radius - 7.0)],
        Stroke::new(3.0, if enabled { Color32::WHITE } else { DIM }),
    );
    painter.text(
        Pos2::new(area.center().x, knob_rect.bottom() + 5.0),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(12.0),
        if enabled { Color32::from_gray(225) } else { DIM },
    );
    painter.text(
        Pos2::new(area.center().x, knob_rect.bottom() + 21.0),
        Align2::CENTER_TOP,
        param.to_string(),
        FontId::proportional(12.0),
        if enabled { LABEL } else { DIM },
    );
}
