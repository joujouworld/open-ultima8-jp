//! Text in a modern typeface, laid out as the original lays its text out but drawn at the
//! screen's own resolution so it reads easily: books and scrolls in EB Garamond, speech (when
//! chosen) in Atkinson Hyperlegible (both SIL OFL: assets/OFL.txt). Sizes are in game pixels;
//! layout is in 1/64ths of one so it's the same at any scale.
use ab_glyph::{point, Font, FontRef, GlyphId, PxScale, ScaleFont};
use u8data::font::{typeset, TextImage};

static TTF: &[u8] = include_bytes!("../assets/EBGaramond08-Regular.ttf");
static SPEECH_TTF: &[u8] = include_bytes!("../assets/AtkinsonHyperlegible-Bold.ttf");
/// Japanese fallback (a Noto Sans CJK JP subset, SIL OFL): kana, full-width
/// punctuation, ASCII, and the kanji the test translation uses.
static JP_TTF: &[u8] = include_bytes!("../assets/NotoSansJP-subset.otf");
/// Text size (em), and ink: a dark brown-black.
const SIZE: f32 = 9.0;
const INK: [u8; 3] = [38, 26, 20];
/// Fixed-point units per game pixel.
const UNIT: f32 = 64.0;

/// The black ring's radius in screen pixels at `ss` screen pixels per game
/// pixel (about half a game pixel, never less than one screen pixel). An
/// outlined image is this much wider and taller on every side, so callers
/// offset by it to keep the lettering itself where they meant it.
pub fn outline_ring(ss: u32) -> i32 {
    (ss as f32 * 0.6).round().max(1.0) as i32
}

#[derive(Clone)]
pub struct PageFont {
    primary: FontRef<'static>,
    fallback: FontRef<'static>,
    size: f32,
}

impl PageFont {
    pub fn new() -> Self {
        Self::with(TTF, SIZE)
    }

    fn with(ttf: &'static [u8], size: f32) -> Self {
        let primary = FontRef::try_from_slice(ttf).expect("bundled font");
        // Never let the Japanese subset take the whole program down: if it fails
        // to parse, fall back to the primary font (Japanese just won't render).
        let fallback = FontRef::try_from_slice(JP_TTF).unwrap_or_else(|e| {
            crate::diag(&format!("pagefont: Japanese font failed to parse: {e:?}"));
            primary.clone()
        });
        Self { primary, fallback, size }
    }

    /// Its size, game pixels to the em.
    pub fn size(&self) -> f32 {
        self.size
    }

    /// The speech type, `size` game pixels to the em.
    pub fn speech(size: f32) -> Self {
        Self::with(SPEECH_TTF, size)
    }

    /// The book type at `size` game pixels to the em (Japanese book text at the
    /// original 9 was hard to read; the speech text size setting drives this).
    pub fn book(size: f32) -> Self {
        Self::with(TTF, size)
    }

    /// The font and glyph for `c`: Japanese (and anything the primary lacks) falls
    /// back to the Japanese subset.
    fn glyph(&self, c: char) -> (FontRef<'static>, GlyphId) {
        let g = self.primary.glyph_id(c);
        if crate::jp::has_japanese(&c.to_string()) || g.0 == 0 {
            (self.fallback.clone(), self.fallback.glyph_id(c))
        } else {
            (self.primary.clone(), g)
        }
    }

    /// Width of `s` set at `size` game pixels to the em, in game pixels.
    pub fn text_width(&self, s: &str, size: f32) -> f32 {
        self.width(s, size)
    }

    /// Width of `s` at `px` per em, in pixels.
    fn width(&self, s: &str, px: f32) -> f32 {
        let mut prev: Option<(bool, GlyphId)> = None;
        s.chars()
            .map(|c| {
                let (font, g) = self.glyph(c);
                let f = font.as_scaled(PxScale::from(px));
                let jp = crate::jp::has_japanese(&c.to_string());
                let k = match prev {
                    Some((pjp, p)) if pjp == jp => f.kern(p, g),
                    _ => 0.0,
                };
                prev = Some((jp, g));
                k + f.h_advance(g)
            })
            .sum()
    }

    /// Line height and spacing, in game pixels (the taller of the two fonts, so
    /// Japanese lines don't clip).
    fn lines(&self) -> (f32, f32) {
        let m = |font: &FontRef| {
            let f = font.as_scaled(PxScale::from(self.size));
            (f.ascent() - f.descent(), f.ascent() - f.descent() + f.line_gap())
        };
        let (a, b) = (m(&self.primary), m(&self.fallback));
        (a.0.max(b.0), a.1.max(b.1))
    }

    /// The pages `text` fills, `page` (w, h) game pixels each — `*` starts a new one.
    pub fn pages(&self, text: &str, page: (u32, u32)) -> Vec<Vec<String>> {
        self.layout(text, page.0, page.1 as f32 * UNIT, true).into_iter().map(|p| p.0).collect()
    }

    /// Speech's pages, `width` game pixels wide and `rows` lines high (`*` and `~` break lines),
    /// each with the text it took.
    pub fn speech_pages<'a>(&self, text: &'a str, width: u32, rows: u32) -> Vec<(Vec<String>, &'a str)> {
        let (h, skip) = self.lines();
        self.layout(text, width, (h + skip * (rows.max(1) - 1) as f32) * UNIT, false)
    }

    fn layout<'a>(&self, text: &'a str, width: u32, height: f32, paging: bool) -> Vec<(Vec<String>, &'a str)> {
        let w = |s: &[u8]| (self.width(&String::from_utf8_lossy(s), self.size) * UNIT).ceil() as u32;
        let (h, skip) = self.lines();
        let units = ((h * UNIT) as u32, (skip * UNIT) as u32);
        let size = (width * UNIT as u32, Some(height.ceil() as u32));
        let mut pages = vec![];
        let mut rest = text;
        while !rest.is_empty() {
            let (lines, used) = typeset(rest, w, units, size, paging, false);
            let mut used = used.clamp(1, rest.len());
            while !rest.is_char_boundary(used) {
                used += 1;
            }
            pages.push((lines, &rest[..used]));
            rest = &rest[used..];
            if !paging {
                rest = rest.trim_start();
            }
        }
        pages
    }

    /// A page's lines drawn at `ss` screen pixels per game pixel: ink colour, coverage as alpha.
    pub fn render(&self, lines: &[String], ss: u32) -> TextImage {
        self.render_ink(lines, self.size, ss, INK)
    }

    /// Lines in `ink` ringed in black (about half a game pixel), to read over the map.
    pub fn render_outlined(&self, lines: &[String], ss: u32, ink: [u8; 3]) -> TextImage {
        self.render_outlined_ink(lines, self.size, ss, ink)
    }

    /// Lines at `size` game pixels per em in `ink`, ringed in black, for light
    /// lettering on a dark ground (the quit question's stone window).
    pub fn render_outlined_ink(&self, lines: &[String], size: f32, ss: u32, ink: [u8; 3]) -> TextImage {
        let t = self.render_ink(lines, size, ss, ink);
        let r = outline_ring(ss);
        let (w, h) = (t.w as i32 + 2 * r, t.h as i32 + 2 * r);
        let a = |x: i32, y: i32| match (0..t.w as i32).contains(&x) && (0..t.h as i32).contains(&y) {
            true => t.rgba[((y * t.w as i32 + x) * 4 + 3) as usize] as u32,
            false => 0,
        };
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as i32 % w - r, i as i32 / w - r);
            let ring =
                (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))).filter(|(dx, dy)| dx * dx + dy * dy <= r * r);
            let (f, o) = (a(x, y), ring.map(|(dx, dy)| a(x + dx, y + dy)).max().unwrap_or(0));
            let alpha = f.max(o);
            if alpha > 0 {
                // (the type over its black ring: its colour weighed by its own coverage)
                let c = ink.map(|c| (c as u32 * f / alpha) as u8);
                px.copy_from_slice(&[c[0], c[1], c[2], alpha as u8]);
            }
        }
        TextImage { w: w as u32, h: h as u32, rgba }
    }

    /// Lines at `size` game pixels per em, each centred in `width` game pixels
    /// (a grave's or plaque's words on their stone).
    pub fn render_centered_ink(
        &self,
        lines: &[String],
        size: f32,
        ss: u32,
        ink: [u8; 3],
        width: i32,
    ) -> TextImage {
        let w = (width.max(1) as u32 * ss).max(1);
        let mut out: Option<TextImage> = None;
        for line in lines {
            let img = self.render_ink(std::slice::from_ref(line), size, ss, ink);
            let gap = if out.is_some() { (size * ss as f32 * 0.3) as u32 } else { 0 };
            let h = out.as_ref().map_or(img.h, |o: &TextImage| o.h + gap + img.h);
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            let mut put = |src: &TextImage, x0: i32, y0: i32, rgba: &mut Vec<u8>| {
                for y in 0..src.h as i32 {
                    for x in 0..src.w as i32 {
                        let (dx, dy) = (x0 + x, y0 + y);
                        if (0..w as i32).contains(&dx) && (0..h as i32).contains(&dy) {
                            let s = ((y as u32 * src.w + x as u32) * 4) as usize;
                            let d = ((dy as u32 * w + dx as u32) * 4) as usize;
                            if src.rgba[s + 3] > rgba[d + 3] {
                                rgba[d..d + 4].copy_from_slice(&src.rgba[s..s + 4]);
                            }
                        }
                    }
                }
            };
            let y0 = out.as_ref().map_or(0, |o: &TextImage| o.h as i32 + gap as i32);
            if let Some(prev) = &out {
                put(prev, 0, 0, &mut rgba);
            }
            put(&img, (w as i32 - img.w as i32) / 2, y0, &mut rgba);
            out = Some(TextImage { w, h, rgba });
        }
        out.unwrap_or(TextImage { w, h: 1, rgba: vec![0; (w * 4) as usize] })
    }

    /// Lines at `size` game pixels per em, in `ink` (the settings panel's light type).
    pub fn render_ink(&self, lines: &[String], size: f32, ss: u32, ink: [u8; 3]) -> TextImage {
        let px = size * ss as f32;
        let f = self.primary.as_scaled(PxScale::from(px));
        let jf = self.fallback.as_scaled(PxScale::from(px));
        let ascent = f.ascent().max(jf.ascent());
        let descent = f.descent().min(jf.descent());
        let (_, skip) = self.lines();
        let skip = skip * size / self.size * ss as f32;
        let w = lines.iter().map(|l| self.width(l, px).ceil() as u32).max().unwrap_or(0).max(1) + 2;
        let h = (skip * lines.len().max(1) as f32 - skip + ascent - descent).ceil() as u32 + 2;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (i, l) in lines.iter().enumerate() {
            let base = ascent + skip * i as f32;
            let (mut x, mut prev): (f32, Option<(bool, GlyphId)>) = (0.0, None);
            for c in l.chars() {
                let (font, g) = self.glyph(c);
                let scaled = font.as_scaled(PxScale::from(px));
                let jp = crate::jp::has_japanese(&c.to_string());
                if let Some((pjp, p)) = prev {
                    if pjp == jp {
                        x += scaled.kern(p, g);
                    }
                }
                prev = Some((jp, g));
                if let Some(o) = font.outline_glyph(g.with_scale_and_position(px, point(x, base))) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, c| {
                        let (x, y) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                        if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                            let d = ((y as u32 * w + x as u32) * 4) as usize;
                            let a = (c.clamp(0.0, 1.0) * 255.0) as u8;
                            let a = rgba[d + 3].max(a);
                            rgba[d..d + 4].copy_from_slice(&[ink[0], ink[1], ink[2], a]);
                        }
                    });
                }
                x += scaled.h_advance(g);
            }
        }
        TextImage { w, h, rgba }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_wrap_break_and_draw_crisp() {
        let f = PageFont::new();
        let pages = f.pages("A heading~~Body text that goes on well past the width of one line.*Page two.", (123, 129));
        assert_eq!(pages.len(), 2, "* starts a page");
        assert_eq!(pages[0][..2], ["A heading", ""]);
        assert!(pages[0].len() > 3, "wrapped: {:?}", pages[0]);
        assert_eq!(pages[1], ["Page two."]);
        // Lines fit the page, and drawing at 3× makes an image up to 3× the page.
        let img = f.render(&pages[0], 3);
        assert!(img.w <= 123 * 3 + 2 && img.h <= 129 * 3, "{}×{}", img.w, img.h);
        assert!(img.rgba.chunks(4).any(|p| p[3] > 0 && p[3] < 255), "anti-aliased");
    }

    #[test]
    fn japanese_wraps_by_character_and_draws() {
        let f = PageFont::speech(11.0);
        let text = "ええ、テネブレ、永遠の黄昏の街です。これほど美しい場所はないと言われます。";
        let pages = f.speech_pages(text, 194, 5);
        assert_eq!(pages.len(), 1);
        assert!(pages[0].0.len() > 1, "wrapped: {:?}", pages[0].0);
        for line in &pages[0].0 {
            assert!(f.width(line, 11.0) <= 194.0, "line fits: {line}");
        }
        let img = f.render_outlined(&pages[0].0, 2, [255, 255, 255]);
        assert!(img.rgba.chunks(4).filter(|p| p[3] > 0).count() > 500, "Japanese glyphs drawn");
    }

    #[test]
    fn outlined_ink_takes_a_size_and_rings_in_black() {
        let f = PageFont::new();
        let lines = ["ゲームを終了しますか？".to_string()];
        let plain = f.render_ink(&lines, 11.0, 2, [255, 244, 214]);
        let img = f.render_outlined_ink(&lines, 11.0, 2, [255, 244, 214]);
        let r = outline_ring(2) as u32;
        assert_eq!((img.w, img.h), (plain.w + 2 * r, plain.h + 2 * r), "the ring pads every side");
        // Bright lettering and black ring pixels both present.
        assert!(img.rgba.chunks(4).any(|p| p[3] > 200 && p[0] > 200), "bright ink");
        assert!(img.rgba.chunks(4).any(|p| p[3] > 200 && p[0] < 40), "black ring");
        // A bigger size really is bigger (the credits' Japanese at 12 over 9).
        let small = f.render_ink(&lines, 9.0, 1, [255, 255, 255]);
        let big = f.render_ink(&lines, 12.0, 1, [255, 255, 255]);
        assert!(big.w > small.w * 5 / 4 && big.h > small.h, "{}x{} over {}x{}", big.w, big.h, small.w, small.h);
    }
}
