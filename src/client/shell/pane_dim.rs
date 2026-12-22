//! `[ui] dim_unfocused`: fades the cells of panes without focus toward the host terminal
//! background, the way a translucent overlay in the background color would. Only colors change;
//! symbols, hyperlinks and the other modifiers stay as the pane drew them.
//!
//! Colors resolve to RGB through the host theme the client already queries (default foreground
//! and background, 256-color palette). A color that cannot be resolved leaves its cell to the
//! terminal's faint attribute (SGR 2) instead of guessing.

use crate::protocol::{CellData, FrameData, SurfaceRect};
use crate::terminal_theme::RgbColor;

const TAG_MASK: u32 = 0xFF00_0000;
const TAG_NAMED: u32 = 0x0000_0000;
const TAG_INDEXED: u32 = 0x0100_0000;
const TAG_RGB: u32 = 0x0200_0000;
/// Packed `Color::Reset`, the terminal's default color.
const DEFAULT_COLOR: u32 = 0;
/// Named colors are packed 0x01 (Black) to 0x10 (White), in ANSI order.
const NAMED_LAST: u32 = 0x10;
const FAINT: u16 = ratatui::style::Modifier::DIM.bits();

/// The host terminal colors a dim pass resolves against.
#[derive(Clone, Copy)]
pub(super) struct HostColors<'a> {
    pub(super) foreground: Option<RgbColor>,
    pub(super) background: Option<RgbColor>,
    pub(super) palette: &'a [Option<RgbColor>; 256],
}

/// The dimmed replacement of every color a pane cell can carry, computed once per pass so each
/// cell costs a table lookup. `None` marks a color that could not be resolved.
pub(super) struct PaneDim {
    weight: u16,
    background: Option<RgbColor>,
    default_foreground: Option<u32>,
    indexed: [Option<u32>; 256],
}

impl PaneDim {
    /// None when dimming is off, so callers skip the pass entirely.
    pub(super) fn new(amount: f32, host: HostColors<'_>) -> Option<Self> {
        if amount.is_nan() || amount <= 0.0 {
            return None;
        }
        // Fixed-point weight in 1/256ths; the config already bounds the amount to 0..=1.
        let weight = (amount.min(1.0) * 256.0).round() as u16;
        let mut dim = Self {
            weight,
            background: host.background,
            default_foreground: None,
            indexed: [None; 256],
        };
        dim.default_foreground = host.foreground.and_then(|color| dim.mix(color));
        for (index, slot) in dim.indexed.iter_mut().enumerate() {
            let color = host.palette[index].or_else(|| xterm_extended_color(index));
            *slot = color.and_then(|color| {
                host.background
                    .map(|target| pack(mix_rgb(color, target, weight)))
            });
        }
        Some(dim)
    }

    fn mix(&self, color: RgbColor) -> Option<u32> {
        self.background
            .map(|target| pack(mix_rgb(color, target, self.weight)))
    }

    /// The dimmed packed color, or None when it cannot be resolved.
    fn resolve(&self, packed: u32) -> Option<u32> {
        match packed & TAG_MASK {
            TAG_RGB => self.mix(unpack_rgb(packed)),
            TAG_INDEXED => self.indexed[(packed & 0xFF) as usize],
            TAG_NAMED => match packed {
                DEFAULT_COLOR => self.default_foreground,
                1..=NAMED_LAST => self.indexed[(packed - 1) as usize],
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn cell(&self, cell: &mut CellData) {
        match self.resolve(cell.fg) {
            Some(fg) => cell.fg = fg,
            None => cell.modifier |= FAINT,
        }
        // The default background already is the color every cell fades toward.
        if cell.bg != DEFAULT_COLOR {
            if let Some(bg) = self.resolve(cell.bg) {
                cell.bg = bg;
            }
        }
    }

    /// Dims the cells of `frame` inside `rect`, clipped to the frame.
    pub(super) fn rect(&self, frame: &mut FrameData, rect: SurfaceRect) {
        let width = usize::from(frame.width);
        let right = rect.x.saturating_add(rect.width).min(frame.width);
        let bottom = rect.y.saturating_add(rect.height).min(frame.height);
        if rect.x >= right {
            return;
        }
        for y in rect.y..bottom {
            let start = usize::from(y) * width;
            let Some(cells) = frame
                .cells
                .get_mut(start + usize::from(rect.x)..start + usize::from(right))
            else {
                return;
            };
            cells.iter_mut().for_each(|cell| self.cell(cell));
        }
    }

    /// Dims the part of a row starting at (`x`, `y`) that falls inside `rect`.
    pub(super) fn row(&self, x: u16, y: u16, cells: &mut [CellData], rect: SurfaceRect) {
        if y < rect.y || y >= rect.y.saturating_add(rect.height) {
            return;
        }
        let row_end = usize::from(x) + cells.len();
        let start = usize::from(rect.x.max(x));
        let end = usize::from(rect.x.saturating_add(rect.width)).min(row_end);
        if start >= end {
            return;
        }
        let offset = usize::from(x);
        cells[start - offset..end - offset]
            .iter_mut()
            .for_each(|cell| self.cell(cell));
    }
}

/// `channel + (target - channel) * weight / 256`, rounded.
fn mix_rgb(color: RgbColor, target: RgbColor, weight: u16) -> RgbColor {
    let channel = |from: u8, to: u8| {
        let keep = u32::from(256 - weight);
        ((u32::from(from) * keep + u32::from(to) * u32::from(weight) + 128) >> 8) as u8
    };
    RgbColor {
        r: channel(color.r, target.r),
        g: channel(color.g, target.g),
        b: channel(color.b, target.b),
    }
}

fn pack(color: RgbColor) -> u32 {
    TAG_RGB | (u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b)
}

fn unpack_rgb(packed: u32) -> RgbColor {
    RgbColor {
        r: (packed >> 16) as u8,
        g: (packed >> 8) as u8,
        b: packed as u8,
    }
}

/// The fixed xterm colors 16-255 (6×6×6 cube, then the gray ramp), for hosts that did not report
/// them. The first 16 vary by theme, so they have no fallback.
fn xterm_extended_color(index: usize) -> Option<RgbColor> {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match index {
        16..=231 => {
            let cube = index - 16;
            Some(RgbColor {
                r: LEVELS[cube / 36],
                g: LEVELS[(cube / 6) % 6],
                b: LEVELS[cube % 6],
            })
        }
        232..=255 => {
            let level = (8 + (index - 232) * 10) as u8;
            Some(RgbColor {
                r: level,
                g: level,
                b: level,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::color_to_u32;
    use ratatui::style::Color;

    const BLACK: RgbColor = RgbColor { r: 0, g: 0, b: 0 };
    const WHITE: RgbColor = RgbColor {
        r: 255,
        g: 255,
        b: 255,
    };

    fn palette_with(entries: &[(usize, RgbColor)]) -> [Option<RgbColor>; 256] {
        let mut palette = [None; 256];
        for &(index, color) in entries {
            palette[index] = Some(color);
        }
        palette
    }

    fn cell(fg: Color, bg: Color) -> CellData {
        CellData {
            symbol: "x".into(),
            fg: color_to_u32(fg),
            bg: color_to_u32(bg),
            modifier: 0,
            skip: false,
            hyperlink: Some(3),
        }
    }

    fn dimmed(dim: &PaneDim, fg: Color, bg: Color) -> CellData {
        let mut cell = cell(fg, bg);
        dim.cell(&mut cell);
        cell
    }

    #[test]
    fn off_or_zero_builds_nothing() {
        let palette = [None; 256];
        let host = HostColors {
            foreground: Some(WHITE),
            background: Some(BLACK),
            palette: &palette,
        };
        assert!(PaneDim::new(0.0, host).is_none());
        assert!(PaneDim::new(-1.0, host).is_none());
        assert!(PaneDim::new(f32::NAN, host).is_none());
        assert!(PaneDim::new(0.3, host).is_some());
    }

    #[test]
    fn truecolor_fades_toward_the_host_background() {
        let palette = [None; 256];
        let dim = PaneDim::new(
            0.5,
            HostColors {
                foreground: None,
                background: Some(BLACK),
                palette: &palette,
            },
        )
        .unwrap();
        let cell = dimmed(&dim, Color::Rgb(200, 100, 50), Color::Rgb(40, 60, 80));
        assert_eq!(cell.fg, color_to_u32(Color::Rgb(100, 50, 25)));
        assert_eq!(cell.bg, color_to_u32(Color::Rgb(20, 30, 40)));
        assert_eq!(cell.modifier, 0);
        assert_eq!(cell.symbol, "x");
        assert_eq!(cell.hyperlink, Some(3));
    }

    #[test]
    fn default_colors_use_the_host_foreground_and_keep_the_default_background() {
        let palette = [None; 256];
        let dim = PaneDim::new(
            1.0,
            HostColors {
                foreground: Some(WHITE),
                background: Some(RgbColor {
                    r: 10,
                    g: 20,
                    b: 30,
                }),
                palette: &palette,
            },
        )
        .unwrap();
        let cell = dimmed(&dim, Color::Reset, Color::Reset);
        assert_eq!(cell.fg, color_to_u32(Color::Rgb(10, 20, 30)));
        assert_eq!(cell.bg, color_to_u32(Color::Reset));
        assert_eq!(cell.modifier, 0);
    }

    #[test]
    fn indexed_and_named_colors_resolve_through_the_host_palette() {
        let palette = palette_with(&[(1, RgbColor { r: 200, g: 0, b: 0 })]);
        let dim = PaneDim::new(
            0.5,
            HostColors {
                foreground: None,
                background: Some(BLACK),
                palette: &palette,
            },
        )
        .unwrap();
        let expected = color_to_u32(Color::Rgb(100, 0, 0));
        assert_eq!(dimmed(&dim, Color::Indexed(1), Color::Reset).fg, expected);
        assert_eq!(dimmed(&dim, Color::Red, Color::Reset).fg, expected);
        assert_eq!(dimmed(&dim, Color::Reset, Color::Red).bg, expected);
    }

    #[test]
    fn extended_indexes_fall_back_to_the_xterm_table() {
        let palette = [None; 256];
        let dim = PaneDim::new(
            0.5,
            HostColors {
                foreground: None,
                background: Some(BLACK),
                palette: &palette,
            },
        )
        .unwrap();
        // 196 is the cube's pure red (255, 0, 0); 244 is gray 128.
        assert_eq!(
            dimmed(&dim, Color::Indexed(196), Color::Reset).fg,
            color_to_u32(Color::Rgb(128, 0, 0))
        );
        assert_eq!(
            dimmed(&dim, Color::Indexed(244), Color::Reset).fg,
            color_to_u32(Color::Rgb(64, 64, 64))
        );
    }

    #[test]
    fn unresolved_colors_turn_faint_and_keep_their_value() {
        let palette = [None; 256];
        let no_background = PaneDim::new(
            0.3,
            HostColors {
                foreground: Some(WHITE),
                background: None,
                palette: &palette,
            },
        )
        .unwrap();
        let cell = dimmed(&no_background, Color::Rgb(1, 2, 3), Color::Rgb(4, 5, 6));
        assert_eq!(cell.fg, color_to_u32(Color::Rgb(1, 2, 3)));
        assert_eq!(cell.bg, color_to_u32(Color::Rgb(4, 5, 6)));
        assert_eq!(cell.modifier, FAINT);

        let no_ansi_palette = PaneDim::new(
            0.3,
            HostColors {
                foreground: None,
                background: Some(BLACK),
                palette: &palette,
            },
        )
        .unwrap();
        for fg in [Color::Reset, Color::Green, Color::Indexed(2)] {
            let cell = dimmed(&no_ansi_palette, fg, Color::Blue);
            assert_eq!(cell.fg, color_to_u32(fg));
            assert_eq!(cell.bg, color_to_u32(Color::Blue));
            assert_eq!(cell.modifier, FAINT);
        }
    }

    #[test]
    fn rect_and_row_touch_only_the_cells_inside() {
        let palette = [None; 256];
        let dim = PaneDim::new(
            1.0,
            HostColors {
                foreground: None,
                background: Some(BLACK),
                palette: &palette,
            },
        )
        .unwrap();
        let white = color_to_u32(Color::Rgb(255, 255, 255));
        let black = color_to_u32(Color::Rgb(0, 0, 0));
        let mut frame = FrameData {
            cells: vec![cell(Color::Rgb(255, 255, 255), Color::Reset); 4 * 3],
            width: 4,
            height: 3,
            cursor: None,
            hyperlinks: Vec::new(),
            graphics: Vec::new(),
        };
        dim.rect(
            &mut frame,
            SurfaceRect {
                x: 2,
                y: 1,
                width: 9,
                height: 9,
            },
        );
        let fgs: Vec<u32> = frame.cells.iter().map(|cell| cell.fg).collect();
        #[rustfmt::skip]
        assert_eq!(fgs, vec![
            white, white, white, white,
            white, white, black, black,
            white, white, black, black,
        ]);

        let mut row = vec![cell(Color::Rgb(255, 255, 255), Color::Reset); 4];
        let pane = SurfaceRect {
            x: 3,
            y: 0,
            width: 2,
            height: 1,
        };
        dim.row(2, 0, &mut row, pane);
        let fgs: Vec<u32> = row.iter().map(|cell| cell.fg).collect();
        assert_eq!(fgs, vec![white, black, black, white]);
        dim.row(2, 1, &mut row[..1], pane);
        assert_eq!(row[0].fg, white);
    }
}
