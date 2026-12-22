//! Tiny PDF writer for the address plan: A4 pages, Helvetica (WinAnsi), text, lines and boxes.
//! Enough to hand a plan to someone without a print dialog in between.

pub const W: f32 = 595.28;
pub const H: f32 = 841.89;

pub struct Pdf {
    pages: Vec<String>,
    cur: String,
}

#[derive(Clone, Copy)]
pub struct Rgb(pub f32, pub f32, pub f32);

pub const BLACK: Rgb = Rgb(0.0, 0.0, 0.0);

/// WinAnsi byte for a character (what the standard fonts can show), '?' otherwise
fn win_ansi(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8,
        '\u{A0}'..='\u{FF}' => c as u32 as u8,
        '€' => 0x80,
        '‚' => 0x82,
        '„' => 0x84,
        '…' => 0x85,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '→' => b'>',
        _ => b'?',
    }
}

fn pdf_string(s: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in s.chars() {
        let b = win_ansi(c);
        if matches!(b, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b')');
    out
}

/// Rough width of a text in Helvetica – good enough to cut and wrap table cells
pub fn text_width(s: &str, size: f32, bold: bool) -> f32 {
    let em: f32 = s
        .chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | 'I' | '·' => 0.25,
            'f' | 't' | 'r' | ' ' | '(' | ')' | '-' => 0.33,
            'm' | 'w' | 'M' | 'W' => 0.85,
            'A'..='Z' => 0.68,
            '0'..='9' => 0.556,
            _ => 0.54,
        })
        .sum();
    em * size * if bold { 1.07 } else { 1.0 }
}

/// Cut a text so it fits `width` (with "…")
pub fn fit(s: &str, width: f32, size: f32, bold: bool) -> String {
    if text_width(s, size, bold) <= width {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        out.push(c);
        if text_width(&out, size, bold) + text_width("…", size, bold) > width {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}

/// Break a text into lines of at most `width`
pub fn wrap(s: &str, width: f32, size: f32, bold: bool) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let try_line = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if text_width(&try_line, size, bold) > width && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = try_line;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

impl Pdf {
    pub fn new() -> Self {
        Self { pages: Vec::new(), cur: String::new() }
    }

    pub fn new_page(&mut self) {
        if !self.cur.is_empty() {
            self.pages.push(std::mem::take(&mut self.cur));
        }
        // an empty page still needs some content
        self.cur.push_str("0 g\n");
    }

    /// Text with its baseline at `y` (measured from the top of the page)
    pub fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, color: Rgb, s: &str) {
        let font = if bold { "F2" } else { "F1" };
        self.cur.push_str(&format!(
            "{:.3} {:.3} {:.3} rg BT /{font} {size:.1} Tf {x:.2} {:.2} Td ",
            color.0,
            color.1,
            color.2,
            H - y
        ));
        // the string bytes are WinAnsi, kept as Latin-1 chars in the content string
        for b in pdf_string(s) {
            self.cur.push(b as char);
        }
        self.cur.push_str(" Tj ET\n");
    }

    /// Box from its top-left corner (y from the top): filled with `fill`, outlined with `stroke`
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: Option<Rgb>, stroke: Option<f32>) {
        if let Some(f) = fill {
            self.cur.push_str(&format!("{:.3} {:.3} {:.3} rg ", f.0, f.1, f.2));
        }
        if let Some(lw) = stroke {
            self.cur.push_str(&format!("0 0 0 RG {lw:.2} w "));
        }
        self.cur.push_str(&format!("{x:.2} {:.2} {w:.2} {h:.2} re ", H - y - h));
        self.cur.push_str(match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B\n",
            (true, false) => "f\n",
            (false, true) => "S\n",
            (false, false) => "n\n",
        });
    }

    pub fn finish(mut self) -> Vec<u8> {
        if !self.cur.is_empty() {
            self.pages.push(std::mem::take(&mut self.cur));
        }
        if self.pages.is_empty() {
            self.pages.push("0 g\n".into());
        }
        let n = self.pages.len();
        let mut objs: Vec<Vec<u8>> = Vec::new();
        // 1 catalog, 2 pages, 3 + 4 fonts, then page + content for each page
        objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 5 + i * 2)).collect();
        objs.push(format!("<< /Type /Pages /Count {n} /Kids [{}] >>", kids.join(" ")).into_bytes());
        objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec());
        objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec());
        for (i, content) in self.pages.iter().enumerate() {
            objs.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W:.2} {H:.2}] \
                     /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
                    6 + i * 2
                )
                .into_bytes(),
            );
            // content chars are all < 256: write them as single bytes
            let bytes: Vec<u8> = content.chars().map(|c| c as u32 as u8).collect();
            let mut o = format!("<< /Length {} >>\nstream\n", bytes.len()).into_bytes();
            o.extend_from_slice(&bytes);
            o.extend_from_slice(b"\nendstream");
            objs.push(o);
        }
        let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(o);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes(),
        );
        out
    }
}

/// One row of the address plan
pub struct PlanLine {
    pub name: String,
    pub uni_out: String,
    pub address: u16,
    pub len: usize,
    pub midi: String,
    pub problem: bool,
}

/// The address plan as a PDF: title, patch, legend, then a table with the start address,
/// the DIP switches drawn out and the MIDI notes – new page with the table head when full
pub fn address_plan(title: &str, patch: &str, legend: &str, heads: [&str; 5], lines: &[PlanLine], footer: &str) -> Vec<u8> {
    const M: f32 = 40.0;
    const COLS: [f32; 5] = [150.0, 88.0, 72.0, 140.0, 65.0];
    const ROW: f32 = 42.0;
    const HEAD: f32 = 18.0;
    let red = Rgb(0.8, 0.0, 0.0);
    let grey = Rgb(0.35, 0.35, 0.35);
    let mut p = Pdf::new();
    p.new_page();
    p.text(M, M + 18.0, 18.0, true, BLACK, title);
    p.text(M, M + 36.0, 11.0, false, grey, patch);
    let mut y = M + 52.0;
    let lw = COLS.iter().sum::<f32>();
    let legend_lines = wrap(legend, lw - 12.0, 9.0, false);
    let lh = legend_lines.len() as f32 * 11.5 + 8.0;
    p.rect(M, y, lw, lh, None, Some(0.6));
    for (i, l) in legend_lines.iter().enumerate() {
        p.text(M + 6.0, y + 13.0 + i as f32 * 11.5, 9.0, false, BLACK, l);
    }
    y += lh + 12.0;

    let head = |p: &mut Pdf, y: f32| {
        let mut x = M;
        for (w, h) in COLS.iter().zip(heads.iter()) {
            p.rect(x, y, *w, HEAD, Some(Rgb(0.9, 0.9, 0.9)), Some(0.5));
            p.text(x + 4.0, y + 12.5, 9.5, true, BLACK, &fit(h, w - 8.0, 9.5, true));
            x += w;
        }
    };
    head(&mut p, y);
    y += HEAD;
    let mut page = 1;
    let foot = |p: &mut Pdf, page: usize| {
        p.text(M, H - 22.0, 7.5, false, grey, &format!("{footer} · {page}"));
    };
    for l in lines {
        if y + ROW > H - M {
            foot(&mut p, page);
            p.new_page();
            page += 1;
            y = M;
            head(&mut p, y);
            y += HEAD;
        }
        let col = if l.problem { red } else { BLACK };
        let mut x = M;
        for w in COLS {
            p.rect(x, y, w, ROW, None, Some(0.5));
            x += w;
        }
        // device name: up to two lines
        let mut nl = wrap(&l.name, COLS[0] - 8.0, 10.0, true);
        nl.truncate(2);
        for (i, t) in nl.iter().enumerate() {
            p.text(M + 4.0, y + 17.0 + i as f32 * 12.0, 10.0, true, col, &fit(t, COLS[0] - 8.0, 10.0, true));
        }
        let x1 = M + COLS[0];
        let mut ul = wrap(&l.uni_out, COLS[1] - 8.0, 9.0, false);
        ul.truncate(3);
        for (i, t) in ul.iter().enumerate() {
            p.text(x1 + 4.0, y + 14.0 + i as f32 * 11.0, 9.0, false, BLACK, &fit(t, COLS[1] - 8.0, 9.0, false));
        }
        // start address big, end small
        let x2 = x1 + COLS[1];
        let a = l.address.to_string();
        p.text(x2 + 4.0, y + 24.0, 17.0, true, col, &a);
        let end = l.address as usize + l.len.max(1) - 1;
        p.text(x2 + 6.0 + text_width(&a, 17.0, true), y + 24.0, 9.0, false, grey, &format!("–{end}"));
        // DIP switches 1–9: lever up (black) = ON
        let x3 = x2 + COLS[2];
        p.text(x3 + 3.0, y + 10.0, 6.5, true, BLACK, "ON");
        for b in 0..9u16 {
            let on = (l.address >> b) & 1 == 1;
            let bx = x3 + 16.0 + b as f32 * 13.5;
            let by = y + 5.0;
            p.rect(bx, by, 11.0, 24.0, Some(Rgb(1.0, 1.0, 1.0)), Some(0.6));
            let ly = if on { by + 1.5 } else { by + 12.0 };
            p.rect(bx + 1.5, ly, 8.0, 10.5, Some(if on { BLACK } else { Rgb(1.0, 1.0, 1.0) }), Some(0.4));
            let num = (b + 1).to_string();
            p.text(bx + 5.5 - text_width(&num, 7.0, true) / 2.0, by + 33.0, 7.0, true, BLACK, &num);
        }
        let x4 = x3 + COLS[3];
        let mut ml = wrap(&l.midi, COLS[4] - 8.0, 8.5, false);
        ml.truncate(3);
        for (i, t) in ml.iter().enumerate() {
            p.text(x4 + 4.0, y + 14.0 + i as f32 * 10.5, 8.5, false, BLACK, &fit(t, COLS[4] - 8.0, 8.5, false));
        }
        y += ROW;
    }
    foot(&mut p, page);
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_plan_is_a_pdf() {
        let lines = vec![PlanLine { name: "PAR 1".into(), uni_out: "0 → Art-Net".into(), address: 1, len: 3, midi: "MIDI 1 · 0–2".into(), problem: false }];
        let pdf = address_plan("Adress-Plan", "Default", "Legende", ["a", "b", "c", "d", "e"], &lines, "Fuß");
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(pdf.windows(5).any(|w| w == b"%%EOF"));
    }

    #[test]
    fn text_fits_its_width() {
        let long = "Ein sehr langer Gerätename, der nicht in die Spalte passt";
        let f = fit(long, 60.0, 10.0, false);
        assert!(text_width(&f, 10.0, false) <= 60.0 + 0.01);
        assert!(f.chars().count() < long.chars().count());
        for l in wrap(long, 80.0, 10.0, false) {
            assert!(text_width(&l, 10.0, false) <= 80.0 + 0.01 || !l.contains(' '), "{l}");
        }
    }
}
