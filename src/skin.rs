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
    // one look for everybody since 1.3.0-rc.3 – the Classic skin is gone (the setting is ignored)
    let _ = skin;
    let skin = Skin::Rack;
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

/// Horizontal gradient (left → right)
pub fn hgradient(sh: &mut Shapes, rect: Rect, left: Color32, right: Color32) {
    let mut m = epaint::Mesh::default();
    m.colored_vertex(rect.left_top(), left);
    m.colored_vertex(rect.right_top(), right);
    m.colored_vertex(rect.left_bottom(), left);
    m.colored_vertex(rect.right_bottom(), right);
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
    hline(sh, (rect.left(), rect.right()), rect.top() + 0.5, 1.0, Color32::from_rgb(0x6B, 0x76, 0x86));
    hline(sh, (rect.left(), rect.right()), rect.bottom() - 0.5, 1.0, Color32::from_rgb(0x1A, 0x1F, 0x25));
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

// ---- 2000s keys: every button gets its gloss ------------------------------------

/// Points of a rounded rectangle, clockwise from the top left
fn rounded_points(rect: Rect, r: f32) -> Vec<Pos2> {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let mut pts = Vec::with_capacity(24);
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -90.0_f32),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), 90.0),
        (Pos2::new(rect.left() + r, rect.top() + r), 180.0),
    ];
    for (c, start) in corners {
        for k in 0..=5 {
            let a = (start + 90.0 * k as f32 / 5.0).to_radians();
            pts.push(c + egui::vec2(a.cos(), a.sin()) * r);
        }
    }
    pts
}

/// A rounded rectangle filled with a vertical colour run given by `col(t)`, t = 0 top … 1 bottom
pub fn rounded_gradient(sh: &mut Shapes, rect: Rect, r: f32, col: impl Fn(f32) -> Color32) {
    let pts = rounded_points(rect, r);
    let mut m = epaint::Mesh::default();
    let h = rect.height().max(1.0);
    let c = rect.center();
    m.colored_vertex(c, col(0.5));
    for p in &pts {
        m.colored_vertex(*p, col(((p.y - rect.top()) / h).clamp(0.0, 1.0)));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    sh.push(egui::Shape::mesh(m));
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

/// The classic glossy key: light top half, a soft break in the middle, darker bottom
pub fn gloss(base: Color32) -> impl Fn(f32) -> Color32 {
    let hi = mix(base, Color32::WHITE, 0.28);
    let mid_hi = mix(base, Color32::WHITE, 0.10);
    let mid_lo = mix(base, Color32::BLACK, 0.08);
    let lo = mix(base, Color32::BLACK, 0.30);
    move |t: f32| {
        if t < 0.5 {
            mix(hi, mid_hi, t / 0.5)
        } else {
            mix(mid_lo, lo, (t - 0.5) / 0.5)
        }
    }
}

/// A bundled picture as a texture, made once and kept
fn sprite(ctx: &egui::Context, name: &'static str, bytes: &'static [u8]) -> egui::TextureHandle {
    let id = egui::Id::new(("sprite", name));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let img = crate::editor::decode_png(bytes).unwrap_or_else(|| egui::ColorImage::new([1, 1], Color32::TRANSPARENT));
    let t = ctx.load_texture(name, img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Draw a picture stretched like a 9-slice: the corners keep their size, edges and middle stretch.
/// The key pictures are 48 × 32 px with 12 px corners, made for twice the point size.
fn nine(p: &egui::Painter, tex: egui::TextureId, rect: Rect, tint: Color32, flip: bool) {
    let (tw, th, tm) = (48.0_f32, 32.0_f32, 12.0_f32);
    let m = (tm / 2.0).min(rect.width() / 2.0).min(rect.height() / 2.0);
    let xs = [rect.left(), rect.left() + m, rect.right() - m, rect.right()];
    let ys = [rect.top(), rect.top() + m, rect.bottom() - m, rect.bottom()];
    let us = [0.0, tm / tw, 1.0 - tm / tw, 1.0];
    let vs = [0.0, tm / th, 1.0 - tm / th, 1.0];
    for j in 0..3 {
        for i in 0..3 {
            let r = Rect::from_min_max(Pos2::new(xs[i], ys[j]), Pos2::new(xs[i + 1], ys[j + 1]));
            if r.width() <= 0.0 || r.height() <= 0.0 {
                continue;
            }
            let (v0, v1) = if flip { (1.0 - vs[j], 1.0 - vs[j + 1]) } else { (vs[j], vs[j + 1]) };
            let uv = Rect { min: Pos2::new(us[i], v0), max: Pos2::new(us[i + 1], v1) };
            p.image(tex, r, uv, tint);
        }
    }
}

/// Draw a key face from the key pictures (used by [`Key`], the tabs, the switches, the faders)
pub fn key_face(painter: &egui::Painter, rect: Rect, _r: f32, base: Color32, pressed: bool, _outline: Color32) {
    let ctx = painter.ctx();
    let body = sprite(ctx, "key_body", include_bytes!("../assets/key_body.png"));
    let gloss = sprite(ctx, "key_gloss", include_bytes!("../assets/key_gloss.png"));
    let edge = sprite(ctx, "key_edge", include_bytes!("../assets/key_edge.png"));
    if !pressed {
        painter.rect_filled(rect.translate(egui::vec2(0.0, 1.5)), 5.0, Color32::from_black_alpha(60));
    }
    // the body picture is grey shading: tinted a bit brighter than the key colour, its middle
    // lands on that colour
    let tint = mix(base, Color32::WHITE, 0.18);
    nine(painter, body.id(), rect, tint, pressed);
    if !pressed {
        nine(painter, gloss.id(), rect, Color32::WHITE, false);
    }
    nine(painter, edge.id(), rect, Color32::WHITE, false);
}

/// Base colour of a normal key and of a lit (selected) key
pub const KEY: Color32 = Color32::from_rgb(0x4A, 0x54, 0x62);
pub const KEY_LIT: Color32 = Color32::from_rgb(0xE8, 0x8A, 0x2C);
const KEY_EDGE: Color32 = Color32::from_rgb(0x12, 0x16, 0x1B);

/// A push button drawn as a glossy key. Same builder calls as `egui::Button` where we use them.
pub struct Key {
    text: egui::WidgetText,
    fill: Option<Color32>,
    frame: bool,
    selected: bool,
    small: bool,
    min_size: egui::Vec2,
    stroke: Option<Stroke>,
    radius: f32,
    chunky: bool,
}

impl Key {
    pub fn new(text: impl Into<egui::WidgetText>) -> Self {
        Self { text: text.into(), fill: None, frame: true, selected: false, small: false, min_size: egui::Vec2::ZERO, stroke: None, radius: 4.0, chunky: false }
    }
    pub fn fill(mut self, c: impl Into<Color32>) -> Self {
        self.fill = Some(c.into());
        self
    }
    pub fn frame(mut self, f: bool) -> Self {
        self.frame = f;
        self
    }
    pub fn selected(mut self, s: bool) -> Self {
        self.selected = s;
        self
    }
    /// a big key, easy to hit (the tabs)
    pub fn chunky(mut self) -> Self {
        self.chunky = true;
        self.radius = 5.0;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    pub fn min_size(mut self, s: egui::Vec2) -> Self {
        self.min_size = s;
        self
    }
    pub fn stroke(mut self, s: impl Into<Stroke>) -> Self {
        self.stroke = Some(s.into());
        self
    }
    pub fn corner_radius(mut self, r: impl Into<egui::CornerRadius>) -> Self {
        self.radius = r.into().nw as f32;
        self
    }
}

impl egui::Widget for Key {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let pad = if self.small {
            egui::vec2(5.0, 1.0)
        } else if self.chunky {
            egui::vec2(16.0, 7.0)
        } else {
            ui.spacing().button_padding + egui::vec2(3.0, 1.0)
        };
        let wrap_w = ui.available_width() - 2.0 * pad.x;
        let style = if self.small { egui::TextStyle::Body } else { egui::TextStyle::Button };
        let galley = self.text.into_galley(ui, Some(egui::TextWrapMode::Extend), wrap_w, style);
        let mut size = galley.size() + 2.0 * pad;
        size.y = size.y.max(if self.small { 0.0 } else { ui.spacing().interact_size.y });
        let size = size.max(self.min_size);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        if ui.is_rect_visible(rect) {
            let enabled = ui.is_enabled();
            let pressed = resp.is_pointer_button_down_on() || self.selected;
            // bright, bold-looking text with a 1 px drop shadow – readable at a glance and from the side
            let mut text_col = Color32::from_rgb(0xF6, 0xF7, 0xF9);
            let mut shadow = Color32::from_black_alpha(200);
            if self.frame {
                let mut base = match (self.selected, self.fill) {
                    (true, Some(f)) => mix(f, Color32::WHITE, 0.12),
                    (true, None) => KEY_LIT,
                    (false, f) => f.unwrap_or(KEY),
                };
                if resp.hovered() && enabled {
                    base = mix(base, Color32::WHITE, 0.10);
                }
                if !enabled {
                    // switched off: flat and dark, the label still clearly legible
                    base = mix(base, Color32::from_rgb(0x1D, 0x22, 0x28), 0.6);
                    text_col = Color32::from_gray(150);
                }
                let outline = self.stroke.map(|s| s.color).unwrap_or(KEY_EDGE);
                if enabled {
                    key_face(ui.painter(), rect, self.radius, base, pressed && !self.selected, outline);
                } else {
                    ui.painter().rect_filled(rect, 4.0, base);
                    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, KEY_EDGE), egui::StrokeKind::Inside);
                }
                if self.selected && self.fill.is_none() {
                    // lit amber key: dark text, engraved (light line under it)
                    text_col = Color32::from_rgb(0x24, 0x12, 0x04);
                    shadow = Color32::from_white_alpha(90);
                }
            } else {
                // a key without a frame (▸, ×): only the sign lights up on hover
                text_col = if resp.hovered() && enabled { AMBER } else { ui.visuals().widgets.inactive.fg_stroke.color };
                shadow = Color32::TRANSPARENT;
            }
            if !enabled && !self.frame {
                text_col = Color32::from_gray(120);
            }
            let pos = rect.center() - galley.size() / 2.0 + if pressed && self.frame && !self.selected { egui::vec2(0.0, 1.0) } else { egui::Vec2::ZERO };
            if shadow.a() > 0 {
                ui.painter().galley_with_override_text_color(pos + egui::vec2(0.0, 1.0), galley.clone(), shadow);
            }
            ui.painter().galley_with_override_text_color(pos, galley, text_col);
        }
        resp
    }
}

/// Two or more keys in one frame, exactly one lit – an either/or switch
pub fn switch<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(Color32::from_rgb(0x10, 0x14, 0x18))
        .stroke(Stroke::new(1.0, KEY_EDGE))
        .corner_radius(5.0)
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (v, label) in options {
                    let on = *value == *v;
                    if ui.add(Key::new(*label).selected(on)).clicked() && !on {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}
