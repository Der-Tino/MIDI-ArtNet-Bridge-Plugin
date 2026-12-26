//! Skins: how the editor looks. A skin only changes colours, edges and the hardware
//! details (faceplate, screws, LCD readouts) – never sizes, layout or what colours mean
//! (green = running, yellow = changed, red = error, blue = info stay the same everywhere).

use nih_plug_egui::egui::{self, epaint, Color32, Pos2, Rect, Stroke};

/// One look since 1.3.0: Rack '02. The old "skin" line in ui.txt is still read (and ignored).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    Rack,
}

impl Skin {
    pub fn key(self) -> &'static str {
        "rack"
    }
    pub fn from_key(_k: &str) -> Skin {
        Skin::Rack
    }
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
pub fn apply(ctx: &egui::Context) {
    // always the dark look, whatever the system theme says – and set for both themes, or a
    // later switch of the system theme brings egui's blue default back
    ctx.options_mut(|o| o.theme_preference = egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        let mut v = egui::Visuals::dark();
        // readable on a dark stage: brighter normal text
        v.widgets.noninteractive.fg_stroke.color = Color32::from_gray(185);
        v.widgets.inactive.fg_stroke.color = Color32::from_gray(200);
        {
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

/// Sunk edge: dark on top, light at the bottom – LCD windows and panels sit inside the plate
pub fn inset(painter: &egui::Painter, rect: Rect) {
    let mut sh = Shapes::new();
    hline(&mut sh, (rect.left(), rect.right()), rect.top() + 0.5, 1.0, Color32::from_black_alpha(160));
    hline(&mut sh, (rect.left(), rect.right()), rect.bottom() - 0.5, 1.0, Color32::from_white_alpha(18));
    painter.extend(sh);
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

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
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

/// A key: body and sheen from pictures (soft gradients scale cleanly), the rim drawn as crisp
/// vector lines on top – a picture of a 1-pixel edge blurs and steps when it is stretched
pub fn key_face(painter: &egui::Painter, rect: Rect, base: Color32, pressed: bool) {
    let ctx = painter.ctx();
    let body = sprite(ctx, "key_body", include_bytes!("../assets/key_body.png"));
    let gloss = sprite(ctx, "key_gloss", include_bytes!("../assets/key_gloss.png"));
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
    // rim: dark outline, light bevel along the top and left, shade along the bottom and right
    // (light from the top left) – radius matches the corner of the body picture
    let r = 5.0_f32.min(rect.height() / 2.0);
    let clip = painter.clip_rect();
    let top = Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.center().y));
    let bottom = Rect::from_min_max(egui::pos2(rect.min.x, rect.center().y), rect.max);
    let inner = rect.shrink(1.0);
    let (hi, lo) = if pressed { (Color32::from_black_alpha(45), Color32::from_white_alpha(14)) } else { (Color32::from_white_alpha(42), Color32::from_black_alpha(55)) };
    painter.with_clip_rect(clip.intersect(top)).rect_stroke(inner, r - 1.0, Stroke::new(1.0, hi), egui::StrokeKind::Inside);
    painter.with_clip_rect(clip.intersect(bottom)).rect_stroke(inner, r - 1.0, Stroke::new(1.0, lo), egui::StrokeKind::Inside);
    painter.rect_stroke(rect, r, Stroke::new(1.0, KEY_EDGE), egui::StrokeKind::Inside);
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
    chunky: bool,
    lcd: Option<Color32>,
}

/// The font of the keys: Fira Sans SemiBold (SIL OFL 1.1) – thicker than the light body text,
/// so the labels read at a glance
pub const KEY_FONT: &str = "keys";

/// Key labels: a dark halo all round and a black shadow down-right (the light comes from the
/// top left), then the text – readable on every key colour
pub fn key_text(p: &egui::Painter, galley: std::sync::Arc<egui::Galley>, pos: Pos2, col: Color32, shadow: Color32) {
    if shadow.a() > 0 {
        let halo = Color32::from_rgba_unmultiplied(shadow.r(), shadow.g(), shadow.b(), shadow.a() / 3);
        for d in [egui::vec2(-1.0, 0.0), egui::vec2(0.0, -1.0), egui::vec2(1.0, 0.0), egui::vec2(0.0, 1.0)] {
            p.galley_with_override_text_color(pos + d, galley.clone(), halo);
        }
        p.galley_with_override_text_color(pos + egui::vec2(1.0, 1.0), galley.clone(), shadow);
    }
    p.galley_with_override_text_color(pos, galley, col);
}

/// Lay out a key label in the key font (an explicit size on the RichText stays). No style copy:
/// the key font is only the fallback, so this costs no more than a normal button.
fn key_galley(ui: &egui::Ui, text: egui::WidgetText, size: f32, own_font: bool) -> std::sync::Arc<egui::Galley> {
    let font = if own_font {
        egui::FontSelection::Style(egui::TextStyle::Body)
    } else {
        egui::FontSelection::FontId(egui::FontId::new(size, egui::FontFamily::Name(KEY_FONT.into())))
    };
    let mut job = text.into_layout_job(ui.style(), font, egui::Align::Center);
    job.wrap.max_width = f32::INFINITY;
    ui.fonts(|f| f.layout_job(job))
}

impl Key {
    pub fn new(text: impl Into<egui::WidgetText>) -> Self {
        Self { text: text.into(), fill: None, frame: true, selected: false, small: false, min_size: egui::Vec2::ZERO, chunky: false, lcd: None }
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
        self
    }
    /// a little LCD window instead of a key (status displays): the digits light in `col`
    pub fn lcd(mut self, col: Color32) -> Self {
        self.lcd = Some(col);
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
}

impl egui::Widget for Key {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let pad = if self.small {
            egui::vec2(10.0, 4.0)
        } else if self.chunky {
            egui::vec2(14.0, 4.0)
        } else {
            // room on both sides: the label never sits on the rounded edge
            ui.spacing().button_padding + egui::vec2(7.0, 3.0)
        };
        let body = ui.style().text_styles.get(&egui::TextStyle::Body).map(|f| f.size).unwrap_or(14.0);
        let size_pt = if self.small { body - 1.5 } else { body - 1.0 };
        let galley = key_galley(ui, self.text, size_pt, self.lcd.is_some());
        let mut size = galley.size() + 2.0 * pad;
        // small keys too stay big enough to read and hit
        size.y = size.y.max(if self.small { 24.0 } else { ui.spacing().interact_size.y });
        // a given height is exact (the drawer handle is slimmer than a key)
        if self.min_size.y > 0.0 {
            size.y = self.min_size.y.max(galley.size().y);
        }
        size.x = size.x.max(size.y * 1.4);
        let size = size.max(self.min_size);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        if ui.is_rect_visible(rect) {
            let enabled = ui.is_enabled();
            // egui fades everything in a switched-off area to mush; the key draws its own
            // switched-off look instead, so the label stays crisp and readable
            let mut painter = ui.painter().clone();
            painter.set_opacity(1.0);
            let p = &painter;
            let pos = rect.center() - galley.size() / 2.0;
            if let Some(col) = self.lcd {
                // a status window: sunk in, dark glass, lit digits
                p.rect_filled(rect, 3.0, LCD);
                inset(p, rect);
                if resp.hovered() {
                    p.rect_stroke(rect, 3.0, Stroke::new(1.0, col.gamma_multiply(0.6)), egui::StrokeKind::Inside);
                }
                p.galley_with_override_text_color(pos, galley, col);
                return resp;
            }
            let pressed = resp.is_pointer_button_down_on() || self.selected;
            // bright text with a dark halo and a shadow – readable at a glance and from the side
            let mut text_col = Color32::from_rgb(0xF6, 0xF7, 0xF9);
            let mut shadow = Color32::from_black_alpha(255);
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
                    // switched off: the same key, only darker – the label still clearly legible
                    base = mix(base, Color32::from_rgb(0x1D, 0x22, 0x28), 0.45);
                    text_col = Color32::from_gray(150);
                    shadow = Color32::from_black_alpha(150);
                }
                key_face(p, rect, base, pressed && !self.selected && enabled);
                if self.selected && self.fill.is_none() {
                    // lit amber key: dark text, engraved (light line under it)
                    text_col = Color32::from_rgb(0x24, 0x12, 0x04);
                    shadow = Color32::TRANSPARENT;
                    p.galley_with_override_text_color(pos + egui::vec2(0.0, 1.0), galley.clone(), Color32::from_white_alpha(80));
                }
            } else {
                // a key without a frame (▸, ×): only the sign lights up on hover
                text_col = if resp.hovered() && enabled { AMBER } else { ui.visuals().widgets.inactive.fg_stroke.color };
                shadow = Color32::TRANSPARENT;
            }
            if !enabled && !self.frame {
                text_col = Color32::from_gray(120);
            }
            let pos = pos + if pressed && self.frame && !self.selected { egui::vec2(0.0, 1.0) } else { egui::Vec2::ZERO };
            key_text(p, galley, pos, text_col, shadow);
        }
        resp
    }
}

/// An either/or switch: one key cut into segments – round at the outer ends, a shared bar
/// between them, exactly one segment lit. Mirror-symmetric for two options.
pub fn switch<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    segmented(ui, value, options, false)
}

pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)], small: bool) -> bool {
    let body = ui.style().text_styles.get(&egui::TextStyle::Body).map(|f| f.size).unwrap_or(14.0);
    let size_pt = if small { body - 1.5 } else { body - 0.5 };
    let galleys: Vec<_> = options.iter().map(|(_, l)| key_galley(ui, (*l).into(), size_pt, false)).collect();
    let h = if small { 24.0 } else { ui.spacing().interact_size.y.max(26.0) };
    let pad = if small { 10.0 } else { 14.0 };
    // all segments as wide as the widest: symmetric
    let seg_w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 2.0 * pad;
    let seg_w = seg_w.max(h * 1.3);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(seg_w * options.len() as f32, h), egui::Sense::hover());
    let mut changed = false;
    // the whole key once, unlit – the light falls across all segments alike
    key_face(ui.painter(), rect, KEY, false);
    for (i, ((v, _), galley)) in options.iter().zip(galleys).enumerate() {
        let seg = Rect::from_min_size(rect.min + egui::vec2(seg_w * i as f32, 0.0), egui::vec2(seg_w, h));
        let resp = ui.interact(seg, ui.id().with(("seg", i, rect.min.x as i32, rect.min.y as i32)), egui::Sense::click());
        let on = *value == *v;
        let clip = ui.painter().with_clip_rect(seg.intersect(ui.clip_rect()));
        if on {
            // the lit segment: the same key in amber, cut out of the whole shape
            key_face(&clip, rect, KEY_LIT, true);
        } else if resp.hovered() {
            clip.rect_filled(rect.shrink(1.5), 5.0, Color32::from_white_alpha(16));
        }
        if i > 0 {
            // the shared bar: a dark groove with a light edge
            let x = seg.left();
            let y = rect.y_range().shrink(2.0);
            ui.painter().vline(x - 0.5, y, Stroke::new(1.5, KEY_EDGE));
            ui.painter().vline(x + 1.0, y, Stroke::new(1.0, Color32::from_white_alpha(28)));
        }
        let pos = seg.center() - galley.size() / 2.0;
        if on {
            ui.painter().galley_with_override_text_color(pos + egui::vec2(0.0, 1.0), galley.clone(), Color32::from_white_alpha(80));
            ui.painter().galley_with_override_text_color(pos, galley, Color32::from_rgb(0x24, 0x12, 0x04));
        } else {
            key_text(ui.painter(), galley, pos, Color32::from_rgb(0xF6, 0xF7, 0xF9), Color32::from_black_alpha(255));
        }
        if resp.clicked() && !on {
            *value = *v;
            changed = true;
        }
    }
    changed
}
