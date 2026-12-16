//! Breaking a text into lines and placing its glyphs.

use std::ops::Range;

use super::raster::GlyphKey;
use super::{Face, FontSet};

/// A typeface at a size, with the distance between baselines; in pixels when laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub face: Face,
    /// Pixels per em.
    pub size: f32,
    /// Distance between baselines.
    pub line: f32,
    /// Added after every character (CSS `letter-spacing`).
    pub spacing: f32,
}

impl TextStyle {
    pub const fn new(face: Face, size: f32, line: f32) -> TextStyle {
        TextStyle {
            face,
            size,
            line,
            spacing: 0.0,
        }
    }

    /// The style with `spacing` added after every character.
    pub const fn spaced(self, spacing: f32) -> TextStyle {
        TextStyle { spacing, ..self }
    }

    /// The style `factor` times as large, e.g. from design units to pixels.
    pub fn scaled(self, factor: f32) -> TextStyle {
        TextStyle {
            size: self.size * factor,
            line: self.line * factor,
            spacing: self.spacing * factor,
            ..self
        }
    }
}

/// How lines of different widths sit under each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Centre,
    End,
}

/// Where a text has to fit. The default is one line per paragraph, never cut.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// The widest line in pixels. Lines break at spaces and after hyphens; a word wider than this
    /// breaks at any character.
    pub width: f32,
    /// The most lines, at least one. When text is left over, the last line ends in an ellipsis.
    pub lines: usize,
    /// Smaller sizes in pixels, tried in order while the text needs more lines or breaks a word.
    pub shrink: Vec<f32>,
    pub align: Align,
}

impl Default for Fit {
    fn default() -> Fit {
        Fit {
            width: f32::INFINITY,
            lines: usize::MAX,
            shrink: Vec::new(),
            align: Align::Start,
        }
    }
}

/// A text broken into lines with every glyph placed, ready to rasterise. All sizes are in pixels.
#[derive(Clone, Debug)]
pub struct TextLayout {
    pub(super) fonts: FontSet,
    pub(super) glyphs: Vec<Placed>,
    width: u32,
    height: u32,
    origin: (u32, u32),
    baseline: u32,
    lines: usize,
    size: f32,
    cut: bool,
    broken: bool,
}

/// A glyph image at its place in the layout.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    pub key: GlyphKey,
    pub x: i32,
    pub y: i32,
    pub width: usize,
    pub height: usize,
}

impl TextLayout {
    pub fn new(fonts: &FontSet, text: &str, style: TextStyle, fit: &Fit) -> TextLayout {
        let wrapped = Wrapped::new(fonts, text, style, fit);
        let size = wrapped.run.size;
        let line_height = style.line * size / style.size;
        let (ascent, descent) = fonts
            .font(style.face)
            .horizontal_line_metrics(size)
            .map_or((size, 0.0), |m| (m.ascent, m.descent));
        // The font's ascent and descent centred in the line, as CSS does.
        let baseline = (line_height - ascent + descent) / 2.0 + ascent;
        let widths: Vec<f32> = (0..wrapped.lines.len()).map(|n| wrapped.width(n)).collect();
        let box_width = widths.iter().fold(0.0f32, |a, &b| a.max(b)).ceil() as i32;
        let box_height = (wrapped.lines.len() as f32 * line_height).ceil() as i32;
        let align = match fit.align {
            Align::Start => 0.0,
            Align::Centre => 0.5,
            Align::End => 1.0,
        };
        // Ink can reach out of the line boxes (accents, descenders, overhangs); the bitmap covers both.
        let (mut left, mut top, mut right, mut bottom) = (0, 0, box_width, box_height);
        let mut glyphs = Vec::new();
        let last = wrapped.lines.len().saturating_sub(1);
        for (n, range) in wrapped.lines.iter().enumerate() {
            let base = (n as f32 * line_height + baseline).round() as i32;
            let mut pen = ((box_width as f32 - widths[n]) * align).round();
            let ellipsis = wrapped.cut.filter(|_| n == last);
            for glyph in wrapped.run.glyphs[range.clone()]
                .iter()
                .chain(ellipsis.iter())
            {
                let metrics = fonts.font(glyph.face).metrics_indexed(glyph.index, size);
                if metrics.width > 0 && metrics.height > 0 {
                    // Whole pixels, so that cached glyph images fit any place.
                    let x = pen.round() as i32 + metrics.xmin;
                    let y = base - metrics.ymin - metrics.height as i32;
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x + metrics.width as i32);
                    bottom = bottom.max(y + metrics.height as i32);
                    let key = GlyphKey::new(glyph.face, glyph.index, size);
                    glyphs.push(Placed {
                        key,
                        x,
                        y,
                        width: metrics.width,
                        height: metrics.height,
                    });
                }
                pen += glyph.advance;
            }
        }
        for glyph in &mut glyphs {
            glyph.x -= left;
            glyph.y -= top;
        }
        TextLayout {
            fonts: fonts.clone(),
            glyphs,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
            origin: ((-left) as u32, (-top) as u32),
            baseline: (baseline.round() as i32 - top) as u32,
            lines: wrapped.lines.len(),
            size,
            cut: wrapped.cut.is_some(),
            broken: wrapped.broken,
        }
    }

    /// Width of the rasterised text: the widest line and all ink.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height of the rasterised text: all lines and all ink.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Where the top-left corner of the first line box lies in the rasterised text; (0, 0) unless
    /// ink reaches out to the left or above. Place the text by its line box, not by its ink.
    pub fn origin(&self) -> (u32, u32) {
        self.origin
    }

    /// Where the first baseline lies in the rasterised text, from its top.
    pub fn baseline(&self) -> u32 {
        self.baseline
    }

    /// The number of lines; none for an empty text.
    pub fn lines(&self) -> usize {
        self.lines
    }

    /// The size in pixels per em after shrinking.
    pub fn size(&self) -> f32 {
        self.size
    }

    /// Whether text was left over and the last line ends in an ellipsis.
    pub fn is_cut(&self) -> bool {
        self.cut
    }

    /// Whether a word was wider than a line and broken inside.
    pub fn is_broken(&self) -> bool {
        self.broken
    }
}

/// A character as a glyph of a face at a size.
#[derive(Clone, Copy, Debug)]
struct Glyph {
    c: char,
    face: Face,
    index: u16,
    advance: f32,
}

impl Glyph {
    fn new(fonts: &FontSet, face: Face, c: char, size: f32, spacing: f32) -> Glyph {
        let (face, index) = fonts.glyph(face, c);
        Glyph {
            c,
            face,
            index,
            advance: fonts.font(face).metrics_indexed(index, size).advance_width + spacing,
        }
    }

    /// Whether a line may end here; the space itself is not shown at a line's end.
    fn is_space(&self) -> bool {
        self.c.is_whitespace() && !matches!(self.c, '\u{A0}' | '\u{2007}' | '\u{202F}')
    }
}

/// A text as glyphs of one size; hard line breaks stay in it as `'\n'`.
struct Run {
    glyphs: Vec<Glyph>,
    size: f32,
    spacing: f32,
}

impl Run {
    fn new(fonts: &FontSet, text: &str, face: Face, size: f32, spacing: f32) -> Run {
        let glyphs = text
            .trim()
            .chars()
            .filter_map(|c| match c {
                '\n' => Some(Glyph {
                    c,
                    face,
                    index: 0,
                    advance: 0.0,
                }),
                '\t' => Some(Glyph::new(fonts, face, ' ', size, spacing)),
                // Soft hyphen, zero-width and direction marks: nothing to show, and the fonts lack some.
                '\u{AD}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{FEFF}' => None,
                c if c.is_control() => None,
                c => Some(Glyph::new(fonts, face, c, size, spacing)),
            })
            .collect();
        Run {
            glyphs,
            size,
            spacing,
        }
    }

    fn width(&self, range: Range<usize>) -> f32 {
        self.glyphs[range].iter().map(|glyph| glyph.advance).sum()
    }

    /// The range without the spaces at its end.
    fn trimmed(&self, range: Range<usize>) -> Range<usize> {
        let spaces = self.glyphs[range.clone()]
            .iter()
            .rev()
            .take_while(|glyph| glyph.is_space())
            .count();
        range.start..range.end - spaces
    }

    /// Breaks the run into lines no wider than `width`; also tells whether a word had to be broken.
    fn wrap(&self, width: f32) -> (Vec<Range<usize>>, bool) {
        let glyphs = &self.glyphs;
        let mut lines = Vec::new();
        let mut broke = false;
        let mut start = 0;
        let mut x = 0.0;
        // Where the line can end, and where the next one then starts.
        let mut opening: Option<(usize, usize)> = None;
        let mut i = 0;
        while i < glyphs.len() {
            let glyph = glyphs[i];
            if glyph.c == '\n' {
                lines.push(self.trimmed(start..i));
                (start, x, opening) = (i + 1, 0.0, None);
            } else if glyph.is_space() {
                if i > start {
                    opening = Some((i, i + 1));
                }
                x += glyph.advance;
            } else if x + glyph.advance > width && i > start {
                let (end, next) = opening.take().unwrap_or_else(|| {
                    broke = true;
                    (i, i)
                });
                lines.push(self.trimmed(start..end));
                start = next
                    + glyphs[next..i]
                        .iter()
                        .take_while(|glyph| glyph.is_space())
                        .count();
                x = self.width(start..i);
                continue;
            } else {
                x += glyph.advance;
                if matches!(glyph.c, '-' | '\u{2010}' | '\u{2013}' | '\u{2014}' | '/') {
                    opening = Some((i + 1, i + 1));
                }
            }
            i += 1;
        }
        if !glyphs.is_empty() {
            lines.push(self.trimmed(start..glyphs.len()));
        }
        (lines, broke)
    }
}

/// The glyphs of a text at the size that fits, and the lines they are broken into.
struct Wrapped {
    run: Run,
    lines: Vec<Range<usize>>,
    /// The ellipsis that ends the last line when text was left over.
    cut: Option<Glyph>,
    /// A word was broken inside.
    broken: bool,
}

impl Wrapped {
    fn new(fonts: &FontSet, text: &str, style: TextStyle, fit: &Fit) -> Wrapped {
        let most = fit.lines.max(1);
        let mut size = style.size;
        let mut smaller = fit.shrink.iter();
        let (run, mut lines, broken) = loop {
            // Shrinking keeps the spacing in proportion to the size.
            let run = Run::new(
                fonts,
                text,
                style.face,
                size,
                style.spacing * size / style.size,
            );
            let (lines, broke) = run.wrap(fit.width);
            match smaller.next() {
                Some(&next) if broke || lines.len() > most => size = next,
                _ => break (run, lines, broke),
            }
        };
        if lines.len() <= most {
            return Wrapped {
                run,
                lines,
                cut: None,
                broken,
            };
        }
        // The last line takes the rest of its paragraph unwrapped, cut at any character.
        let ellipsis = Glyph::new(fonts, style.face, '…', size, run.spacing);
        let room = fit.width - ellipsis.advance;
        let start = lines[most - 1].start;
        let mut x = 0.0;
        let end = run.glyphs[start..]
            .iter()
            .position(|glyph| {
                x += glyph.advance;
                glyph.c == '\n' || x > room
            })
            .map_or(run.glyphs.len(), |length| start + length);
        lines.truncate(most - 1);
        lines.push(run.trimmed(start..end));
        Wrapped {
            run,
            lines,
            cut: Some(ellipsis),
            broken,
        }
    }

    fn width(&self, line: usize) -> f32 {
        let ellipsis = self
            .cut
            .filter(|_| line + 1 == self.lines.len())
            .map_or(0.0, |glyph| glyph.advance);
        self.run.width(self.lines[line].clone()) + ellipsis
    }

    #[cfg(test)]
    fn texts(&self) -> Vec<String> {
        let mut texts: Vec<String> = self
            .lines
            .iter()
            .map(|range| {
                self.run.glyphs[range.clone()]
                    .iter()
                    .map(|glyph| glyph.c)
                    .collect()
            })
            .collect();
        if let (Some(ellipsis), Some(last)) = (self.cut, texts.last_mut()) {
            last.push(ellipsis.c);
        }
        texts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::test_fonts;

    const BODY: TextStyle = TextStyle::new(Face::Regular, 28.0, 40.0);
    const TITLE: TextStyle = TextStyle::new(Face::Title, 76.0, 80.0);

    fn measure(text: &str, style: TextStyle) -> f32 {
        let run = Run::new(test_fonts(), text, style.face, style.size, style.spacing);
        run.width(0..run.glyphs.len())
    }

    fn wrap(text: &str, style: TextStyle, fit: &Fit) -> Wrapped {
        Wrapped::new(test_fonts(), text, style, fit)
    }

    fn fit(width: f32, lines: usize) -> Fit {
        Fit {
            width,
            lines,
            ..Fit::default()
        }
    }

    #[test]
    fn wraps_at_spaces() {
        let text = "Turrican II: The Final Fight";
        let width = measure("Turrican II: The", BODY) + 1.0;
        let wrapped = wrap(text, BODY, &fit(width, usize::MAX));
        assert_eq!(wrapped.texts(), ["Turrican II: The", "Final Fight"]);
        assert!(wrapped.cut.is_none());
    }

    #[test]
    fn lines_stay_within_the_width() {
        let text = "The Secret of Monkey Island is a point and click adventure game developed and published by \
                    Lucasfilm Games in 1990, about a young man who wants to become a pirate.";
        for width in [220.0, 333.0, 480.0, 700.0, 1000.0] {
            let wrapped = wrap(text, BODY, &fit(width, usize::MAX));
            assert!(wrapped.lines.len() > 1);
            for n in 0..wrapped.lines.len() {
                assert!(wrapped.width(n) <= width, "line {n} at {width}");
            }
            // Nothing lost but the spaces at the breaks.
            let joined: String = wrapped.texts().join(" ");
            assert_eq!(joined, text);
        }
    }

    #[test]
    fn spaces_at_a_break_are_dropped() {
        // The extra spaces push "Brutal" to the next line.
        let width = measure("Speedball 2 Brutal", BODY);
        let wrapped = wrap(
            "Speedball 2    Brutal Deluxe",
            BODY,
            &fit(width, usize::MAX),
        );
        assert_eq!(wrapped.texts(), ["Speedball 2", "Brutal Deluxe"]);
    }

    #[test]
    fn breaks_after_a_hyphen() {
        let width = measure("Pinball-Fan", BODY);
        let wrapped = wrap("Pinball-Fantasies", BODY, &fit(width, usize::MAX));
        assert_eq!(wrapped.texts(), ["Pinball-", "Fantasies"]);
    }

    #[test]
    fn no_break_at_a_non_breaking_space() {
        let width = measure("Lemmings 2:", BODY) + 1.0;
        let wrapped = wrap("Lemmings 2:\u{A0}The", BODY, &fit(width, usize::MAX));
        assert_eq!(wrapped.texts(), ["Lemmings", "2:\u{A0}The"]);
    }

    #[test]
    fn hard_breaks_start_new_lines() {
        let wrapped = wrap("First line\r\n\nThird  \n  fourth", BODY, &Fit::default());
        assert_eq!(wrapped.texts(), ["First line", "", "Third", "  fourth"]);
    }

    #[test]
    fn long_word_breaks_anywhere() {
        let width = measure("Supercars", BODY);
        let run = Run::new(
            test_fonts(),
            "Supercarsupercarsupercars",
            Face::Regular,
            BODY.size,
            0.0,
        );
        let (lines, broke) = run.wrap(width);
        assert!(broke);
        assert!(lines.len() >= 3);
        assert!(lines.iter().all(|line| run.width(line.clone()) <= width));
    }

    #[test]
    fn layout_tells_a_broken_word() {
        let width = measure("Supercars", BODY);
        let broken = TextLayout::new(test_fonts(), "Supercarsupercars", BODY, &fit(width, 3));
        assert!(broken.is_broken() && !broken.is_cut());
        let words = TextLayout::new(test_fonts(), "Supercars Pang", BODY, &fit(width, 3));
        assert!(!words.is_broken());
    }

    #[test]
    fn spacing_follows_every_character() {
        let spaced = BODY.spaced(2.0);
        assert!((measure("SHOOTER", spaced) - measure("SHOOTER", BODY) - 14.0).abs() < 0.01);
        assert_eq!(spaced.scaled(1.5).spacing, 3.0);
        // Shrinking keeps it in proportion.
        let fit = Fit {
            width: measure("SHOOTER", spaced) - 1.0,
            lines: 1,
            shrink: vec![14.0],
            align: Align::Start,
        };
        let wrapped = wrap("SHOOTER", spaced, &fit);
        assert_eq!(wrapped.run.spacing, 1.0);
        assert!(wrapped.cut.is_none());
    }

    #[test]
    fn one_line_ends_in_an_ellipsis() {
        let text = "Indiana Jones and the Fate of Atlantis";
        let width = measure("Indiana Jones and the Fate", BODY);
        let wrapped = wrap(text, BODY, &fit(width, 1));
        let texts = wrapped.texts();
        assert_eq!(texts.len(), 1);
        assert!(wrapped.width(0) <= width);
        // Cut inside a word, not at the last space that fits.
        let shown = texts[0].strip_suffix('…').unwrap();
        assert!(text.starts_with(shown));
        assert!(shown.len() > "Indiana Jones and the".len());
    }

    #[test]
    fn last_of_several_lines_ends_in_an_ellipsis() {
        let text = "Shadow of the Beast is a side-scrolling platform game developed by Reflections Interactive \
                    and published by Psygnosis in 1989 for the Amiga.";
        let width = 400.0;
        let full = wrap(text, BODY, &fit(width, usize::MAX));
        let wrapped = wrap(text, BODY, &fit(width, 2));
        let texts = wrapped.texts();
        assert_eq!(texts.len(), 2);
        assert_eq!(texts[0], full.texts()[0]);
        assert!(texts[1].ends_with('…'));
        assert!(wrapped.width(1) <= width);
        let rest = &text[text.find(&full.texts()[1]).unwrap()..];
        assert!(rest.starts_with(texts[1].strip_suffix('…').unwrap()));
    }

    #[test]
    fn ellipsis_after_a_complete_paragraph() {
        let wrapped = wrap("Disk 1\nDisk 2", BODY, &fit(500.0, 1));
        assert_eq!(wrapped.texts(), ["Disk 1…"]);
    }

    #[test]
    fn no_ellipsis_when_the_text_fits() {
        let text = "Lotus Turbo Challenge";
        let wrapped = wrap(text, BODY, &fit(measure(text, BODY), 1));
        assert_eq!(wrapped.texts(), [text]);
        assert!(wrapped.cut.is_none());
    }

    #[test]
    fn shrinks_before_cutting() {
        // display-xl: two lines, then 56, then an ellipsis.
        let text = "The Chaos Engine 2: Return of the Navvies";
        let width = measure("The Chaos Engine 2: Return", TITLE.scaled(56.0 / 76.0)) + 1.0;
        let title = Fit {
            shrink: vec![56.0],
            ..fit(width, 2)
        };
        assert!(wrap(text, TITLE, &fit(width, usize::MAX)).lines.len() > 2);
        let wrapped = wrap(text, TITLE, &title);
        assert_eq!(wrapped.run.size, 56.0);
        assert_eq!(
            wrapped.texts(),
            ["The Chaos Engine 2: Return", "of the Navvies"]
        );

        let longer = format!("{text} and the Revenge of the Mutant Camels");
        let wrapped = wrap(&longer, TITLE, &title);
        assert_eq!(wrapped.run.size, 56.0);
        assert_eq!(wrapped.lines.len(), 2);
        assert!(wrapped.cut.is_some());
    }

    #[test]
    fn shrinks_for_a_word_that_does_not_fit() {
        let word = "Wonderdog";
        let width = measure(word, TITLE.scaled(0.8));
        let wrapped = wrap(
            word,
            TITLE,
            &Fit {
                shrink: vec![TITLE.size * 0.8, TITLE.size * 0.6],
                ..fit(width, 2)
            },
        );
        assert_eq!(wrapped.run.size, TITLE.size * 0.8);
        assert_eq!(wrapped.texts(), [word]);
    }

    #[test]
    fn keeps_the_size_that_fits() {
        let wrapped = wrap(
            "Xenon 2",
            TITLE,
            &Fit {
                shrink: vec![56.0],
                ..fit(800.0, 1)
            },
        );
        assert_eq!(wrapped.run.size, TITLE.size);
    }

    #[test]
    fn empty_text_has_no_lines() {
        let layout = TextLayout::new(test_fonts(), " \n ", BODY, &Fit::default());
        assert_eq!(layout.lines(), 0);
        assert_eq!((layout.width(), layout.height()), (0, 0));
    }

    #[test]
    fn layout_size_covers_lines_and_ink() {
        let layout = TextLayout::new(test_fonts(), "Pang\nGods", BODY, &Fit::default());
        assert_eq!(layout.lines(), 2);
        assert!(layout.height() >= 2 * 40);
        assert!(layout.width() as f32 >= measure("Pang", BODY).max(measure("Gods", BODY)));
        assert_eq!(layout.origin(), (0, 0));
        // The first baseline: a capital ends on it.
        let ink = |layout: &TextLayout| {
            let bitmap = layout.rasterise(crate::Colour::WHITE);
            (0..bitmap.height)
                .rfind(|&y| (0..bitmap.width).any(|x| bitmap.pixel(x, y)[3] > 128))
                .unwrap()
        };
        let capital = TextLayout::new(test_fonts(), "H", BODY, &Fit::default());
        assert!(ink(&capital).abs_diff(capital.baseline()) <= 1);
        assert!(capital.baseline() > 20 && capital.baseline() < 40);
        // Barlow's ascent and descent exceed the 80 line of display-xl: descenders reach below the box.
        let title = TextLayout::new(test_fonts(), "Rygar", TITLE, &Fit::default());
        assert!(title.height() > 80);
    }

    #[test]
    fn ink_left_of_the_line_moves_the_origin() {
        let layout = TextLayout::new(test_fonts(), "jump", TITLE, &Fit::default());
        assert!(layout.origin().0 > 0);
        assert!(
            layout
                .glyphs
                .iter()
                .all(|glyph| glyph.x >= 0 && glyph.y >= 0)
        );
    }

    #[test]
    fn centred_lines_share_a_middle() {
        let fit = Fit {
            align: Align::Centre,
            ..Fit::default()
        };
        let layout = TextLayout::new(test_fonts(), "Alien Breed\nII", BODY, &fit);
        let first = layout.glyphs.first().unwrap();
        let second = layout.glyphs.last().unwrap();
        assert!(second.x > first.x + 40);
        let middle = layout.width() as i32 / 2;
        let line_two = layout
            .glyphs
            .iter()
            .filter(|glyph| glyph.y > 30)
            .map(|glyph| glyph.x)
            .min()
            .unwrap();
        assert!((middle - line_two).abs() < 20);
    }

    #[test]
    fn scaled_style() {
        let style = TITLE.scaled(720.0 / 1080.0);
        assert!((style.size - 50.666).abs() < 0.01);
        assert!((style.line - 53.333).abs() < 0.01);
        assert_eq!(style.face, Face::Title);
    }
}
