//! The credits and quotes (main menu): the decoded text scrolled up a black 320×200 screen under
//! its section title and a red rule, as the original's CreditsGump lays it out — names in
//! yellow, roles in red, both centred; quotes' speakers indented; blank lines 48 pixels; runs of
//! `&` a short red rule; a new section pauses on a gap before its title takes over.
use u8data::font::{Fonts, TextImage};
use u8data::palette::Palette;
use u8render::{text, Canvas};

const RED_FONT: usize = 6;
/// Ink for Japanese lines (the bitmap fonts' red and yellow, roughly; the red
/// a little brighter, as thin strokes at this size need it on black).
const RED_INK: [u8; 3] = [242, 84, 84];
const YELLOW_INK: [u8; 3] = [240, 220, 80];
/// Japanese type sizes, game pixels to the em: the roll's roles and the
/// section title above it. (At 9 the Japanese sat visibly smaller than the
/// English names' bitmap lettering and was hard to read; 12 puts a kanji at
/// about the names' height, and the longest title — twelve full-width
/// characters — still fits its 192-pixel room at 14.)
const JP_SIZE: f32 = 12.0;
const JP_TITLE_SIZE: f32 = 14.0;

/// One part of a roll, laid out: the original's bitmap lettering, or Japanese
/// in the readable type (the game's fonts have no Japanese). Japanese is kept
/// as lines and drawn at the canvas's own resolution when shown — rendered
/// once at 1× and scaled up, its strokes broke up and were hard to read,
/// unlike speech and books, which are set at the screen's resolution.
enum Part {
    Bitmap(TextImage),
    Jp {
        lines: Vec<String>,
        ink: [u8; 3],
        size: f32,
        /// Its size in game pixels (the layout's measure, from a 1× render).
        w: i32,
        h: i32,
        /// The last render, at the canvas scale it was made for.
        img: std::cell::RefCell<Option<(u32, TextImage)>>,
    },
}

impl Part {
    fn w(&self) -> i32 {
        match self {
            Part::Bitmap(img) => img.w as i32,
            Part::Jp { w, .. } => *w,
        }
    }
    fn h(&self) -> i32 {
        match self {
            Part::Bitmap(img) => img.h as i32,
            Part::Jp { h, .. } => *h,
        }
    }
    /// Draw with its top-left at game pixel (x, y) on a canvas of `ss` pixels
    /// a game pixel. A centred part is centred in `room` game pixels from x
    /// (by its rendered width, which can differ a pixel from the layout's).
    fn draw(&self, canvas: &mut Canvas, ss: u32, x: i32, y: i32, room: Option<i32>) {
        match self {
            Part::Bitmap(img) => {
                let x = room.map_or(x, |r| x + (r - img.w as i32) / 2);
                text::draw_plain(canvas, ss, img, x, y);
            }
            Part::Jp { lines, ink, size, img, .. } => {
                let mut img = img.borrow_mut();
                if img.as_ref().map(|(s, _)| *s) != Some(ss) {
                    let f = crate::pagefont::PageFont::speech(*size);
                    *img = Some((ss, f.render_ink(lines, *size, ss, *ink)));
                }
                let img = &img.as_ref().unwrap().1;
                let s = ss as i32;
                let x = room.map_or(x * s, |r| x * s + (r * s - img.w as i32) / 2);
                text::draw_blended(canvas, img, x, y * s);
            }
        }
    }
}

/// One part of a roll, translated where the table covers it: Japanese in the
/// readable type at `jp_size`, the rest as the original.
fn render_part(
    font: usize,
    part: &str,
    room: u32,
    centred: bool,
    jp_size: f32,
    fonts: &Fonts,
    pal: &Palette,
) -> Part {
    let ja = crate::jp::translate(part);
    if crate::jp::has_japanese(&ja) {
        let f = crate::pagefont::PageFont::speech(jp_size);
        let lines: Vec<String> = f.speech_pages(&ja, room, 99).into_iter().flat_map(|(l, _)| l).collect();
        let ink = if font == YELLOW_FONT { YELLOW_INK } else { RED_INK };
        // Measured at 1× for the layout; drawn at the canvas's resolution.
        let m = f.render_ink(&lines, jp_size, 1, ink);
        return Part::Jp {
            lines,
            ink,
            size: jp_size,
            w: m.w as i32,
            h: m.h as i32,
            img: std::cell::RefCell::new(None),
        };
    }
    let wrapped = fonts.wrap(font, part, room);
    Part::Bitmap(if centred {
        fonts.render(font, &wrapped, pal, None)
    } else {
        fonts.render_left(font, &wrapped, pal)
    })
}
const YELLOW_FONT: usize = 8;
/// The scroll window inside the 320×200 screen, and the title above it.
const SCROLL: [i32; 4] = [32, 44, 256, 156];
const TITLE: (i32, i32, u32) = (64, 34, 192);
const RULE_COLOUR: [u8; 4] = [0xD4, 0x30, 0x30, 0xFF];
/// Scrolling speed (pixels a second: one every other tick) and the pause before closing.
const SPEED: f32 = 15.0;
const LINGER: f32 = 4.0;
/// Space a blank line, and a new section, take.
const BLANK: i32 = 48;
const SECTION_GAP: i32 = 160;

/// Which list: the credits (paragraphs close together) or the quotes (spaced out).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roll {
    Credits,
    Quotes,
}

impl Roll {
    /// Its file (`{}`: the language's letter, see [`u8data::lang`]).
    pub fn file(self) -> &'static str {
        match self {
            Roll::Credits => "STATIC/{}CREDITS.DAT",
            Roll::Quotes => "STATIC/QUOTES.DAT",
        }
    }
    /// MUSIC.FLX song played under it.
    #[cfg_attr(not(feature = "audio"), allow(dead_code))]
    pub fn song(self) -> u8 {
        match self {
            Roll::Credits => 51,
            Roll::Quotes => 113,
        }
    }
    fn paragraph_gap(self) -> i32 {
        match self {
            Roll::Credits => 24,
            Roll::Quotes => 80,
        }
    }
}

enum Mark {
    /// Text at x in the scroll window; centred in the window if the flag is set.
    Text(Part, i32, bool),
    Rule(i32, i32),
}

pub struct Scroller {
    /// What's laid out, at heights from the top of the roll: text (at x) and rules (x, width).
    marks: Vec<(i32, Mark)>,
    /// Section titles and where they take over.
    titles: Vec<(i32, Part)>,
    height: i32,
    offset: f32,
    linger: f32,
}

impl Scroller {
    pub fn new(roll: Roll, lines: &[String], fonts: &Fonts, pal: &Palette) -> Self {
        let mut s = Scroller { marks: vec![], titles: vec![], height: 0, offset: 0.0, linger: 0.0 };
        let mut y = 0;
        for line in lines.iter().filter(|l| !l.is_empty()) {
            if let Some(t) = line.strip_prefix('+') {
                let title = t.split('*').next().unwrap_or("");
                let img = render_part(RED_FONT, title, TITLE.2, true, JP_TITLE_SIZE, fonts, pal);
                if !s.titles.is_empty() {
                    s.titles.push((y, img));
                    y += SECTION_GAP;
                } else {
                    s.titles.push((0, img));
                }
                continue;
            }
            let (mut font, mut centred, mut indent) = (RED_FONT, false, 0);
            let mut rest = line.as_str();
            loop {
                let marked = rest.chars().next().filter(|c| "+&}~@".contains(*c));
                if let Some(m) = marked {
                    rest = &rest[1..];
                    match m {
                        '&' => (font, centred, indent) = (YELLOW_FONT, true, 0),
                        '}' => (font, centred, indent) = (RED_FONT, true, 0),
                        '~' => (font, centred, indent) = (YELLOW_FONT, false, 32),
                        _ => {} // '@': the end
                    }
                }
                let (part, more) = match rest.find('*') {
                    Some(k) => (&rest[..k], Some(&rest[k + 1..])),
                    None => (rest, None),
                };
                if marked.is_none() && part.is_empty() {
                    y += BLANK;
                } else if part.starts_with('&') {
                    let w = (part.len() as i32 * 8).min(192);
                    s.marks.push((y + 3, Mark::Rule(SCROLL[2] / 2 - w / 2, w)));
                    y += 7;
                } else if !part.is_empty() {
                    let room = (SCROLL[2] - indent) as u32;
                    let img = render_part(font, part, room, centred, JP_SIZE, fonts, pal);
                    let h = img.h();
                    s.marks.push((y, Mark::Text(img, indent, centred)));
                    y += h;
                }
                match more {
                    Some(m) if !m.is_empty() => rest = m,
                    _ => break,
                }
            }
            y += roll.paragraph_gap();
        }
        s.height = y;
        s
    }

    /// Advance `dt` seconds. True once it has all gone by (and lingered): close it.
    pub fn tick(&mut self, dt: f32) -> bool {
        if self.offset < self.height as f32 {
            self.offset += SPEED * dt;
            return false;
        }
        self.linger += dt;
        self.linger >= LINGER
    }

    /// Draw the whole screen, centred in a vw×vh view.
    pub fn draw(&self, canvas: &mut Canvas, ss: u32, (vw, vh): (u32, u32)) {
        canvas.fill([0, 0, 0, 255]);
        let (ox, oy) = ((vw as i32 - 320) / 2, (vh as i32 - 200) / 2);
        let top = oy + SCROLL[1];
        // The roll starts below the window and rises through it.
        let at = |y: i32| top + SCROLL[3] + y - self.offset as i32;
        for (y, m) in &self.marks {
            let sy = at(*y);
            if sy > oy + 200 || sy < top - 64 {
                continue;
            }
            match m {
                Mark::Text(part, x, centred) => {
                    part.draw(canvas, ss, ox + SCROLL[0] + x, sy, centred.then_some(SCROLL[2]))
                }
                Mark::Rule(x, w) => text::block(canvas, ss, [ox + SCROLL[0] + x, sy, *w, 1], RULE_COLOUR),
            }
        }
        // Black above and below the window, then the title and its rule.
        text::block(canvas, ss, [0, 0, vw as i32, top], [0, 0, 0, 255]);
        text::block(canvas, ss, [0, oy + 200, vw as i32, vh as i32], [0, 0, 0, 255]);
        let shown = self.offset as i32 - SCROLL[3];
        if let Some((_, title)) = self.titles.iter().rev().find(|(y, _)| *y <= shown.max(0)) {
            title.draw(canvas, ss, ox + TITLE.0, oy + TITLE.1 - title.h(), Some(TITLE.2 as i32));
        }
        text::block(canvas, ss, [ox + TITLE.0, oy + 41, TITLE.2 as i32, 1], RULE_COLOUR);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Japanese is set at the canvas's resolution, not rendered at 1× and
    /// scaled up: at 3× it covers about three times the width, with
    /// anti-aliased (part-alpha) edge pixels.
    #[test]
    fn japanese_draws_crisp_at_canvas_scale() {
        let lines = vec!["プログラミングチーム".to_string()];
        let f = crate::pagefont::PageFont::speech(JP_TITLE_SIZE);
        let m = f.render_ink(&lines, JP_TITLE_SIZE, 1, RED_INK);
        let part = Part::Jp {
            lines,
            ink: RED_INK,
            size: JP_TITLE_SIZE,
            w: m.w as i32,
            h: m.h as i32,
            img: std::cell::RefCell::new(None),
        };
        assert_eq!((part.w(), part.h()), (m.w as i32, m.h as i32));
        let (w, h) = (640u32, 120u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        part.draw(&mut Canvas::new(&mut px, w, h), 3, 0, 0, Some(192));
        let cols: Vec<u32> = (0..w)
            .filter(|&x| (0..h).any(|y| px[((y * w + x) * 4 + 3) as usize] > 0))
            .collect();
        let span = cols.last().unwrap() - cols.first().unwrap() + 1;
        assert!(span > m.w * 5 / 2, "span {span} at 3x over {} at 1x", m.w);
        assert!(
            px.chunks(4).any(|p| p[3] > 0 && p[3] < 255),
            "anti-aliased edges, not scaled-up blocks"
        );
        // Centred in its room: the ink sits about the middle of 192 game pixels.
        let mid = (cols.first().unwrap() + cols.last().unwrap()) / 2;
        assert!((mid as i32 - 192 * 3 / 2).abs() <= 3, "mid {mid}");
    }

    /// Both rolls lay out from the real files; with `U8_SHOTS` set, frames are written there as PPM.
    #[test]
    #[ignore]
    fn rolls_lay_out() {
        let Ok(dir) = std::env::var("U8_DATA") else { return };
        let root = std::path::PathBuf::from(dir);
        let read = |p: &str| std::fs::read(u8data::find_file(&root, p).unwrap()).unwrap();
        let fonts = Fonts::parse(&u8data::flex::Flex::parse(read("STATIC/U8FONTS.FLX")).unwrap());
        let pal = Palette::parse(&read("STATIC/U8PAL.PAL")).unwrap();
        for roll in [Roll::Credits, Roll::Quotes] {
            let mut s = Scroller::new(
                roll,
                &u8data::credits::decode(&std::fs::read(u8data::lang::file(&root, roll.file()).unwrap()).unwrap()),
                &fonts,
                &pal,
            );
            assert!(!s.titles.is_empty() && s.height > 1000, "{roll:?}: {} px", s.height);
            for (k, at) in [300.0f32, 900.0, 2400.0].iter().enumerate() {
                s.offset = *at;
                let mut px = vec![0u8; 320 * 200 * 4];
                s.draw(&mut Canvas::new(&mut px, 320, 200), 1, (320, 200));
                if let Ok(out) = std::env::var("U8_SHOTS") {
                    let mut ppm = b"P6 320 200 255\n".to_vec();
                    px.chunks(4).for_each(|p| ppm.extend(&p[..3]));
                    std::fs::write(format!("{out}/{roll:?}{k}.ppm"), ppm).unwrap();
                }
            }
            // It ends: all the way through, then a pause.
            s.offset = s.height as f32;
            assert!(!s.tick(1.0) && s.tick(LINGER));
        }
    }
}
