//! A small PDF writer: A4 pages with text (the app's own font, embedded), rectangles, lines
//! and simple charts, plus page footers. Enough for clean printable reports, with no
//! browser or other program needed.

use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::io::Write as _;
use std::sync::OnceLock;

pub const PAGE_W: f32 = 595.28;
pub const PAGE_H: f32 = 841.89;
pub const MARGIN: f32 = 46.0;
const FOOTER: f32 = 30.0;

#[derive(Clone, Copy)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    fn ops(self) -> String {
        format!("{:.3} {:.3} {:.3}", self.0 as f32 / 255.0, self.1 as f32 / 255.0, self.2 as f32 / 255.0)
    }
}

struct Font {
    data: &'static [u8],
    /// Advance widths in 1/1000 em for WinAnsi codes 0–255.
    widths: [f32; 256],
    ascent: f32,
    descent: f32,
    cap: f32,
    bbox: [f32; 4],
}

/// WinAnsi (Windows-1252) code for a character, the encoding the embedded font uses.
fn encode(c: char) -> Option<u8> {
    let u = c as u32;
    if (0x20..0x7f).contains(&u) || (0xa0..=0xff).contains(&u) {
        return Some(u as u8);
    }
    Some(match c {
        '€' => 0x80,
        '‚' => 0x82,
        'ƒ' => 0x83,
        '„' => 0x84,
        '…' => 0x85,
        '†' => 0x86,
        '‡' => 0x87,
        'ˆ' => 0x88,
        '‰' => 0x89,
        'Š' => 0x8a,
        '‹' => 0x8b,
        'Œ' => 0x8c,
        'Ž' => 0x8e,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '˜' => 0x98,
        '™' => 0x99,
        'š' => 0x9a,
        '›' => 0x9b,
        'œ' => 0x9c,
        'ž' => 0x9e,
        'Ÿ' => 0x9f,
        '\t' => 0x20,
        _ => return None,
    })
}

fn decode(code: u8) -> char {
    if !(0x80..0xa0).contains(&code) {
        return code as char;
    }
    "€‚ƒ„…†‡ˆ‰ŠŒŽ‘’“”•–—˜™š›œžŸ‹".chars().find(|c| encode(*c) == Some(code)).unwrap_or(' ')
}

fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let data = epaint_default_fonts::UBUNTU_LIGHT;
        let face = ttf_parser::Face::parse(data, 0).expect("the built-in font");
        let upem = face.units_per_em() as f32;
        let scale = 1000.0 / upem;
        let space = face.glyph_index(' ').and_then(|g| face.glyph_hor_advance(g)).unwrap_or(250) as f32 * scale;
        let mut widths = [space; 256];
        for code in 32u16..=255 {
            let c = decode(code as u8);
            if let Some(adv) = face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)) {
                widths[code as usize] = adv as f32 * scale;
            }
        }
        let b = face.global_bounding_box();
        Font {
            data,
            widths,
            ascent: face.ascender() as f32 * scale,
            descent: face.descender() as f32 * scale,
            cap: face.capital_height().unwrap_or(face.ascender()) as f32 * scale,
            bbox: [b.x_min as f32 * scale, b.y_min as f32 * scale, b.x_max as f32 * scale, b.y_max as f32 * scale],
        }
    })
}

/// Characters outside the font's encoding become close equivalents (or "?").
fn clean(s: &str) -> Vec<u8> {
    s.chars()
        .flat_map(|c| match encode(c) {
            Some(b) => vec![b],
            None => match c {
                '▲' | '↑' => b"+".to_vec(),
                '▼' | '↓' => b"-".to_vec(),
                '✔' | '✓' => b"OK".to_vec(),
                '✖' | '×' => b"x".to_vec(),
                '−' => b"-".to_vec(),
                '\n' | '\r' => b" ".to_vec(),
                _ if c.is_whitespace() => b" ".to_vec(),
                _ => b"?".to_vec(),
            },
        })
        .collect()
}

fn literal(bytes: &[u8]) -> String {
    let mut out = String::from("(");
    for &b in bytes {
        match b {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(b as char);
            }
            0x20..=0x7e => out.push(b as char),
            _ => out.push_str(&format!("\\{b:03o}")),
        }
    }
    out.push(')');
    out
}

/// Width of text in points at a font size.
pub fn width(s: &str, size: f32) -> f32 {
    let f = font();
    clean(s).iter().map(|b| f.widths[*b as usize]).sum::<f32>() * size / 1000.0
}

/// Splits text into lines no wider than `max` points (long words are broken).
pub fn wrap(s: &str, size: f32, max: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in s.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if width(&candidate, size) <= max {
                line = candidate;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            // A word longer than the line: break it by characters.
            let mut piece = String::new();
            for c in word.chars() {
                piece.push(c);
                if width(&piece, size) > max && piece.chars().count() > 1 {
                    let last = piece.pop().unwrap();
                    lines.push(std::mem::take(&mut piece));
                    piece.push(last);
                }
            }
            line = piece;
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// A document being drawn. Coordinates are PDF points with y going up from the page bottom;
/// `y` is the writing position, moving down the page.
pub struct Doc {
    pages: Vec<String>,
    cur: String,
    pub y: f32,
    title: String,
}

impl Doc {
    pub fn new(title: &str) -> Doc {
        Doc { pages: Vec::new(), cur: String::new(), y: PAGE_H - MARGIN, title: title.to_string() }
    }

    pub fn left(&self) -> f32 {
        MARGIN
    }
    pub fn content_width(&self) -> f32 {
        PAGE_W - 2.0 * MARGIN
    }

    pub fn new_page(&mut self) {
        self.pages.push(std::mem::take(&mut self.cur));
        self.y = PAGE_H - MARGIN;
    }

    /// Starts a new page unless `h` points still fit. Returns whether it did.
    pub fn ensure(&mut self, h: f32) -> bool {
        if self.y - h < MARGIN + FOOTER {
            self.new_page();
            true
        } else {
            false
        }
    }

    /// Text with its baseline at `y`.
    pub fn text(&mut self, x: f32, y: f32, size: f32, color: Rgb, bold: bool, s: &str) {
        let lit = literal(&clean(s));
        if bold {
            self.cur.push_str(&format!(
                "q {c} rg {c} RG {w:.2} w BT 2 Tr /F1 {size:.2} Tf {x:.2} {y:.2} Td {lit} Tj ET Q\n",
                c = color.ops(),
                w = size * 0.032
            ));
        } else {
            self.cur.push_str(&format!("BT {} rg /F1 {size:.2} Tf {x:.2} {y:.2} Td {lit} Tj ET\n", color.ops()));
        }
    }

    pub fn text_right(&mut self, right: f32, y: f32, size: f32, color: Rgb, bold: bool, s: &str) {
        let w = width(s, size);
        self.text(right - w, y, size, color, bold, s);
    }

    /// A filled rectangle; `y` is its bottom edge.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
        self.cur.push_str(&format!("{} rg {x:.2} {y:.2} {w:.2} {h:.2} re f\n", color.ops()));
    }

    /// A rounded rectangle, filled and/or outlined.
    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Option<Rgb>, stroke: Option<Rgb>) {
        let r = r.min(w / 2.0).min(h / 2.0);
        let k = r * 0.5523;
        let (x1, y1, x2, y2) = (x, y, x + w, y + h);
        let mut p = format!("{:.2} {:.2} m ", x1 + r, y1);
        p += &format!("{:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ", x2 - r, y1, x2 - r + k, y1, x2, y1 + r - k, x2, y1 + r);
        p += &format!("{:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ", x2, y2 - r, x2, y2 - r + k, x2 - r + k, y2, x2 - r, y2);
        p += &format!("{:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ", x1 + r, y2, x1 + r - k, y2, x1, y2 - r + k, x1, y2 - r);
        p += &format!("{:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h ", x1, y1 + r, x1, y1 + r - k, x1 + r - k, y1, x1 + r, y1);
        let op = match (fill, stroke) {
            (Some(f), Some(s)) => format!("{} rg {} RG 0.8 w {p}B\n", f.ops(), s.ops()),
            (Some(f), None) => format!("{} rg {p}f\n", f.ops()),
            (None, Some(s)) => format!("{} RG 0.8 w {p}S\n", s.ops()),
            (None, None) => return,
        };
        self.cur.push_str(&op);
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, w: f32, color: Rgb) {
        self.cur.push_str(&format!("{} RG {w:.2} w {x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S\n", color.ops()));
    }

    pub fn polyline(&mut self, pts: &[(f32, f32)], w: f32, color: Rgb) {
        if pts.len() < 2 {
            return;
        }
        let mut p = format!("{} RG {w:.2} w 1 J 1 j {:.2} {:.2} m ", color.ops(), pts[0].0, pts[0].1);
        for (x, y) in &pts[1..] {
            p += &format!("{x:.2} {y:.2} l ");
        }
        p += "S\n";
        self.cur.push_str(&p);
    }

    /// A filled shape through the points (closed).
    pub fn polygon(&mut self, pts: &[(f32, f32)], color: Rgb) {
        if pts.len() < 3 {
            return;
        }
        let mut p = format!("{} rg {:.2} {:.2} m ", color.ops(), pts[0].0, pts[0].1);
        for (x, y) in &pts[1..] {
            p += &format!("{x:.2} {y:.2} l ");
        }
        p += "h f\n";
        self.cur.push_str(&p);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, fill: Rgb) {
        self.round_rect(cx - r, cy - r, 2.0 * r, 2.0 * r, r, Some(fill), None);
    }

    /// A ring arc from `from` to `to` (fractions of a half circle, left to right), as a thick line.
    #[allow(dead_code)]
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, from: f32, to: f32, w: f32, color: Rgb) {
        let n = 48;
        let pts: Vec<(f32, f32)> = (0..=n)
            .map(|i| {
                let t = from + (to - from) * i as f32 / n as f32;
                let a = std::f32::consts::PI * (1.0 - t);
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        let mut p = format!("{} RG {w:.2} w 0 J {:.2} {:.2} m ", color.ops(), pts[0].0, pts[0].1);
        for (x, y) in &pts[1..] {
            p += &format!("{x:.2} {y:.2} l ");
        }
        p += "S\n";
        self.cur.push_str(&p);
    }

    /// Writes wrapped text from the current position and moves down.
    pub fn paragraph(&mut self, s: &str, size: f32, color: Rgb, x: f32, max_w: f32) {
        let lead = size * 1.4;
        for line in wrap(s, size, max_w) {
            self.ensure(lead);
            self.y -= lead;
            self.text(x, self.y + size * 0.3, size, color, false, &line);
        }
    }

    /// Finishes the document: footers with page numbers, then the PDF bytes.
    pub fn finish(mut self, footer_left: &str) -> Vec<u8> {
        if !self.cur.is_empty() || self.pages.is_empty() {
            self.pages.push(std::mem::take(&mut self.cur));
        }
        let total = self.pages.len();
        let grey = Rgb(130, 135, 155);
        let pages: Vec<String> = self
            .pages
            .iter()
            .enumerate()
            .map(|(i, body)| {
                let mut d = Doc::new("");
                d.line(MARGIN, MARGIN + 6.0, PAGE_W - MARGIN, MARGIN + 6.0, 0.5, Rgb(220, 222, 232));
                d.text(MARGIN, MARGIN - 8.0, 8.0, grey, false, footer_left);
                d.text_right(PAGE_W - MARGIN, MARGIN - 8.0, 8.0, grey, false, &format!("Page {} of {}", i + 1, total));
                format!("{body}{}", d.cur)
            })
            .collect();
        write_pdf(&pages, &self.title)
    }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

fn write_pdf(pages: &[String], title: &str) -> Vec<u8> {
    let f = font();
    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
    let n_pages = pages.len();
    let first_page = 7;
    let total_objs = 6 + 2 * n_pages;

    let obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: Vec<u8>| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let stream = |dict: &str, data: &[u8]| -> Vec<u8> {
        let mut b = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        b.extend_from_slice(data);
        b.extend_from_slice(b"\nendstream");
        b
    };

    // 1 catalog, 2 page tree.
    obj(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: Vec<String> = (0..n_pages).map(|i| format!("{} 0 R", first_page + 2 * i)).collect();
    obj(&mut out, &mut offsets, format!("<< /Type /Pages /Kids [{}] /Count {n_pages} >>", kids.join(" ")).into_bytes());
    // 3 font, 4 descriptor, 5 font file.
    let widths: Vec<String> = (32..=255).map(|c| format!("{:.0}", f.widths[c])).collect();
    obj(
        &mut out,
        &mut offsets,
        format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /Ubuntu-Light /FirstChar 32 /LastChar 255 /Widths [{}] /Encoding /WinAnsiEncoding /FontDescriptor 4 0 R >>",
            widths.join(" ")
        )
        .into_bytes(),
    );
    obj(
        &mut out,
        &mut offsets,
        format!(
            "<< /Type /FontDescriptor /FontName /Ubuntu-Light /Flags 32 /FontBBox [{:.0} {:.0} {:.0} {:.0}] /ItalicAngle 0 /Ascent {:.0} /Descent {:.0} /CapHeight {:.0} /StemV 70 /FontFile2 5 0 R >>",
            f.bbox[0], f.bbox[1], f.bbox[2], f.bbox[3], f.ascent, f.descent, f.cap
        )
        .into_bytes(),
    );
    obj(&mut out, &mut offsets, stream(&format!("/Filter /FlateDecode /Length1 {}", f.data.len()), &deflate(f.data)));
    // 6 document information.
    let date = crate::model::today().replace('-', "");
    obj(
        &mut out,
        &mut offsets,
        format!("<< /Title {} /Producer (SEO Studio) /Creator (SEO Studio) /CreationDate (D:{date}) >>", utf16_hex(title)).into_bytes(),
    );
    // Pages and their contents.
    for (i, content) in pages.iter().enumerate() {
        let content_id = first_page + 2 * i + 1;
        obj(
            &mut out,
            &mut offsets,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .into_bytes(),
        );
        obj(&mut out, &mut offsets, stream("/Filter /FlateDecode", &deflate(content.as_bytes())));
    }
    debug_assert_eq!(offsets.len(), total_objs);

    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", total_objs + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{xref}\n%%EOF\n", total_objs + 1).as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_pdf() {
        let mut d = Doc::new("Test");
        d.text(50.0, 700.0, 12.0, Rgb(0, 0, 0), false, "Hello (world) — café £5");
        let bytes = d.finish("footer");
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
    }

    #[test]
    fn wraps_text() {
        let lines = wrap("one two three four five six seven eight nine ten", 12.0, 80.0);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| width(l, 12.0) <= 80.0));
    }
}

/// A text string for the document information (title shown by PDF viewers), as UTF-16 hex.
fn utf16_hex(s: &str) -> String {
    let mut out = String::from("<FEFF");
    for u in s.encode_utf16() {
        out += &format!("{u:04X}");
    }
    out + ">"
}
