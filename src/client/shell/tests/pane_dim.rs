use super::*;
use crate::protocol::{color_to_u32, CellData, PaneSurfacePatch, PaneSurfacePatchRow};
use crate::terminal_theme::RgbColor;
use ratatui::style::Color;

const TEXT: Color = Color::Rgb(200, 100, 50);
const DIMMED: Color = Color::Rgb(100, 50, 25);

fn text_cell(symbol: &str) -> CellData {
    CellData {
        symbol: symbol.into(),
        fg: color_to_u32(TEXT),
        bg: 0,
        modifier: 0,
        skip: false,
        hyperlink: None,
    }
}

/// An 8×2 surface: `pane_1` (focused) on columns 0-3, `pane_2` (unfocused) on columns 4-7.
fn split_surface() -> PaneSurfaceFrame {
    let mut surface = surface();
    surface.frame = FrameData {
        cells: (0..16)
            .map(|index| text_cell(if index % 8 < 4 { "a" } else { "b" }))
            .collect(),
        width: 8,
        height: 2,
        cursor: None,
        hyperlinks: Vec::new(),
        graphics: Vec::new(),
    };
    let mut second = surface.panes[0].clone();
    second.pane_id = "pane_2".into();
    second.focused = false;
    second.rect.x = 4;
    second.inner_rect.x = 4;
    surface.panes.push(second);
    surface
}

fn dimming_state(amount: f32) -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.config.dim_unfocused = amount;
    state.host_background = Some(RgbColor { r: 0, g: 0, b: 0 });
    state.host_foreground = Some(RgbColor {
        r: 255,
        g: 255,
        b: 255,
    });
    state.set_snapshot(Box::new(snapshot()));
    state
}

fn composed(state: &mut ClientShellState, surface: PaneSurfaceFrame) -> FrameData {
    state.set_pane_surface(surface);
    state.compose(100, 30).expect("composed frame").frame
}

fn pane_cell(state: &ClientShellState, frame: &FrameData, x: u16, y: u16) -> CellData {
    let area = state.layout(100, 30).pane_surface;
    frame.cells[usize::from(area.y + y) * usize::from(frame.width) + usize::from(area.x + x)]
        .clone()
}

#[test]
fn dim_unfocused_fades_only_the_unfocused_pane() {
    let mut state = dimming_state(0.5);
    let frame = composed(&mut state, split_surface());

    for y in 0..2 {
        for x in 0..4 {
            let cell = pane_cell(&state, &frame, x, y);
            assert_eq!(cell.fg, color_to_u32(TEXT), "focused cell {x},{y}");
            assert_eq!(cell.symbol, "a");
        }
        for x in 4..8 {
            let cell = pane_cell(&state, &frame, x, y);
            assert_eq!(cell.fg, color_to_u32(DIMMED), "unfocused cell {x},{y}");
            assert_eq!(cell.symbol, "b", "content must not change");
            assert_eq!(cell.bg, 0, "default background stays default");
        }
    }
}

#[test]
fn dim_unfocused_leaves_the_sidebar_and_chrome_alone() {
    let mut plain = dimming_state(0.0);
    let plain_frame = composed(&mut plain, split_surface());
    let mut dimmed = dimming_state(0.5);
    let dimmed_frame = composed(&mut dimmed, split_surface());

    let area = dimmed.layout(100, 30).pane_surface;
    let pane_2 = Rect::new(area.x + 4, area.y, 4, 2);
    for (index, (plain_cell, dimmed_cell)) in plain_frame
        .cells
        .iter()
        .zip(&dimmed_frame.cells)
        .enumerate()
    {
        let x = (index % usize::from(plain_frame.width)) as u16;
        let y = (index / usize::from(plain_frame.width)) as u16;
        if !pane_2.contains((x, y).into()) {
            assert_eq!(
                plain_cell, dimmed_cell,
                "cell {x},{y} outside the unfocused pane"
            );
        }
    }
}

#[test]
fn dim_unfocused_off_or_single_pane_changes_nothing() {
    let mut plain = dimming_state(0.0);
    let plain_frame = composed(&mut plain, split_surface());
    assert_eq!(
        pane_cell(&plain, &plain_frame, 5, 0).fg,
        color_to_u32(TEXT),
        "0.0 is off"
    );

    let mut single_plain = dimming_state(0.0);
    let single_plain_frame = composed(&mut single_plain, surface());
    let mut single_dimmed = dimming_state(1.0);
    let single_dimmed_frame = composed(&mut single_dimmed, surface());
    assert_eq!(single_plain_frame.cells, single_dimmed_frame.cells);
}

#[test]
fn dim_unfocused_does_not_reach_a_popup_over_the_panes() {
    let mut with_popup = split_surface();
    // Stretch the unfocused pane over the whole surface area so the popup lands on top of it.
    with_popup.panes[1].inner_rect.width = 200;
    with_popup.panes[1].inner_rect.height = 100;
    with_popup.popup = surface_with_popup().popup;
    let mut plain = dimming_state(0.0);
    let plain_frame = composed(&mut plain, with_popup.clone());
    let mut dimmed = dimming_state(1.0);
    let dimmed_frame = composed(&mut dimmed, with_popup);

    let popup = dimmed.hits.popup.as_ref().expect("popup hit").inner_rect;
    let mut checked = 0;
    for y in popup.y..popup.bottom() {
        for x in popup.x..popup.right() {
            let index = usize::from(y) * usize::from(dimmed_frame.width) + usize::from(x);
            assert_eq!(
                plain_frame.cells[index], dimmed_frame.cells[index],
                "popup cell {x},{y}"
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
    let left_of_popup = usize::from(popup.y) * usize::from(dimmed_frame.width)
        + usize::from(popup.x.saturating_sub(2));
    assert_ne!(
        plain_frame.cells[left_of_popup], dimmed_frame.cells[left_of_popup],
        "the unfocused pane around the popup is dimmed"
    );
}

#[test]
fn fast_surface_patch_rows_of_an_unfocused_pane_stay_dimmed() {
    let mut state = dimming_state(0.5);
    let surface = split_surface();
    let panes = surface.panes.clone();
    let base = composed(&mut state, surface);

    let ClientPaneSurfacePatchOutcome::Applied(Some(patch)) =
        state.apply_pane_surface_patch(PaneSurfacePatch {
            boot_id: "boot-1".into(),
            projection_revision: 1,
            base_surface_revision: 1,
            surface_revision: 2,
            rows: vec![
                PaneSurfacePatchRow {
                    x: 0,
                    y: 1,
                    cells: vec![text_cell("A"); 4],
                },
                PaneSurfacePatchRow {
                    x: 4,
                    y: 1,
                    cells: vec![text_cell("B"); 4],
                },
            ],
            panes,
            cursor: None,
        })
    else {
        panic!("expected the fast retained patch");
    };
    let patched = apply_composed_surface_patch(&base, patch).expect("apply composed patch");

    for x in 0..4 {
        let cell = pane_cell(&state, &patched, x, 1);
        assert_eq!((cell.symbol.as_str(), cell.fg), ("A", color_to_u32(TEXT)));
    }
    for x in 4..8 {
        let cell = pane_cell(&state, &patched, x, 1);
        assert_eq!((cell.symbol.as_str(), cell.fg), ("B", color_to_u32(DIMMED)));
    }
    // The retained surface keeps the pane's own colors; only the composed output is dimmed.
    let retained = &state.pane_surface.as_ref().expect("surface").frame;
    assert_eq!(retained.cells[8 + 5].fg, color_to_u32(TEXT));

    // A full recomposition dims the patched cells the same way.
    let recomposed = state.compose(100, 30).expect("recomposed frame").frame;
    assert_eq!(recomposed.cells, patched.cells);
}

#[test]
fn host_palette_and_foreground_reports_feed_the_dim() {
    let mut state = dimming_state(0.5);
    state.host_foreground = None;
    let outcome = state.handle_raw_events(vec![
        RawInputEvent::HostDefaultColor {
            kind: crate::terminal_theme::DefaultColorKind::Foreground,
            color: RgbColor {
                r: 200,
                g: 200,
                b: 200,
            },
        },
        RawInputEvent::HostPaletteColors {
            colors: vec![(1, RgbColor { r: 200, g: 0, b: 0 })],
        },
    ]);
    assert!(outcome.repaint);
    assert_eq!(
        state.host_foreground,
        Some(RgbColor {
            r: 200,
            g: 200,
            b: 200
        })
    );
    assert_eq!(state.host_palette[1], Some(RgbColor { r: 200, g: 0, b: 0 }));
}
