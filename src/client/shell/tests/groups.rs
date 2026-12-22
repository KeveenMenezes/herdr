use super::*;
use crate::protocol::ClientShellGroup;

fn member(id: &str, number: usize, label: &str, group: Option<&str>) -> ClientShellWorkspace {
    let mut workspace = snapshot().workspaces.remove(0);
    workspace.workspace_id = id.into();
    workspace.number = number;
    workspace.label = label.into();
    workspace.branch = None;
    workspace.focused = id == "ws_1";
    workspace.group = group.map(str::to_string);
    workspace
}

/// ws_1 alone, then env (ws_2, ws_4) at ws_2's position, ws_3 alone, web (ws_5).
fn grouped_snapshot() -> ClientShellSnapshot {
    let mut projected = snapshot();
    projected.workspaces = vec![
        member("ws_1", 1, "solo", None),
        member("ws_2", 2, "task-a", Some("env")),
        member("ws_3", 3, "loose", None),
        member("ws_4", 4, "task-b", Some("env")),
        member("ws_5", 5, "site", Some("web")),
    ];
    projected.groups = vec![ClientShellGroup {
        name: "env".into(),
        tokens: vec![("wip".into(), "2/3".into())],
    }];
    projected
}

fn groups_config(extra: &str) -> Config {
    toml::from_str(&format!(
        r##"[ui.sidebar.groups]
header = [
  {{ token = "group", bold = true }},
  {{ token = "fill", char = "─" }},
  "state_icon",
  "$wip",
]
{extra}
"##
    ))
    .expect("groups config")
}

fn state_with(config: &Config, projected: ClientShellSnapshot) -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(config));
    state.set_snapshot(Box::new(projected));
    state.set_pane_surface(surface());
    state
}

fn hit_ids(state: &ClientShellState) -> Vec<String> {
    state
        .hits
        .workspaces
        .iter()
        .map(|hit| hit.workspace_id.clone())
        .collect()
}

fn hit_rect(state: &ClientShellState, workspace_id: &str) -> Rect {
    state
        .hits
        .workspaces
        .iter()
        .find(|hit| hit.workspace_id == workspace_id)
        .unwrap_or_else(|| panic!("{workspace_id} should render"))
        .rect
}

fn sidebar_row(frame: &FrameData, y: u16, width: usize) -> String {
    frame_rows(frame)[y as usize].chars().take(width).collect()
}

fn click(state: &mut ClientShellState, column: u16, row: u16) {
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::empty(),
        })]);
    }
}

#[test]
fn group_members_sit_together_under_a_header_with_the_group_tokens() {
    let config = groups_config("gap = 1");
    let mut state = state_with(&config, grouped_snapshot());
    let frame = state.compose(106, 30).expect("frame");

    assert_eq!(hit_ids(&state), ["ws_1", "ws_2", "ws_4", "ws_3", "ws_5"]);
    let first = hit_rect(&state, "ws_2");
    let header = sidebar_row(&frame, first.y - 1, first.width as usize);
    assert!(header.contains("env─"), "{header:?}");
    assert!(header.trim_end().ends_with("2/3"), "{header:?}");
    assert_eq!(
        hit_rect(&state, "ws_4").y,
        first.bottom(),
        "members are contiguous"
    );
    let solo = hit_rect(&state, "ws_1");
    assert_eq!(
        first.y - 1,
        solo.bottom() + 1,
        "one blank line before the header"
    );
    assert!(sidebar_row(&frame, solo.bottom(), first.width as usize)
        .trim()
        .is_empty());
    let loose = hit_rect(&state, "ws_3");
    assert_eq!(
        loose.y,
        hit_rect(&state, "ws_4").bottom() + 1,
        "gap after the group"
    );
    let web = hit_rect(&state, "ws_5");
    let web_header = sidebar_row(&frame, web.y - 1, web.width as usize);
    assert!(web_header.contains("web─"), "{web_header:?}");
    assert!(!web_header.contains("2/3"), "{web_header:?}");
}

#[test]
fn sidebar_without_groups_is_unchanged_by_the_groups_config() {
    let mut plain = state_with(&Config::default(), snapshot());
    let mut configured = state_with(
        &groups_config("gap = 2\nauto_collapse_after = \"1h\""),
        snapshot(),
    );
    let plain_frame = plain.compose(106, 30).expect("frame");
    let configured_frame = configured.compose(106, 30).expect("frame");
    assert_eq!(frame_rows(&plain_frame), frame_rows(&configured_frame));
}

#[test]
fn member_indent_shifts_group_members_but_not_the_parent_or_loose_workspaces() {
    let mut projected = grouped_snapshot();
    projected.workspaces[1].tokens = vec![("role".into(), "epic".into())];
    projected.workspaces[3].agent_status = AgentStatus::Working;
    let row_text = |config: &Config| {
        let mut state = state_with(config, projected.clone());
        let frame = state.compose(106, 30).expect("frame");
        ["ws_1", "ws_2", "ws_3", "ws_4", "ws_5"]
            .map(|id| {
                let rect = hit_rect(&state, id);
                sidebar_row(&frame, rect.y, rect.width as usize)
            })
            .to_vec()
    };
    let plain_rows = row_text(&groups_config(""));
    let indented_rows = row_text(&groups_config(
        "member_indent = 2\nmember_indent_except = \"$role\"\n[ui.status_icons]\nworking = \"•\"\nidle = \"◦\"",
    ));

    // ws_1 / ws_3 are outside any group and ws_2 is the group's parent ($role): same columns.
    for (index, id) in [(0, "ws_1"), (1, "ws_2"), (2, "ws_3")] {
        let (plain_row, indented_row) = (&plain_rows[index], &indented_rows[index]);
        assert_eq!(
            plain_row.find(|ch: char| !ch.is_whitespace()),
            indented_row.find(|ch: char| !ch.is_whitespace()),
            "{id}: {plain_row:?} vs {indented_row:?}"
        );
    }
    // ws_4 (task-b) and ws_5 (site) are plain members: two columns further right.
    for (index, id) in [(3, "ws_4"), (4, "ws_5")] {
        let (plain_row, indented_row) = (&plain_rows[index], &indented_rows[index]);
        let column = |row: &str| row.chars().position(|ch| !ch.is_whitespace());
        assert_eq!(
            column(indented_row),
            column(plain_row).map(|column| column + 2),
            "{id}: {plain_row:?} vs {indented_row:?}"
        );
    }
    assert!(
        indented_rows[3].contains("• task-b"),
        "{:?}",
        indented_rows[3]
    );
    assert!(
        indented_rows[1].contains("◦ task-a"),
        "{:?}",
        indented_rows[1]
    );
    assert!(plain_rows[3].contains("● task-b"), "{:?}", plain_rows[3]);
}

#[test]
fn clicking_a_group_header_collapses_and_opens_it() {
    let config = groups_config("");
    let mut state = state_with(&config, grouped_snapshot());
    state.compose(106, 30).expect("frame");
    let first = hit_rect(&state, "ws_2");
    click(&mut state, first.x + 3, first.y - 1);
    let frame = state.compose(106, 30).expect("frame");

    assert_eq!(hit_ids(&state), ["ws_1", "ws_2", "ws_3", "ws_5"]);
    let collapsed = hit_rect(&state, "ws_2");
    assert_eq!(collapsed.height, 1, "a collapsed group is its header line");
    assert!(sidebar_row(&frame, collapsed.y, collapsed.width as usize).contains("env"));
    assert!(!frame_rows(&frame).iter().any(|row| row.contains("task-b")));
    assert!(state.collapsed_groups.contains("group:env"));

    click(&mut state, collapsed.x + 3, collapsed.y);
    state.compose(106, 30).expect("frame");
    assert_eq!(hit_ids(&state), ["ws_1", "ws_2", "ws_4", "ws_3", "ws_5"]);
    assert!(!state.collapsed_groups.contains("group:env"));
}

fn quiet_snapshot(hours_idle: [u64; 2]) -> ClientShellSnapshot {
    quiet_snapshot_at(super::super::sidebar::unix_now(), hours_idle)
}

fn quiet_snapshot_at(now: u64, hours_idle: [u64; 2]) -> ClientShellSnapshot {
    let mut projected = grouped_snapshot();
    projected.workspaces[1].idle_since = Some(now - hours_idle[0] * 3600);
    projected.workspaces[3].idle_since = Some(now - hours_idle[1] * 3600);
    projected
}

fn auto_collapsed(projected: &ClientShellSnapshot) -> bool {
    let config = groups_config("auto_collapse_after = \"8h\"");
    super::super::sidebar::effective_collapsed_groups(
        projected,
        &HashSet::new(),
        None,
        &ClientShellConfig::from_config(&config).groups,
        super::super::sidebar::unix_now(),
    )
    .contains("group:env")
}

#[test]
fn auto_collapse_after_collapses_a_group_quiet_for_longer_than_the_threshold() {
    assert!(auto_collapsed(&quiet_snapshot([10, 9])));
    assert!(
        !auto_collapsed(&quiet_snapshot([10, 2])),
        "one member recently busy"
    );
    let mut never_busy = quiet_snapshot([10, 9]);
    never_busy.workspaces[3].idle_since = None;
    assert!(!auto_collapsed(&never_busy), "no idle time reported");
    assert!(!super::super::sidebar::effective_collapsed_groups(
        &quiet_snapshot([10, 9]),
        &HashSet::new(),
        None,
        &crate::config::GroupsSidebarConfig::default(),
        super::super::sidebar::unix_now(),
    )
    .contains("group:env"));
}

#[test]
fn auto_collapse_reopens_when_a_member_needs_attention() {
    for (status, tokens) in [
        (AgentStatus::Blocked, Vec::new()),
        (AgentStatus::Done, Vec::new()),
        (AgentStatus::Working, Vec::new()),
        (
            AgentStatus::Idle,
            vec![("needs_you".to_string(), "review".to_string())],
        ),
    ] {
        let mut projected = quiet_snapshot([10, 9]);
        projected.workspaces[3].agent_status = status;
        projected.workspaces[3].tokens = tokens.clone();
        assert!(!auto_collapsed(&projected), "{status:?} {tokens:?}");
    }
    let mut empty_needs_you = quiet_snapshot([10, 9]);
    empty_needs_you.workspaces[3].tokens = vec![("needs_you".into(), String::new())];
    assert!(auto_collapsed(&empty_needs_you));
}

#[test]
fn opening_an_auto_collapsed_group_lasts_until_it_is_active_again() {
    let config = groups_config("auto_collapse_after = \"8h\"");
    let now = super::super::sidebar::unix_now();
    let mut state = state_with(&config, quiet_snapshot_at(now, [10, 9]));
    state.compose(106, 30).expect("frame");
    assert_eq!(hit_ids(&state), ["ws_1", "ws_2", "ws_3", "ws_5"]);

    let header = hit_rect(&state, "ws_2");
    click(&mut state, header.x + 3, header.y);
    state.compose(106, 30).expect("frame");
    assert_eq!(hit_ids(&state), ["ws_1", "ws_2", "ws_4", "ws_3", "ws_5"]);
    assert!(
        !state.collapsed_groups.contains("group:env"),
        "auto collapse is not saved as a manual collapse"
    );

    // Same quiet stretch (a new snapshot, same last activity): stays open.
    state.set_snapshot(Box::new(quiet_snapshot_at(now, [11, 9])));
    state.set_pane_surface(surface());
    state.compose(106, 30).expect("frame");
    assert_eq!(hit_ids(&state).len(), 5);

    // A member worked again and has been quiet since: the group collapses once more.
    state.set_snapshot(Box::new(quiet_snapshot_at(now, [10, 8])));
    state.set_pane_surface(surface());
    state.compose(106, 30).expect("frame");
    assert_eq!(hit_ids(&state), ["ws_1", "ws_2", "ws_3", "ws_5"]);
}

#[test]
fn enter_on_a_collapsed_group_header_opens_it_and_keeps_navigating() {
    let config = groups_config("");
    let mut state = state_with(&config, grouped_snapshot());
    state.toggle_collapsed_group(&ClientEndpointId::Local, "group:env".into());
    state.compose(106, 30).expect("frame");
    state.handle_input_bytes(&[0x02]);
    state.handle_input_bytes(b"w");
    assert_eq!(state.mode, ClientShellMode::Navigate);
    state.handle_input_bytes(b"\x1b[B");
    assert_eq!(
        state.navigate_workspace_id,
        state.navigation_target(&ClientEndpointId::Local, "ws_2")
    );
    let outcome = state.handle_input_bytes(b"\r");
    assert!(outcome.actions.is_empty());
    assert_eq!(state.mode, ClientShellMode::Navigate);
    assert!(!state.collapsed_groups.contains("group:env"));
    state.compose(106, 30).expect("frame");
    assert_eq!(hit_ids(&state), ["ws_1", "ws_2", "ws_4", "ws_3", "ws_5"]);
}

#[test]
fn picker_folds_a_named_group_and_protects_its_hidden_member() {
    let mut state = state_with(&groups_config(""), grouped_snapshot());
    state.compose(106, 30).expect("frame");
    for key in [&b"\x02"[..], b"w", b"j", b"j"] {
        state.handle_input_bytes(key);
    }
    let target =
        |state: &ClientShellState, id: &str| state.navigation_target(&ClientEndpointId::Local, id);
    assert_eq!(state.navigate_workspace_id, target(&state, "ws_4"));

    state.handle_input_bytes(b"h");
    assert!(state.collapsed_groups.contains("group:env"));
    assert_eq!(state.navigate_workspace_id, target(&state, "ws_2"));
    for key in [b"r", b"d"] {
        let blocked = state.handle_input_bytes(key);
        assert!(blocked.actions.is_empty());
        assert!(state.overlay.is_none(), "the hidden member is not touched");
        assert_eq!(state.mode, ClientShellMode::Navigate);
    }

    state.handle_input_bytes(b"l");
    assert!(!state.collapsed_groups.contains("group:env"));
    assert_eq!(state.mode, ClientShellMode::Navigate);
    state.handle_input_bytes(b"r");
    assert!(matches!(state.overlay, Some(ClientShellOverlay::Rename(_))));
}

#[test]
fn picker_does_not_fold_groups_in_the_flat_lists() {
    for focus_mode in [true, false] {
        let mut state = state_with(&groups_config(""), grouped_snapshot());
        state.sidebar_focus = focus_mode;
        state.sidebar_collapsed = !focus_mode;
        state.compose(106, 30).expect("frame");
        state.handle_input_bytes(&[0x02]);
        state.handle_input_bytes(b"w");
        state.navigate_workspace_id = state.navigation_target(&ClientEndpointId::Local, "ws_4");
        state.handle_input_bytes(b"h");
        assert!(state.collapsed_groups.is_empty(), "focus {focus_mode}");
        assert_eq!(state.mode, ClientShellMode::Navigate);
    }
}

fn focused_by(state: &mut ClientShellState, action: crate::input::KeybindAction) -> Option<String> {
    let outcome = state.invoke_action_on_request(action);
    outcome.actions.iter().find_map(|action| match action {
        ClientShellAction::Endpoint { request, .. } => match &request.method {
            crate::api::schema::Method::WorkspaceFocus(target) => Some(target.workspace_id.clone()),
            _ => None,
        },
        _ => None,
    })
}

/// grouped_snapshot with the focus on env's second member (ws_4) instead of ws_1.
fn focused_in_group_snapshot() -> ClientShellSnapshot {
    let mut projected = grouped_snapshot();
    for workspace in &mut projected.workspaces {
        workspace.focused = workspace.workspace_id == "ws_4";
    }
    projected.focused_workspace_id = Some("ws_4".into());
    projected
}

#[test]
fn a_collapsed_group_keeps_its_focused_member_under_the_header() {
    let config = groups_config("");
    let mut state = state_with(&config, focused_in_group_snapshot());
    state.toggle_collapsed_group(&ClientEndpointId::Local, "group:env".into());
    let frame = state.compose(106, 30).expect("frame");

    assert_eq!(hit_ids(&state), ["ws_1", "ws_4", "ws_3", "ws_5"]);
    let focused = hit_rect(&state, "ws_4");
    assert_eq!(focused.height, 1, "the member row, not the header");
    assert!(sidebar_row(&frame, focused.y - 1, focused.width as usize).contains("env─"));
    assert!(sidebar_row(&frame, focused.y, focused.width as usize).contains("task-b"));
    assert!(!frame_rows(&frame).iter().any(|row| row.contains("task-a")));

    assert_eq!(
        focused_by(&mut state, crate::input::KeybindAction::NextWorkspace).as_deref(),
        Some("ws_3"),
        "next goes to the row below the focused member"
    );
    assert_eq!(
        focused_by(&mut state, crate::input::KeybindAction::PreviousWorkspace).as_deref(),
        Some("ws_1")
    );
}

#[test]
fn auto_collapse_never_collapses_the_group_with_the_focused_workspace() {
    let now = super::super::sidebar::unix_now();
    let mut projected = quiet_snapshot_at(now, [10, 9]);
    assert!(auto_collapsed(&projected));
    for workspace in &mut projected.workspaces {
        workspace.focused = workspace.workspace_id == "ws_2";
    }
    assert!(!auto_collapsed(&projected));
}

#[test]
fn the_group_header_ends_at_the_same_column_as_its_members() {
    let config = groups_config("");
    let mut state = state_with(&config, grouped_snapshot());
    let frame = state.compose(106, 30).expect("frame");
    let first = hit_rect(&state, "ws_2");
    let header = sidebar_row(&frame, first.y - 1, first.width as usize);
    let member = sidebar_row(&frame, first.y, first.width as usize);
    let last_drawn = |row: &str| row.trim_end().chars().count();
    assert!(
        last_drawn(&header) <= first.width as usize - 2,
        "header {header:?} leaves the same margin as the rows"
    );
    assert!(
        last_drawn(&member) <= first.width as usize - 2,
        "{member:?}"
    );
}

#[test]
fn the_narrow_sidebar_numbers_spaces_like_prefix_and_number() {
    let config = groups_config("");
    let mut state = state_with(&config, grouped_snapshot());
    state.toggle_collapsed_group(&ClientEndpointId::Local, "group:env".into());
    state.sidebar_collapsed = true;
    let frame = state.compose(106, 30).expect("frame");

    assert_eq!(hit_ids(&state), ["ws_1", "ws_2", "ws_3", "ws_4", "ws_5"]);
    let third = hit_rect(&state, "ws_3");
    assert!(
        sidebar_row(&frame, third.y, third.width as usize).starts_with('3'),
        "{:?}",
        sidebar_row(&frame, third.y, third.width as usize)
    );
    assert_eq!(
        focused_by(&mut state, crate::input::KeybindAction::SwitchWorkspace(2)).as_deref(),
        Some("ws_3"),
        "prefix+3 is the row numbered 3"
    );
    assert_eq!(
        focused_by(&mut state, crate::input::KeybindAction::NextWorkspace).as_deref(),
        Some("ws_2"),
        "next follows the numbers too"
    );

    assert_eq!(
        focused_by(&mut state, crate::input::KeybindAction::SwitchWorkspace(3)).as_deref(),
        Some("ws_4"),
        "a member of the collapsed group keeps its number in the narrow sidebar"
    );

    // With the full sidebar back, prefix+N follows its grouped list (env collapsed) again.
    state.sidebar_collapsed = false;
    state.compose(106, 30).expect("frame");
    assert_eq!(
        focused_by(&mut state, crate::input::KeybindAction::SwitchWorkspace(3)).as_deref(),
        Some("ws_5")
    );
}

#[test]
fn crossing_an_idle_threshold_asks_for_a_repaint_once() {
    let config: Config = toml::from_str(
        "[ui.sidebar.spaces]\ndim_idle_after = \"1h\"\n[ui.sidebar.groups]\nauto_collapse_after = \"8h\"\n",
    )
    .expect("config");
    let now = 1_000_000;
    let mut projected = grouped_snapshot();
    projected.workspaces[1].idle_since = Some(now - 3600 + 5); // dims 5 s from now
    projected.workspaces[3].idle_since = Some(now - 8 * 3600 + 20); // group collapses in 20 s
    let mut state = state_with(&config, projected);

    assert!(
        !state.tick_idle_thresholds_at(now),
        "the first tick only starts the clock"
    );
    assert!(!state.tick_idle_thresholds_at(now), "same second");
    assert!(!state.tick_idle_thresholds_at(now + 4));
    assert!(state.tick_idle_thresholds_at(now + 5), "ws_2 dims");
    assert!(
        !state.tick_idle_thresholds_at(now + 6),
        "already repainted for it"
    );
    assert!(state.tick_idle_thresholds_at(now + 30), "env collapses");
    assert!(!state.tick_idle_thresholds_at(now + 31));

    let mut quiet = state_with(&groups_config(""), grouped_snapshot());
    quiet.tick_idle_thresholds_at(now);
    assert!(
        !quiet.tick_idle_thresholds_at(now + 9_999),
        "no thresholds configured"
    );
}

#[test]
fn a_worktree_child_in_a_named_group_gives_its_parent_no_chevron_or_status() {
    let config = groups_config("");
    let mut projected = grouped_snapshot();
    for (index, linked) in [(0, false), (3, true)] {
        projected.workspaces[index].worktree = Some(ClientShellWorktree {
            key: "repo".into(),
            label: "repo".into(),
            is_linked_worktree: linked,
        });
    }
    projected.workspaces[3].agent_status = AgentStatus::Blocked;
    let mut state = state_with(&config, projected);
    state.collapsed_groups.insert("repo".into());
    let frame = state.compose(106, 30).expect("frame");

    let parent = state
        .hits
        .workspaces
        .iter()
        .find(|hit| hit.workspace_id == "ws_1")
        .expect("parent row");
    assert!(
        parent.group_toggle.is_none(),
        "nothing to collapse under it"
    );
    let row = sidebar_row(&frame, parent.rect.y, parent.rect.width as usize);
    assert!(!row.contains('▸') && !row.contains('▾'), "{row:?}");
    assert_eq!(
        super::super::sidebar::displayed_workspace_status(
            state.snapshot.as_deref().unwrap(),
            &state.snapshot.as_deref().unwrap().workspaces[0],
            &state.collapsed_groups,
        ),
        AgentStatus::Idle,
        "the grouped child's status stays with its group"
    );
}
