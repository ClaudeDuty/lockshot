//! The advanced color picker, opened from the color button's context menu.
//!
//! On the left, a hue ring around a saturation and value triangle (the triangle turns with the
//! hue, its corners being the pure hue, white and black). On the right, tabs for RGB, HSV, HSL,
//! CMYK and hex, each channel with a gradient slider and a number to type; opacity, a before and
//! after preview, and the ready-made colors are always shown.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::hash::{Hash, Hasher};

use lockshot_core::color::{Color, hsl_to_hsv, hsv_to_hsl};
use lockshot_core::geometry::{Point, Rect};
use tiny_skia::{Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

use super::palette::COLORS;
use super::picker::{ColorPicker, checkerboard, fill, outline, place, ring, tick};
use crate::text::TextRenderer;

const PADDING: f32 = 10.0;
const WHEEL: f32 = 200.0;
const GAP: f32 = 8.0;
const COLUMN: f32 = 224.0;
const TAB_HEIGHT: f32 = 24.0;
const ROW_HEIGHT: f32 = 26.0;
const LABEL_WIDTH: f32 = 16.0;
const FIELD_WIDTH: f32 = 46.0;
const STRIP_HEIGHT: f32 = 14.0;
const FIELD_HEIGHT: f32 = 20.0;
const PREVIEW_HEIGHT: f32 = 28.0;
const SWATCH: f32 = 18.0;
const FONT_SIZE: f32 = 12.0;
/// The ring's inner radius, as a fraction of its outer radius.
const RING_INNER: f32 = 0.8;
const BACKGROUND: [u8; 3] = [246, 246, 246];

/// The tabs, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Rgb,
    Hsv,
    Hsl,
    Cmyk,
    Hex,
}

pub const TABS: [Tab; 5] = [Tab::Rgb, Tab::Hsv, Tab::Hsl, Tab::Cmyk, Tab::Hex];

/// A value the user can set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    Red,
    Green,
    Blue,
    Hue,
    Saturation,
    Value,
    HslSaturation,
    Lightness,
    Cyan,
    Magenta,
    Yellow,
    Black,
    Alpha,
}

impl Channel {
    /// The highest value, in the units shown (0–255 for RGB, degrees for hue, else percent).
    fn max(self) -> f32 {
        match self {
            Channel::Red | Channel::Green | Channel::Blue => 255.0,
            Channel::Hue => 360.0,
            _ => 100.0,
        }
    }
}

impl Tab {
    fn channels(self) -> &'static [Channel] {
        match self {
            Tab::Rgb => &[Channel::Red, Channel::Green, Channel::Blue],
            Tab::Hsv => &[Channel::Hue, Channel::Saturation, Channel::Value],
            Tab::Hsl => &[Channel::Hue, Channel::HslSaturation, Channel::Lightness],
            Tab::Cmyk => &[
                Channel::Cyan,
                Channel::Magenta,
                Channel::Yellow,
                Channel::Black,
            ],
            Tab::Hex => &[],
        }
    }
}

/// The translated texts the picker shows.
pub struct Labels {
    pub tabs: HashMap<Tab, String>,
    pub channels: HashMap<Channel, String>,
}

/// The color being edited, kept as hue, saturation, value and opacity so the hue survives
/// grays and black.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsva {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
    pub alpha: u8,
}

impl Hsva {
    pub fn from_color(color: Color) -> Self {
        let (hue, saturation, value) = color.to_hsv();
        Self {
            hue,
            saturation,
            value,
            alpha: color.a,
        }
    }

    pub fn color(self) -> Color {
        Color::from_hsv(self.hue, self.saturation, self.value).with_alpha(self.alpha)
    }

    /// Takes the red, green and blue of `color`, keeping hue and saturation where the new
    /// color has none (grays, black).
    fn set_rgb(&mut self, color: Color) {
        let (hue, saturation, value) = color.to_hsv();
        if value > 0.0 && saturation > 0.0 {
            self.hue = hue;
        }
        if value > 0.0 {
            self.saturation = saturation;
        }
        self.value = value;
    }

    /// A channel's value, in the units shown.
    pub fn get(self, channel: Channel) -> f32 {
        let color = self.color();
        let (hsl_saturation, lightness) = hsv_to_hsl(self.saturation, self.value);
        let cmyk = color.to_cmyk();
        match channel {
            Channel::Red => color.r as f32,
            Channel::Green => color.g as f32,
            Channel::Blue => color.b as f32,
            Channel::Hue => self.hue,
            Channel::Saturation => self.saturation * 100.0,
            Channel::Value => self.value * 100.0,
            Channel::HslSaturation => hsl_saturation * 100.0,
            Channel::Lightness => lightness * 100.0,
            Channel::Cyan => cmyk[0] * 100.0,
            Channel::Magenta => cmyk[1] * 100.0,
            Channel::Yellow => cmyk[2] * 100.0,
            Channel::Black => cmyk[3] * 100.0,
            Channel::Alpha => self.alpha as f32 / 255.0 * 100.0,
        }
    }

    /// Sets a channel, in the units shown; out-of-range values are clamped.
    pub fn set(&mut self, channel: Channel, value: f32) {
        let value = value.clamp(0.0, channel.max());
        let byte = value.round() as u8;
        match channel {
            Channel::Red | Channel::Green | Channel::Blue => {
                let mut color = self.color();
                match channel {
                    Channel::Red => color.r = byte,
                    Channel::Green => color.g = byte,
                    _ => color.b = byte,
                }
                self.set_rgb(color);
            }
            Channel::Hue => self.hue = value % 360.0,
            Channel::Saturation => self.saturation = value / 100.0,
            Channel::Value => self.value = value / 100.0,
            Channel::HslSaturation | Channel::Lightness => {
                let (mut saturation, mut lightness) = hsv_to_hsl(self.saturation, self.value);
                if channel == Channel::Lightness {
                    lightness = value / 100.0;
                } else {
                    saturation = value / 100.0;
                }
                let (hsv_saturation, hsv_value) = hsl_to_hsv(saturation, lightness);
                if hsv_value > 0.0 {
                    self.saturation = hsv_saturation;
                }
                self.value = hsv_value;
            }
            Channel::Cyan | Channel::Magenta | Channel::Yellow | Channel::Black => {
                let mut cmyk = self.color().to_cmyk();
                let index = match channel {
                    Channel::Cyan => 0,
                    Channel::Magenta => 1,
                    Channel::Yellow => 2,
                    _ => 3,
                };
                cmyk[index] = value / 100.0;
                self.set_rgb(Color::from_cmyk(cmyk));
            }
            Channel::Alpha => self.alpha = (value / 100.0 * 255.0).round() as u8,
        }
    }

    /// The same color with one channel changed, for slider gradients.
    fn with(mut self, channel: Channel, value: f32) -> Self {
        self.set(channel, value);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Ring,
    Triangle,
    Slider(Channel),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Typing {
    Number(Channel),
    Hex,
}

/// A slider row: label, gradient strip and number field.
#[derive(Debug, Clone, Copy)]
struct Row {
    label: Rect,
    strip: Rect,
    field: Rect,
}

pub struct AdvancedPicker {
    panel: Rect,
    scale: f32,
    labels: Labels,
    hsva: Hsva,
    original: Color,
    tab: Tab,
    dragging: Option<Part>,
    /// The field being typed into, its text, and whether the first key replaces it.
    typing: Option<(Typing, String, bool)>,
    center: (f32, f32),
    outer: f32,
    inner: f32,
    tabs: Vec<(Rect, Tab)>,
    rows: Vec<Row>,
    alpha_row: Row,
    hex_field: Rect,
    preview: Rect,
    hex_text: Rect,
    swatches: Vec<Rect>,
    text_cache: HashMap<(String, u32), Option<Pixmap>>,
}

impl AdvancedPicker {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        bar: Rect,
        button: Rect,
        selection: Rect,
        scale: f32,
        bounds: Rect,
        current: Color,
        tab: Tab,
        labels: Labels,
    ) -> Self {
        let px = |value: f32| (value * scale).round() as i32;
        let (padding, gap, wheel, column) = (px(PADDING), px(GAP), px(WHEEL), px(COLUMN));
        let rows_height = px(TAB_HEIGHT) + gap + 5 * px(ROW_HEIGHT) + gap + px(PREVIEW_HEIGHT);
        let content = wheel.max(rows_height);
        let width = padding + wheel + 2 * gap + column + padding;
        let height = padding + content + gap + px(SWATCH) + padding;
        let panel = place(bar, button, selection, (width, height), scale, bounds);
        let (x0, y0) = (panel.x, panel.y);

        let outer = wheel as f32 / 2.0;
        let center = (
            (x0 + padding) as f32 + outer,
            (y0 + padding) as f32 + content as f32 / 2.0,
        );

        let left = x0 + padding + wheel + 2 * gap;
        let tab_gap = px(2.0);
        let tab_width = (column - 4 * tab_gap) / 5;
        let tabs = TABS
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                (
                    Rect::new(
                        left + index as i32 * (tab_width + tab_gap),
                        y0 + padding,
                        tab_width as u32,
                        px(TAB_HEIGHT) as u32,
                    ),
                    *tab,
                )
            })
            .collect();

        let rows_top = y0 + padding + px(TAB_HEIGHT) + gap;
        let row = |index: i32| {
            let top = rows_top + index * px(ROW_HEIGHT);
            let middle = top + px(ROW_HEIGHT) / 2;
            let (label, field) = (px(LABEL_WIDTH), px(FIELD_WIDTH));
            let strip_left = left + label + px(6.0);
            let strip_width = column - label - field - px(12.0);
            Row {
                label: Rect::new(left, top, label as u32, px(ROW_HEIGHT) as u32),
                strip: Rect::new(
                    strip_left,
                    middle - px(STRIP_HEIGHT) / 2,
                    strip_width as u32,
                    px(STRIP_HEIGHT) as u32,
                ),
                field: Rect::new(
                    left + column - field,
                    middle - px(FIELD_HEIGHT) / 2,
                    field as u32,
                    px(FIELD_HEIGHT) as u32,
                ),
            }
        };
        let rows = (0..4).map(row).collect();
        let alpha_row = row(4);
        let first = row(0);
        let hex_field = Rect::new(
            first.strip.x,
            first.field.y,
            (left + column - first.strip.x) as u32,
            first.field.height,
        );
        let preview_top = rows_top + 5 * px(ROW_HEIGHT) + gap;
        let preview = Rect::new(
            left,
            preview_top,
            (column / 2) as u32,
            px(PREVIEW_HEIGHT) as u32,
        );
        let hex_text = Rect::new(
            left + column / 2 + gap,
            preview_top,
            (column / 2 - gap) as u32,
            px(PREVIEW_HEIGHT) as u32,
        );

        let swatch = px(SWATCH);
        let inner_width = width - 2 * padding;
        let swatch_gap = (inner_width - 12 * swatch) / 11;
        let swatches_top = y0 + padding + content + gap;
        let swatches = (0..12)
            .map(|index| {
                Rect::new(
                    x0 + padding + index * (swatch + swatch_gap),
                    swatches_top,
                    swatch as u32,
                    swatch as u32,
                )
            })
            .collect();

        Self {
            panel,
            scale,
            labels,
            hsva: Hsva::from_color(current),
            original: current,
            tab,
            dragging: None,
            typing: None,
            center,
            outer,
            inner: outer * RING_INNER,
            tabs,
            rows,
            alpha_row,
            hex_field,
            preview,
            hex_text,
            swatches,
            text_cache: HashMap::new(),
        }
    }

    /// Circumradius of the triangle.
    fn triangle_radius(&self) -> f32 {
        self.inner - 4.0 * self.scale
    }

    /// The triangle's corners: pure hue, white, black.
    fn corners(&self) -> [(f32, f32); 3] {
        let (cx, cy) = self.center;
        let radius = self.triangle_radius();
        let at = |degrees: f32| {
            let angle = degrees * PI / 180.0;
            (cx + radius * angle.cos(), cy - radius * angle.sin())
        };
        [
            at(self.hsva.hue),
            at(self.hsva.hue + 120.0),
            at(self.hsva.hue - 120.0),
        ]
    }

    /// Barycentric weights of `point` for the corners (hue, white, black).
    fn weights(&self, x: f32, y: f32) -> [f32; 3] {
        let [(ax, ay), (bx, by), (cx, cy)] = self.corners();
        let det = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy);
        let wa = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / det;
        let wb = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / det;
        [wa, wb, 1.0 - wa - wb]
    }

    /// Saturation and value at a point of the triangle, clamped onto it.
    fn triangle_value(&self, x: f32, y: f32) -> (f32, f32) {
        let weights = self.weights(x, y).map(|w| w.max(0.0));
        let sum: f32 = weights.iter().sum();
        let [hue, white, _] = weights.map(|w| w / sum.max(f32::EPSILON));
        let value = (hue + white).clamp(0.0, 1.0);
        let saturation = if value > 0.0 {
            (hue / value).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (saturation, value)
    }

    fn triangle_point(&self) -> (f32, f32) {
        let Hsva {
            saturation, value, ..
        } = self.hsva;
        let weights = [saturation * value, (1.0 - saturation) * value, 1.0 - value];
        let corners = self.corners();
        (
            (0..3).map(|i| weights[i] * corners[i].0).sum(),
            (0..3).map(|i| weights[i] * corners[i].1).sum(),
        )
    }

    fn distance_from_center(&self, point: Point) -> f32 {
        let (cx, cy) = self.center;
        ((point.x as f32 - cx).powi(2) + (point.y as f32 - cy).powi(2)).sqrt()
    }

    fn hue_at(&self, point: Point) -> f32 {
        let (cx, cy) = self.center;
        let angle = (-(point.y as f32 - cy)).atan2(point.x as f32 - cx) * 180.0 / PI;
        angle.rem_euclid(360.0)
    }

    /// The slider rows shown for the current tab, with the opacity row last.
    fn slider_rows(&self) -> Vec<(Row, Channel)> {
        self.tab
            .channels()
            .iter()
            .zip(&self.rows)
            .map(|(channel, row)| (*row, *channel))
            .chain([(self.alpha_row, Channel::Alpha)])
            .collect()
    }

    fn commit(&mut self) -> Option<Color> {
        let (typing, text, _) = self.typing.take()?;
        match typing {
            Typing::Number(channel) => {
                let value: f32 = text.trim().parse().ok()?;
                self.hsva.set(channel, value);
            }
            Typing::Hex => {
                let color = Color::from_hex(&format!("#{}", text.trim_start_matches('#')))?;
                self.hsva = Hsva::from_color(color);
            }
        }
        Some(self.hsva.color())
    }

    fn label(&mut self, text: &mut TextRenderer, string: &str, shade: u8) -> Option<Pixmap> {
        let size = (FONT_SIZE * self.scale).round();
        let key = (format!("{shade}:{string}"), size.to_bits());
        self.text_cache
            .entry(key)
            .or_insert_with(|| {
                text.label(string, size, 0, [shade, shade, shade, 255], [0, 0, 0, 0])
            })
            .clone()
    }
}

impl ColorPicker for AdvancedPicker {
    fn panel(&self) -> Rect {
        self.panel
    }

    fn press(&mut self, point: Point) -> Option<Color> {
        // Clicking a field starts typing into it; clicking anywhere else applies what was typed.
        let field = self
            .slider_rows()
            .into_iter()
            .find(|(row, _)| row.field.contains(point))
            .map(|(_, channel)| Typing::Number(channel))
            .or((self.tab == Tab::Hex && self.hex_field.contains(point)).then_some(Typing::Hex));
        if let Some(field) = field {
            let typed = self.commit();
            let text = match &field {
                Typing::Number(channel) => format!("{}", self.hsva.get(*channel).round()),
                Typing::Hex => self.hsva.color().to_hex(),
            };
            self.typing = Some((field, text, true));
            return typed;
        }
        let typed = self.commit();

        if let Some((_, tab)) = self.tabs.iter().find(|(rect, _)| rect.contains(point)) {
            self.tab = *tab;
            return typed;
        }
        if let Some(index) = self.swatches.iter().position(|s| s.contains(point)) {
            self.hsva = Hsva::from_color(COLORS[index]);
            return Some(COLORS[index]);
        }
        let distance = self.distance_from_center(point);
        let in_triangle = self
            .weights(point.x as f32, point.y as f32)
            .iter()
            .all(|w| *w >= -0.02);
        self.dragging = if in_triangle {
            Some(Part::Triangle)
        } else if distance >= self.inner - 2.0 && distance <= self.outer + 2.0 {
            Some(Part::Ring)
        } else {
            self.slider_rows()
                .into_iter()
                .find(|(row, _)| row.strip.contains(point))
                .map(|(_, channel)| Part::Slider(channel))
        };
        self.drag(point).or(typed)
    }

    fn drag(&mut self, point: Point) -> Option<Color> {
        match self.dragging? {
            Part::Ring => self.hsva.hue = self.hue_at(point),
            Part::Triangle => {
                let (saturation, value) = self.triangle_value(point.x as f32, point.y as f32);
                self.hsva.saturation = saturation;
                self.hsva.value = value;
            }
            Part::Slider(channel) => {
                let row = self
                    .slider_rows()
                    .into_iter()
                    .find(|(_, c)| *c == channel)?
                    .0;
                let fraction = ((point.x - row.strip.x) as f32
                    / (row.strip.width.max(2) - 1) as f32)
                    .clamp(0.0, 1.0);
                self.hsva.set(channel, fraction * channel.max());
            }
        }
        Some(self.hsva.color())
    }

    fn release(&mut self) {
        self.dragging = None;
    }

    /// One unit per notch on a slider or its number (a degree for hue), two degrees on the ring,
    /// two percent of value on the triangle.
    fn wheel(&mut self, point: Point, steps: f32) -> Option<Color> {
        if let Some((_, channel)) = self
            .slider_rows()
            .into_iter()
            .find(|(row, _)| row.strip.contains(point) || row.field.contains(point))
        {
            let value = self.hsva.get(channel).round() + steps;
            self.hsva.set(channel, value);
        } else if self
            .weights(point.x as f32, point.y as f32)
            .iter()
            .all(|w| *w >= 0.0)
        {
            self.hsva.value = (self.hsva.value + steps * 0.02).clamp(0.0, 1.0);
        } else if self.distance_from_center(point) <= self.outer {
            self.hsva.hue = (self.hsva.hue + steps * 2.0).rem_euclid(360.0);
        } else {
            return None;
        }
        Some(self.hsva.color())
    }

    fn editing(&self) -> bool {
        self.typing.is_some()
    }

    fn type_text(&mut self, typed: &str) {
        let Some((field, text, fresh)) = &mut self.typing else {
            return;
        };
        let (allowed, limit): (fn(char) -> bool, usize) = match field {
            Typing::Number(_) => (|c| c.is_ascii_digit() || c == '.', 6),
            Typing::Hex => (|c| c.is_ascii_hexdigit() || c == '#', 9),
        };
        let accepted: String = typed.chars().filter(|c| allowed(*c)).collect();
        if accepted.is_empty() {
            return;
        }
        if *fresh {
            text.clear();
            *fresh = false;
        }
        for c in accepted.chars() {
            if text.len() < limit {
                text.push(c.to_ascii_lowercase());
            }
        }
    }

    fn backspace(&mut self) {
        if let Some((_, text, fresh)) = &mut self.typing {
            if *fresh {
                text.clear();
                *fresh = false;
            } else {
                text.pop();
            }
        }
    }

    fn commit_text(&mut self) -> Option<Color> {
        self.commit()
    }

    fn cancel_text(&mut self) {
        self.typing = None;
    }

    fn tab(&self) -> Option<Tab> {
        Some(self.tab)
    }

    fn state_key(&self) -> u64 {
        let mut hasher = std::hash::DefaultHasher::new();
        (
            self.hsva.hue.to_bits(),
            self.hsva.saturation.to_bits(),
            self.hsva.value.to_bits(),
            self.hsva.alpha,
            self.tab,
            &self.typing,
        )
            .hash(&mut hasher);
        hasher.finish()
    }

    fn draw(&mut self, text: &mut TextRenderer) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(self.panel.width, self.panel.height)?;
        let [br, bg, bb] = BACKGROUND;
        pixmap.fill(tiny_skia::Color::from_rgba8(br, bg, bb, 255));
        let (ox, oy) = (self.panel.x, self.panel.y);
        let local = |rect: Rect| rect.translated(-ox, -oy);
        let scale = self.scale;

        // The ring and the triangle, one pixel at a time, with soft edges.
        let (cx, cy) = (self.center.0 - ox as f32, self.center.1 - oy as f32);
        let (outer, inner) = (self.outer, self.inner);
        let triangle_height = 1.5 * self.triangle_radius();
        let width = self.panel.width as usize;
        let size = (2.0 * outer).ceil() as i32 + 2;
        let (left, top) = (
            (cx - outer).floor() as i32 - 1,
            (cy - outer).floor() as i32 - 1,
        );
        let hue = self.hsva.hue;
        let mut ring_pixels = Vec::new();
        for y in top..top + size {
            for x in left..left + size {
                if x < 0 || y < 0 || x >= self.panel.width as i32 || y >= self.panel.height as i32 {
                    continue;
                }
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let distance = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                let ring_coverage = ((outer - distance + 0.5).clamp(0.0, 1.0))
                    .min((distance - inner + 0.5).clamp(0.0, 1.0));
                let (color, coverage) = if ring_coverage > 0.0 {
                    let angle = (-(py - cy)).atan2(px - cx) * 180.0 / PI;
                    (
                        Color::from_hsv(angle.rem_euclid(360.0), 1.0, 1.0),
                        ring_coverage,
                    )
                } else {
                    let weights = self.weights(px + ox as f32, py + oy as f32);
                    let edge = weights.iter().cloned().fold(f32::MAX, f32::min);
                    let coverage = (edge * triangle_height + 0.5).clamp(0.0, 1.0);
                    if coverage <= 0.0 {
                        continue;
                    }
                    let (saturation, value) = self.triangle_value(px + ox as f32, py + oy as f32);
                    (Color::from_hsv(hue, saturation, value), coverage)
                };
                let mix = |c: u8, b: u8| {
                    (c as f32 * coverage + b as f32 * (1.0 - coverage)).round() as u8
                };
                ring_pixels.push((
                    y as usize * width + x as usize,
                    PremultipliedColorU8::from_rgba(
                        mix(color.r, br),
                        mix(color.g, bg),
                        mix(color.b, bb),
                        255,
                    )
                    .expect("opaque"),
                ));
            }
        }
        let pixels = pixmap.pixels_mut();
        for (index, pixel) in ring_pixels {
            pixels[index] = pixel;
        }

        // Markers: on the ring at the hue, on the triangle at saturation and value.
        let angle = hue * PI / 180.0;
        let middle = (outer + inner) / 2.0;
        ring(
            &mut pixmap,
            cx + middle * angle.cos(),
            cy - middle * angle.sin(),
            5.0 * scale,
            scale,
        );
        let (tx, ty) = self.triangle_point();
        ring(
            &mut pixmap,
            tx - ox as f32,
            ty - oy as f32,
            5.0 * scale,
            scale,
        );

        // Tabs.
        let tabs = self.tabs.clone();
        for (rect, tab) in tabs {
            let rect = local(rect);
            let active = tab == self.tab;
            fill(
                &mut pixmap,
                rect,
                if active {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(228, 228, 228)
                },
            );
            outline(&mut pixmap, rect, if active { 120 } else { 190 }, 1.0);
            let name = self.labels.tabs.get(&tab).cloned().unwrap_or_default();
            if let Some(label) = self.label(text, &name, if active { 20 } else { 90 }) {
                draw_centered(&mut pixmap, &label, rect);
            }
        }

        // Slider rows, or the hex field.
        let hsva = self.hsva;
        for (row, channel) in self.slider_rows() {
            let name = self
                .labels
                .channels
                .get(&channel)
                .cloned()
                .unwrap_or_default();
            if let Some(label) = self.label(text, &name, 40) {
                draw_centered(&mut pixmap, &label, local(row.label));
            }
            let strip = local(row.strip);
            if channel == Channel::Alpha {
                checkerboard(&mut pixmap, strip, scale);
            }
            for x in 0..strip.width {
                let fraction = x as f32 / (strip.width.max(2) - 1) as f32;
                let color = if channel == Channel::Alpha {
                    hsva.color().with_alpha((fraction * 255.0).round() as u8)
                } else {
                    hsva.with(channel, fraction * channel.max())
                        .color()
                        .with_alpha(255)
                };
                fill(
                    &mut pixmap,
                    Rect::new(strip.x + x as i32, strip.y, 1, strip.height),
                    color,
                );
            }
            outline(&mut pixmap, strip, 170, 1.0);
            let fraction = hsva.get(channel) / channel.max();
            tick(
                &mut pixmap,
                strip.x as f32 + fraction * (strip.width as f32 - 1.0),
                strip.y as f32 - 2.0,
                strip.bottom() as f32 + 2.0,
                scale,
            );
            let shown = match &self.typing {
                Some((Typing::Number(typed), text, _)) if *typed == channel => text.clone(),
                _ => format!("{}", hsva.get(channel).round()),
            };
            let typing = matches!(&self.typing, Some((Typing::Number(c), _, _)) if *c == channel);
            draw_field(self, &mut pixmap, text, local(row.field), &shown, typing);
        }
        if self.tab == Tab::Hex {
            let shown = match &self.typing {
                Some((Typing::Hex, text, _)) => text.clone(),
                _ => hsva.color().to_hex(),
            };
            let typing = matches!(&self.typing, Some((Typing::Hex, _, _)));
            draw_field(
                self,
                &mut pixmap,
                text,
                local(self.hex_field),
                &shown,
                typing,
            );
        }

        // Before and after, then the hex code.
        let preview = local(self.preview);
        checkerboard(&mut pixmap, preview, scale);
        let half = preview.width / 2;
        fill(
            &mut pixmap,
            Rect::new(preview.x, preview.y, half, preview.height),
            self.original,
        );
        fill(
            &mut pixmap,
            Rect::new(
                preview.x + half as i32,
                preview.y,
                preview.width - half,
                preview.height,
            ),
            hsva.color(),
        );
        outline(&mut pixmap, preview, 170, 1.0);
        let code = hsva.color().to_hex();
        if let Some(label) = self.label(text, &code, 60) {
            draw_centered(&mut pixmap, &label, local(self.hex_text));
        }

        let current = hsva.color().with_alpha(255);
        for (rect, color) in self.swatches.clone().into_iter().zip(COLORS) {
            let rect = local(rect);
            fill(&mut pixmap, rect, color);
            let (shade, width) = if color == current {
                (30, 2.0)
            } else {
                (170, 1.0)
            };
            outline(&mut pixmap, rect, shade, width);
        }
        outline(
            &mut pixmap,
            Rect::new(0, 0, self.panel.width, self.panel.height),
            160,
            1.0,
        );
        Some(pixmap)
    }
}

fn draw_centered(pixmap: &mut Pixmap, label: &Pixmap, rect: Rect) {
    let x = rect.x + (rect.width as i32 - label.width() as i32) / 2;
    let y = rect.y + (rect.height as i32 - label.height() as i32) / 2;
    pixmap.draw_pixmap(
        x,
        y,
        label.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}

/// A white box with a number or hex code, and a caret while typing.
fn draw_field(
    picker: &mut AdvancedPicker,
    pixmap: &mut Pixmap,
    text: &mut TextRenderer,
    rect: Rect,
    shown: &str,
    typing: bool,
) {
    fill(pixmap, rect, Color::rgb(255, 255, 255));
    outline(
        pixmap,
        rect,
        if typing { 60 } else { 170 },
        if typing { 2.0 } else { 1.0 },
    );
    let label = picker.label(text, shown, 30);
    let label_width = label.as_ref().map_or(0, |l| l.width() as i32);
    if let Some(label) = &label {
        draw_centered(pixmap, label, rect);
    }
    if typing {
        let x = rect.x + (rect.width as i32 + label_width) / 2 + 1;
        let inset = (4.0 * picker.scale).round() as i32;
        fill(
            pixmap,
            Rect::new(
                x,
                rect.y + inset,
                picker.scale.round().max(1.0) as u32,
                (rect.height as i32 - 2 * inset).max(1) as u32,
            ),
            Color::rgb(30, 30, 30),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);

    fn picker(tab: Tab) -> AdvancedPicker {
        let labels = Labels {
            tabs: HashMap::new(),
            channels: HashMap::new(),
        };
        AdvancedPicker::open(
            Rect::new(506, 400, 36, 300),
            Rect::new(509, 600, 30, 30),
            Rect::new(100, 100, 400, 600),
            1.0,
            SCREEN,
            Color::rgb(255, 0, 0),
            tab,
            labels,
        )
    }

    fn row(picker: &AdvancedPicker, channel: Channel) -> Row {
        picker
            .slider_rows()
            .into_iter()
            .find(|(_, c)| *c == channel)
            .unwrap()
            .0
    }

    #[test]
    fn channels_read_and_write_every_model() {
        let mut hsva = Hsva::from_color(Color::rgb(255, 0, 0));
        assert_eq!(hsva.get(Channel::Red), 255.0);
        assert_eq!(hsva.get(Channel::Lightness), 50.0);
        assert_eq!(hsva.get(Channel::Magenta), 100.0);
        hsva.set(Channel::Green, 255.0);
        assert_eq!(hsva.color(), Color::rgb(255, 255, 0));
        hsva.set(Channel::Hue, 240.0);
        assert_eq!(hsva.color(), Color::rgb(0, 0, 255));
        hsva.set(Channel::Lightness, 100.0);
        assert_eq!(hsva.color(), Color::rgb(255, 255, 255));
        hsva.set(Channel::Black, 100.0);
        assert_eq!(hsva.color(), Color::rgb(0, 0, 0));
        hsva.set(Channel::Alpha, 50.0);
        assert_eq!(hsva.color().a, 128);
    }

    #[test]
    fn grays_keep_their_hue() {
        let mut hsva = Hsva::from_color(Color::rgb(0, 0, 255));
        hsva.set(Channel::Saturation, 0.0);
        hsva.set(Channel::Saturation, 100.0);
        assert_eq!(hsva.color(), Color::rgb(0, 0, 255));
        hsva.set(Channel::Value, 0.0);
        hsva.set(Channel::Value, 100.0);
        assert_eq!(hsva.color(), Color::rgb(0, 0, 255));
    }

    #[test]
    fn the_ring_sets_the_hue() {
        let mut picker = picker(Tab::Rgb);
        let (cx, cy) = picker.center;
        let middle = (picker.outer + picker.inner) / 2.0;
        // Straight up is 90 degrees: yellow-green.
        let color = picker
            .press(Point::new(cx.round() as i32, (cy - middle).round() as i32))
            .unwrap();
        assert!((picker.hsva.hue - 90.0).abs() < 2.0, "{}", picker.hsva.hue);
        assert!(color.g > color.b);
    }

    #[test]
    fn the_triangle_corners_are_hue_white_and_black() {
        let mut picker = picker(Tab::Rgb);
        let corners = picker.corners();
        for (corner, expected) in corners.iter().zip([
            Color::rgb(255, 0, 0),
            Color::rgb(255, 255, 255),
            Color::rgb(0, 0, 0),
        ]) {
            // A point just inside the corner, towards the center.
            let (cx, cy) = picker.center;
            let point = Point::new(
                (corner.0 + (cx - corner.0) * 0.03).round() as i32,
                (corner.1 + (cy - corner.1) * 0.03).round() as i32,
            );
            let color = picker.press(point).unwrap();
            picker.release();
            let distance = (color.r as i32 - expected.r as i32).abs()
                + (color.g as i32 - expected.g as i32).abs()
                + (color.b as i32 - expected.b as i32).abs();
            assert!(distance < 40, "{color:?} should be close to {expected:?}");
        }
    }

    #[test]
    fn sliders_set_their_channel() {
        let mut picker = picker(Tab::Rgb);
        let blue = row(&picker, Channel::Blue);
        let color = picker
            .press(Point::new(blue.strip.right() - 1, blue.strip.y))
            .unwrap();
        assert_eq!(color, Color::rgb(255, 0, 255));
        let alpha = row(&picker, Channel::Alpha);
        let color = picker
            .press(Point::new(alpha.strip.x, alpha.strip.y))
            .unwrap();
        assert_eq!(color.a, 0);
    }

    #[test]
    fn tabs_switch_the_sliders() {
        let mut picker = picker(Tab::Rgb);
        let (cmyk, _) = picker.tabs[3];
        picker.press(Point::new(cmyk.x + 2, cmyk.y + 2));
        assert_eq!(picker.tab(), Some(Tab::Cmyk));
        assert_eq!(picker.slider_rows().len(), 5);
    }

    #[test]
    fn numbers_are_typed_and_applied() {
        let mut picker = picker(Tab::Hsv);
        let hue = row(&picker, Channel::Hue);
        picker.press(Point::new(hue.field.x + 2, hue.field.y + 2));
        assert!(picker.editing());
        picker.type_text("12x0");
        assert_eq!(picker.commit_text(), Some(Color::rgb(0, 255, 0)));
        assert!(!picker.editing());
    }

    #[test]
    fn hex_is_typed_and_applied() {
        let mut picker = picker(Tab::Hex);
        let field = picker.hex_field;
        picker.press(Point::new(field.x + 2, field.y + 2));
        picker.type_text("#00ff0080");
        assert_eq!(
            picker.commit_text(),
            Some(Color::rgb(0, 255, 0).with_alpha(128))
        );
        picker.press(Point::new(field.x + 2, field.y + 2));
        picker.type_text("12");
        assert_eq!(picker.commit_text(), None, "a partial code is ignored");
    }

    #[test]
    fn the_wheel_nudges_sliders_and_the_ring() {
        let mut picker = picker(Tab::Rgb);
        let green = row(&picker, Channel::Green);
        let color = picker
            .wheel(Point::new(green.strip.x + 5, green.strip.y + 2), 3.0)
            .unwrap();
        assert_eq!(color.g, 3);
        let (cx, cy) = picker.center;
        let middle = (picker.outer + picker.inner) / 2.0;
        let before = picker.hsva.hue;
        picker.wheel(Point::new((cx + middle) as i32, cy as i32), 5.0);
        assert!(
            (picker.hsva.hue - before - 10.0).abs() < 0.01,
            "{}",
            picker.hsva.hue
        );
    }

    #[test]
    fn draws_without_fonts() {
        assert!(picker(Tab::Hex).draw(&mut TextRenderer::new()).is_some());
    }
}
