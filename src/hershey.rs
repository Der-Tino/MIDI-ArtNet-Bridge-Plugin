//! Hershey Simplex (futural.jhf): a stroke font made in 1967 to draw text on vector CRTs.
//! The scope draws it the way a beam would: as lines, not as filled glyphs.
//! Font data: Dr. A. V. Hershey (U.S. National Bureau of Standards); format by James Hurt,
//! Cognition, Inc. – see assets/fonts/Hershey-LICENSE.txt.

use nih_plug_egui::egui;
use std::sync::OnceLock;

const DATA: &str = include_str!("../assets/fonts/futural.jhf");

pub struct Glyph {
    left: i16,
    right: i16,
    strokes: Vec<Vec<(i16, i16)>>,
}

fn glyphs() -> &'static [Glyph] {
    static G: OnceLock<Vec<Glyph>> = OnceLock::new();
    G.get_or_init(|| {
        let mut out = Vec::new();
        let mut lines = DATA.lines().map(|l| l.trim_end_matches('\r'));
        while let Some(line) = lines.next() {
            if line.len() < 8 || !line.is_ascii() {
                continue;
            }
            let n: usize = line[5..8].trim().parse().unwrap_or(0);
            let mut data = line[8..].to_string();
            while data.len() < n * 2 {
                match lines.next() {
                    Some(l) => data.push_str(l),
                    None => break,
                }
            }
            let b = data.as_bytes();
            if n == 0 || b.len() < n * 2 {
                continue;
            }
            let v = |c: u8| c as i16 - b'R' as i16;
            let mut g = Glyph { left: v(b[0]), right: v(b[1]), strokes: Vec::new() };
            let mut cur = Vec::new();
            for k in 1..n {
                let (x, y) = (b[2 * k], b[2 * k + 1]);
                if x == b' ' && y == b'R' {
                    if cur.len() > 1 {
                        g.strokes.push(std::mem::take(&mut cur));
                    } else {
                        cur.clear();
                    }
                    continue;
                }
                cur.push((v(x), v(y)));
            }
            if cur.len() > 1 {
                g.strokes.push(cur);
            }
            out.push(g);
        }
        out
    })
}

fn glyph(c: char) -> Option<&'static Glyph> {
    let i = (c as u32).checked_sub(32)? as usize;
    glyphs().get(i).filter(|_| (c as u32) < 127)
}

/// pixels per font unit: digits are 21 units tall, sized like the other scope fonts
fn unit(size: f32) -> f32 {
    size * 0.62 / 21.0
}

pub fn width(text: &str, size: f32) -> f32 {
    text.chars().filter_map(glyph).map(|g| (g.right - g.left) as f32).sum::<f32>() * unit(size)
}

/// The text as beam paths in screen coordinates, placed like `Painter::text`
pub fn paths(pos: egui::Pos2, align: egui::Align2, text: &str, size: f32) -> Vec<Vec<egui::Pos2>> {
    let u = unit(size);
    let r = align.anchor_size(pos, egui::vec2(width(text, size), size));
    // digits and capitals run from −12 to +9: centre that span on the box
    let cy = r.center().y;
    let mut x = r.left();
    let mut out = Vec::new();
    for g in text.chars().filter_map(glyph) {
        for s in &g.strokes {
            out.push(
                s.iter()
                    .map(|&(px, py)| egui::pos2(x + (px - g.left) as f32 * u, cy + (py as f32 + 1.5) * u))
                    .collect(),
            );
        }
        x += (g.right - g.left) as f32 * u;
    }
    out
}
