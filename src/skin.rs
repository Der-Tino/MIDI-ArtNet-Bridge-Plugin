//! Skins: how the editor looks. A skin only changes colours, edges and the hardware
//! details (faceplate, screws, LCD readouts) – never sizes, layout or what colours mean
//! (green = running, yellow = changed, red = error, blue = info stay the same everywhere).

use nih_plug_egui::egui::{self, epaint, Color32, Pos2, Rect, Stroke};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    /// 2000s rack plugin: brushed blue-grey faceplate, amber LCDs, 70s stripes
    Rack,
    /// the plain dark look of 1.2
    Classic,
}

impl Skin {
    pub const ALL: [Skin; 2] = [Skin::Rack, Skin::Classic];

    pub fn key(self) -> &'static str {
        match self {
            Skin::Rack => "rack",
            Skin::Classic => "classic",
        }
    }

    pub fn from_key(k: &str) -> Skin {
        match k.trim() {
            "classic" | "klassisch" => Skin::Classic,
            _ => Skin::Rack,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Skin::Rack => "Rack '02",
            Skin::Classic => "Classic",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Skin {
    if CURRENT.load(Relaxed) == 1 {
        Skin::Classic
    } else {
        Skin::Rack
    }
}

/// Faceplate, stripes and LCDs are drawn
pub fn rack() -> bool {
    current() == Skin::Rack
}

// ---- Rack '02 palette -------------------------------------------------------
/// amber of the LCD digits and the lit buttons
pub const AMBER: Color32 = Color32::from_rgb(0xF0, 0xB5, 0x3A);
/// burnt orange: the subscript 2, the edge under table headings
pub const ORANGE: Color32 = Color32::from_rgb(0xE2, 0x70, 0x1F);
/// cream of printed legends
pub const CREAM: Color32 = Color32::from_rgb(0xE9, 0xDC, 0xC0);
/// LCD glass
pub const LCD: Color32 = Color32::from_rgb(0x0B, 0x14, 0x10);
const PANEL: Color32 = Color32::from_rgb(0x1D, 0x22, 0x28);
const PANEL_DEEP: Color32 = Color32::from_rgb(0x16, 0x1A, 0x1F);
const STEEL_HI: Color32 = Color32::from_rgb(0x3D, 0x46, 0x52);
const STEEL_LO: Color32 = Color32::from_rgb(0x2A, 0x30, 0x39);

/// Switch skins: sets the egui colours once (call when the skin changes and at start)
pub fn apply(ctx: &egui::Context, skin: Skin) {
    CURRENT.store(if skin == Skin::Classic { 1 } else { 0 }, Relaxed);
    ctx.style_mut(|style| {
        let mut v = egui::Visuals::dark();
        // readable on a dark stage: brighter normal text
        v.widgets.noninteractive.fg_stroke.color = Color32::from_gray(185);
        v.widgets.inactive.fg_stroke.color = Color32::from_gray(200);
        if skin == Skin::Rack {
            let r = egui::CornerRadius::same(3);
            v.panel_fill = PANEL;
            v.window_fill = Color32::from_rgb(0x23, 0x29, 0x31);
            v.window_stroke = Stroke::new(1.0, Color32::from_rgb(0x0E, 0x11, 0x14));
            v.faint_bg_color = Color32::from_rgb(0x20, 0x25, 0x2C);
            v.extreme_bg_color = Color32::from_rgb(0x0E, 0x11, 0x14);
            v.code_bg_color = LCD;
            v.text_edit_bg_color = Some(Color32::from_rgb(0x10, 0x15, 0x14));
            v.widgets.noninteractive.bg_fill = PANEL_DEEP;
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x30, 0x37, 0x40));
            v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(0xC9, 0xD0, 0xD8);
            v.widgets.inactive.bg_fill = Color32::from_rgb(0x3A, 0x42, 0x4D);
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x41, 0x4A, 0x56);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x14, 0x18, 0x1D));
            v.widgets.inactive.fg_stroke.color = Color32::from_rgb(0xE6, 0xEA, 0xEF);
            v.widgets.hovered.bg_fill = Color32::from_rgb(0x4D, 0x58, 0x66);
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x4D, 0x58, 0x66);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x8A, 0x95, 0xA3));
            v.widgets.active.bg_fill = Color32::from_rgb(0x59, 0x66, 0x7A);
            v.widgets.active.weak_bg_fill = Color32::from_rgb(0x59, 0x66, 0x7A);
            v.widgets.active.bg_stroke = Stroke::new(1.0, AMBER);
            v.widgets.open.weak_bg_fill = Color32::from_rgb(0x2C, 0x33, 0x3C);
            for w in [
                &mut v.widgets.noninteractive,
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                w.corner_radius = r;
            }
            // selected things (tabs, radio, slider fill) glow amber like a lit key
            v.selection.bg_fill = Color32::from_rgb(0xB8, 0x5E, 0x1C);
            v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(0xFF, 0xE3, 0xA3));
            v.hyperlink_color = AMBER;
            // faders: rectangular caps like on a desk
            v.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 0.55 };
            v.slider_trailing_fill = true;
        }
        style.visuals = v;
        if let Some(f) = style.text_styles.get_mut(&egui::TextStyle::Small) {
            f.size = f.size.max(11.0);
        }
    });
}

/// Shapes are collected first and painted in one go: the faceplate has to go *behind* the
/// header, so it fills a placeholder that was added before the header was laid out.
pub type Shapes = Vec<egui::Shape>;

/// Vertical gradient as a mesh (egui widgets can't do gradients)
pub fn gradient(sh: &mut Shapes, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = epaint::Mesh::default();
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.left_bottom(), bottom);
    m.colored_vertex(rect.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    sh.push(egui::Shape::mesh(m));
}

fn hline(sh: &mut Shapes, x: (f32, f32), y: f32, w: f32, c: Color32) {
    sh.push(egui::Shape::line_segment([Pos2::new(x.0, y), Pos2::new(x.1, y)], Stroke::new(w, c)));
}

/// Raised edge: light line on top, dark line at the bottom – makes a flat button a key
pub fn bevel(painter: &egui::Painter, rect: Rect) {
    let mut sh = Shapes::new();
    hline(&mut sh, (rect.left() + 2.0, rect.right() - 2.0), rect.top() + 0.5, 1.0, Color32::from_white_alpha(38));
    hline(&mut sh, (rect.left() + 2.0, rect.right() - 2.0), rect.bottom() - 0.5, 1.0, Color32::from_black_alpha(90));
    painter.extend(sh);
}

/// Sunk edge: dark on top, light at the bottom – LCD windows and panels sit inside the plate
pub fn inset(painter: &egui::Painter, rect: Rect) {
    let mut sh = Shapes::new();
    hline(&mut sh, (rect.left(), rect.right()), rect.top() + 0.5, 1.0, Color32::from_black_alpha(160));
    hline(&mut sh, (rect.left(), rect.right()), rect.bottom() - 0.5, 1.0, Color32::from_white_alpha(18));
    painter.extend(sh);
}

/// One slotted screw, slot turned by `angle` (radians) – each one a little different
pub fn screw(sh: &mut Shapes, c: Pos2, r: f32, angle: f32) {
    sh.push(egui::Shape::circle_filled(c + egui::vec2(0.0, 1.0), r, Color32::from_black_alpha(120)));
    sh.push(egui::Shape::circle_filled(c, r, Color32::from_rgb(0x6A, 0x73, 0x7E)));
    sh.push(egui::Shape::circle_filled(c - egui::vec2(r * 0.25, r * 0.25), r * 0.62, Color32::from_rgb(0xA9, 0xB2, 0xBC)));
    sh.push(egui::Shape::circle_filled(c - egui::vec2(r * 0.35, r * 0.35), r * 0.3, Color32::from_rgb(0xC9, 0xD0, 0xD8)));
    let d = egui::vec2(angle.cos(), angle.sin()) * (r * 0.8);
    sh.push(egui::Shape::line_segment([c - d, c + d], Stroke::new(r * 0.32, Color32::from_rgb(0x2B, 0x31, 0x38))));
}

/// The faceplate behind the header: brushed blue-grey steel with a light top edge,
/// fine brushing lines and four screws in the corners
pub fn faceplate(sh: &mut Shapes, rect: Rect) {
    gradient(sh, rect, STEEL_HI, STEEL_LO);
    // brushing: very faint vertical hairlines, not all equally bright
    let mut x = rect.left() + 1.0;
    let mut k = 0u32;
    while x < rect.right() {
        let a = 3 + (k * 7 % 5) as u8;
        sh.push(egui::Shape::line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_white_alpha(a)),
        ));
        x += 3.0;
        k += 1;
    }
    hline(sh, (rect.left(), rect.right()), rect.top() + 0.5, 1.0, Color32::from_rgb(0x6B, 0x76, 0x86));
    hline(sh, (rect.left(), rect.right()), rect.bottom() - 0.5, 1.0, Color32::from_rgb(0x1A, 0x1F, 0x25));
    let m = 9.0;
    let r = 4.2;
    screw(sh, Pos2::new(rect.left() + m, rect.top() + m), r, 0.6);
    screw(sh, Pos2::new(rect.right() - m, rect.top() + m), r, -0.3);
    screw(sh, Pos2::new(rect.left() + m, rect.bottom() - m), r, 1.2);
    screw(sh, Pos2::new(rect.right() - m, rect.bottom() - m), r, 0.15);
}

/// The 70s stripes under the faceplate: cream, mustard, orange, rust, brown
pub fn stripes(sh: &mut Shapes, rect: Rect) {
    let cols = [
        CREAM,
        AMBER,
        ORANGE,
        Color32::from_rgb(0xA3, 0x47, 0x1C),
        Color32::from_rgb(0x5B, 0x2D, 0x14),
    ];
    let h = rect.height() / cols.len() as f32;
    for (i, c) in cols.iter().enumerate() {
        let r = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + i as f32 * h),
            Pos2::new(rect.right(), rect.top() + (i + 1) as f32 * h),
        );
        sh.push(egui::Shape::rect_filled(r, 0.0, *c));
    }
}

/// The logo: a 5-pin MIDI socket (180° DIN) – chrome ring, black insert, key notch on top,
/// five contacts in a half circle. `glow` 0..1 lights the contacts up (incoming MIDI).
pub fn midi_socket(painter: &egui::Painter, c: Pos2, r: f32, glow: f32) {
    let mut sh = Shapes::new();
    let mut disc = |p: Pos2, rad: f32, col: Color32| sh.push(egui::Shape::circle_filled(p, rad, col));
    // chrome ring: a few circles from dark to light give the round edge
    disc(c + egui::vec2(0.0, 1.5), r, Color32::from_black_alpha(110));
    disc(c, r, Color32::from_rgb(0x4B, 0x55, 0x62));
    disc(c - egui::vec2(r * 0.06, r * 0.08), r * 0.93, Color32::from_rgb(0x9A, 0xA4, 0xB0));
    disc(c - egui::vec2(r * 0.12, r * 0.16), r * 0.62, Color32::from_rgb(0xD5, 0xDC, 0xE3));
    disc(c, r * 0.8, Color32::from_rgb(0x9A, 0xA4, 0xB0));
    // black insert
    disc(c, r * 0.74, Color32::from_rgb(0x14, 0x17, 0x1B));
    sh.push(egui::Shape::circle_stroke(c, r * 0.74, Stroke::new(1.0, Color32::BLACK)));
    // key notch on top
    let n = Rect::from_center_size(Pos2::new(c.x, c.y - r * 0.68), egui::vec2(r * 0.22, r * 0.2));
    sh.push(egui::Shape::rect_filled(n, 1.0, Color32::from_rgb(0x4B, 0x55, 0x62)));
    // five contacts: 3, 4:30, 6, 7:30 and 9 o'clock
    let dim = Color32::from_rgb(0x8A, 0x63, 0x1E);
    let g = glow.clamp(0.0, 1.0);
    let col = dim.lerp_to_gamma(AMBER, 0.55 + 0.45 * g);
    for k in 0..5 {
        let a = std::f32::consts::PI * (k as f32) / 4.0;
        let p = c + egui::vec2(a.cos(), a.sin()) * (r * 0.47);
        if g > 0.02 {
            sh.push(egui::Shape::circle_filled(p, r * 0.17, AMBER.gamma_multiply(0.25 * g)));
        }
        sh.push(egui::Shape::circle_filled(p, r * 0.095, col));
    }
    painter.extend(sh);
}
