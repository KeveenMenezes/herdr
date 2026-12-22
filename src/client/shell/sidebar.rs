use super::*;
use ratatui::{
    text::Line,
    widgets::{Paragraph, Widget},
};

pub(in crate::client::shell) fn workspace_selection_background(
    palette: &Palette,
) -> ratatui::style::Color {
    if palette.selection_bg == ratatui::style::Color::Reset {
        palette.active_row_bg
    } else {
        palette.selection_bg
    }
}

pub(in crate::client::shell) fn workspace_active_background(
    palette: &Palette,
    navigating: bool,
) -> ratatui::style::Color {
    // The fallback cursor shares the active-row color; only fill the cursor while navigating.
    if navigating && palette.selection_bg == ratatui::style::Color::Reset {
        palette.sidebar_bg
    } else {
        palette.active_row_bg
    }
}

pub(in crate::client::shell) fn collapsed_sidebar_sections(
    area: Rect,
) -> (Rect, Option<u16>, Rect) {
    let content = Rect::new(area.x, area.y, area.width.saturating_sub(1), area.height);
    if content.is_empty() {
        return (Rect::default(), None, Rect::default());
    }
    if content.height < 7 {
        return (content, None, Rect::default());
    }
    let workspace_height = content.height.div_ceil(2);
    let divider_y = content.y + workspace_height;
    let detail_height = content.height.saturating_sub(workspace_height + 1);
    (
        Rect::new(content.x, content.y, content.width, workspace_height),
        Some(divider_y),
        Rect::new(content.x, divider_y + 1, content.width, detail_height),
    )
}

pub(crate) fn render_collapsed_sidebar(
    buffer: &mut Buffer,
    area: Rect,
    snapshot: &ClientShellSnapshot,
    config: &ClientShellConfig,
    selected_workspace_id: Option<&str>,
    focus_mode: bool,
    hits: &mut ShellHitMap,
) {
    let palette = &config.palette;
    let selection_background = workspace_selection_background(palette);
    let active_background = workspace_active_background(palette, selected_workspace_id.is_some());
    render_sidebar_background(buffer, area, palette);
    let (workspace_area, divider_y, detail_area) = collapsed_sidebar_sections(area);
    let visible = if focus_mode {
        sidebar_workspace_entries(snapshot, &HashSet::new(), true)
            .into_iter()
            .map(|entry| &snapshot.workspaces[entry.index])
            .collect::<Vec<_>>()
    } else {
        snapshot.workspaces.iter().collect()
    };
    for (index, workspace) in visible
        .into_iter()
        .take(workspace_area.height as usize)
        .enumerate()
    {
        let rect = Rect::new(
            workspace_area.x,
            workspace_area.y + index as u16,
            workspace_area.width,
            1,
        );
        let selected = selected_workspace_id == Some(workspace.workspace_id.as_str());
        if selected {
            buffer.set_style(rect, Style::default().bg(selection_background));
        } else if workspace.focused {
            buffer.set_style(rect, Style::default().bg(active_background));
        }
        let number_style = if selected {
            Style::default()
                .fg(palette.overlay1)
                .bg(selection_background)
        } else if workspace.focused {
            Style::default().fg(palette.text).bg(active_background)
        } else {
            Style::default().fg(palette.overlay0)
        };
        put_text(
            buffer,
            rect.x,
            rect.y,
            rect.width.min(2),
            &format!("{:<2}", index + 1),
            number_style,
        );
        let status = workspace.agent_status;
        put_text(
            buffer,
            rect.x.saturating_add(2),
            rect.y,
            rect.width.saturating_sub(2),
            status_icon(status, config.indicators()),
            Style::default().fg(status_color(status, palette)),
        );
        hits.workspaces.push(WorkspaceHit {
            rect,
            endpoint_id: ClientEndpointId::Local,
            workspace_id: workspace.workspace_id.clone(),
            indented: false,
            group_toggle: None,
        });
    }

    if let Some(divider_y) = divider_y {
        put_text(
            buffer,
            workspace_area.x,
            divider_y,
            workspace_area.width,
            &"─".repeat(workspace_area.width as usize),
            Style::default().fg(palette.surface_dim),
        );
    }

    let detail_content = Rect::new(
        detail_area.x,
        detail_area.y,
        detail_area.width,
        detail_area.height.saturating_sub(1),
    );
    for (index, pane_id) in super::ordered_agent_pane_ids(snapshot, config.agent_panel_sort)
        .into_iter()
        .take(detail_content.height as usize)
        .enumerate()
    {
        let Some(agent) = snapshot
            .agents
            .iter()
            .find(|agent| agent.pane_id == pane_id)
        else {
            continue;
        };
        let rect = Rect::new(
            detail_content.x,
            detail_content.y + index as u16,
            detail_content.width,
            1,
        );
        if agent.focused {
            buffer.set_style(rect, Style::default().bg(palette.active_row_bg));
        }
        put_text(
            buffer,
            rect.x,
            rect.y,
            rect.width.min(2),
            &format!("{:<2}", index + 1),
            Style::default().fg(if agent.focused {
                palette.text
            } else {
                palette.overlay0
            }),
        );
        put_text(
            buffer,
            rect.x.saturating_add(2),
            rect.y,
            rect.width.saturating_sub(2),
            status_icon(agent.agent_status, config.indicators()),
            Style::default().fg(status_color(agent.agent_status, palette)),
        );
        hits.agents.push((rect, pane_id));
    }
    hits.sidebar_toggle = if area.is_empty() || workspace_area.width == 0 {
        Rect::default()
    } else {
        Rect::new(
            workspace_area.x + workspace_area.width / 2,
            area.bottom().saturating_sub(1),
            1,
            1,
        )
    };
    put_text(
        buffer,
        hits.sidebar_toggle.x,
        hits.sidebar_toggle.y,
        hits.sidebar_toggle.width,
        "»",
        if super::super::global_menu::global_menu_attention(snapshot) {
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(palette.overlay0)
        },
    );
}

pub(crate) fn render_sidebar(
    buffer: &mut Buffer,
    area: Rect,
    snapshot: &ClientShellSnapshot,
    config: &ClientShellConfig,
    state: &mut ShellRenderState<'_>,
    hits: &mut ShellHitMap,
) {
    let palette = &config.palette;
    render_sidebar_background(buffer, area, palette);
    hits.sidebar_divider = if area.is_empty() {
        Rect::default()
    } else {
        Rect::new(area.right().saturating_sub(1), area.y, 1, area.height)
    };
    let (workspace_area, detail_area) =
        crate::ui::expanded_sidebar_sections(area, state.sidebar_section_split);
    hits.sidebar_section_divider =
        crate::ui::sidebar_section_divider_rect(area, state.sidebar_section_split);
    put_text(
        buffer,
        workspace_area.x,
        workspace_area.y,
        workspace_area.width,
        if state.sidebar_focus {
            " spaces · focus"
        } else {
            " spaces"
        },
        Style::default()
            .fg(palette.overlay0)
            .add_modifier(Modifier::BOLD),
    );

    // Focus mode lists flat: no group is collapsed there, so no aggregated status or chevron.
    let no_collapsed_groups = HashSet::new();
    let collapsed_groups = if state.sidebar_focus {
        &no_collapsed_groups
    } else {
        state.collapsed_groups
    };
    let entries = sidebar_workspace_entries(snapshot, collapsed_groups, state.sidebar_focus);
    let body = Rect::new(
        workspace_area.x,
        workspace_area.y.saturating_add(WORKSPACE_HEADER_ROWS),
        workspace_area.width,
        workspace_area
            .height
            .saturating_sub(WORKSPACE_HEADER_ROWS + 1),
    );
    hits.workspace_body = body;
    let row_heights = entries
        .iter()
        .map(|entry| {
            snapshot
                .workspaces
                .get(entry.index)
                .map(|workspace| {
                    entry_height(
                        entry,
                        workspace_rows(
                            workspace,
                            displayed_workspace_status(snapshot, workspace, collapsed_groups),
                            entry.indented,
                            &config.spaces,
                        )
                        .len(),
                    )
                })
                .unwrap_or(1)
        })
        .collect::<Vec<_>>();
    let gaps = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| entry_gap(entry, entries.get(index + 1), config))
        .collect::<Vec<_>>();
    let mut metrics = super::scroll::list_scroll_metrics(
        &row_heights,
        &gaps,
        body.height,
        *state.workspace_scroll,
    );
    if !body.is_empty() && std::mem::take(state.reveal_focused_workspace) {
        if let Some(target) = entries
            .iter()
            .position(|entry| snapshot.workspaces[entry.index].focused)
        {
            *state.workspace_scroll = super::scroll::list_scroll_start_to_reveal(
                &row_heights,
                &gaps,
                body.height,
                *state.workspace_scroll,
                target,
            );
            metrics = super::scroll::list_scroll_metrics(
                &row_heights,
                &gaps,
                body.height,
                *state.workspace_scroll,
            );
        }
    }
    hits.workspace_max_scroll = metrics.max_offset_from_bottom;
    hits.workspace_scroll_metrics = Some(metrics);
    *state.workspace_scroll = metrics
        .max_offset_from_bottom
        .saturating_sub(metrics.offset_from_bottom);
    let show_scrollbar = metrics.max_offset_from_bottom > 0 && body.width > 1;
    let content_width = body.width.saturating_sub(u16::from(show_scrollbar));
    let now_unix = unix_now();
    let mut y = body.y;
    // Focus mode keeps the focused space listed; when it is the only one and does not need the
    // user either, say so under it.
    let nothing_needs_you = state.sidebar_focus
        && !entries.iter().any(|entry| {
            snapshot
                .workspaces
                .get(entry.index)
                .is_some_and(|workspace| workspace_needs_you(snapshot, workspace))
        });
    for (entry_position, entry) in entries.iter().enumerate().skip(*state.workspace_scroll) {
        let Some(workspace) = snapshot.workspaces.get(entry.index) else {
            continue;
        };
        let status = displayed_workspace_status(snapshot, workspace, collapsed_groups);
        let rows = workspace_rows(workspace, status, entry.indented, &config.spaces);
        let row_height = entry_height(entry, rows.len()).min(body.height);
        if y.saturating_add(row_height) > body.bottom() {
            break;
        }
        let rect = Rect::new(body.x, y, content_width, row_height);
        let (rows_rect, group_header) = split_group_header(rect, entry);
        let selected = state.selected_workspace_id.is_some_and(|target| {
            target.matches(state.active_endpoint_id, &workspace.workspace_id)
        });
        let dragged = state.dragged_workspace_id == Some(workspace.workspace_id.as_str());
        let focused = entry_focused(snapshot, entry, workspace);
        let highlight = if entry.group_collapsed {
            rect
        } else {
            rows_rect
        };
        let navigating = state.selected_workspace_id.is_some();
        if selected {
            buffer.set_style(
                highlight,
                Style::default().bg(workspace_selection_background(palette)),
            );
        } else if dragged {
            buffer.set_style(highlight, Style::default().bg(palette.surface1));
        } else if focused {
            buffer.set_style(
                highlight,
                Style::default().bg(workspace_active_background(palette, navigating)),
            );
        }
        let header_toggle = group_header
            .zip(entry.group.as_deref())
            .map(|(line, group)| render_group_header(buffer, line, snapshot, group, config));
        if !entry.group_collapsed {
            render_workspace_rows(
                buffer,
                rows_rect,
                status,
                config.indicators(),
                entry,
                group_member_indent(&config.groups, entry, workspace),
                rows,
                WorkspaceRowState {
                    focused,
                    selected,
                    navigating,
                    dragged,
                },
                palette,
            );
            if !(focused || selected || dragged)
                && workspace_idle_dimmed(workspace, &config.spaces, now_unix)
            {
                buffer.set_style(rows_rect, Style::default().add_modifier(Modifier::DIM));
            }
        }
        let group_toggle = header_toggle.or_else(|| {
            (entry.group.is_none() && !state.sidebar_focus).then(|| {
                render_parent_group_toggle(
                    buffer,
                    rows_rect,
                    snapshot,
                    entry.index,
                    collapsed_groups,
                    palette,
                )
            })?
        });
        hits.workspaces.push(WorkspaceHit {
            rect: highlight,
            endpoint_id: ClientEndpointId::Local,
            workspace_id: workspace.workspace_id.clone(),
            indented: entry.indented,
            group_toggle,
        });
        let gap = entry_gap(entry, entries.get(entry_position + 1), config);
        y = y.saturating_add(row_height + gap);
    }
    if nothing_needs_you {
        let line = if entries.is_empty() {
            y
        } else {
            y.saturating_add(1)
        };
        if line < body.bottom() {
            put_text(
                buffer,
                body.x.saturating_add(1),
                line,
                body.width.saturating_sub(1),
                "nothing needs you",
                Style::default().fg(palette.overlay0),
            );
        }
    }

    if show_scrollbar {
        let track = Rect::new(body.right().saturating_sub(1), body.y, 1, body.height);
        hits.workspace_scrollbar = track;
        super::scroll::render_list_scrollbar(buffer, track, metrics, palette);
    }

    if let Some(row) = state.workspace_drop_indicator_row.filter(|row| {
        *row >= workspace_area.y.saturating_add(1)
            && *row < workspace_area.bottom().saturating_sub(1)
    }) {
        put_text(
            buffer,
            body.x,
            row,
            body.width,
            &"─".repeat(body.width as usize),
            Style::default().fg(palette.accent),
        );
    }

    let footer_y = workspace_area.bottom().saturating_sub(1);
    if config.mouse_capture {
        hits.new_workspace = Rect::new(
            workspace_area.x,
            footer_y,
            5.min(workspace_area.width),
            u16::from(workspace_area.height > 0),
        );
        put_text(
            buffer,
            workspace_area.x,
            footer_y,
            workspace_area.width,
            " new",
            Style::default().fg(palette.overlay0),
        );
        let attention = super::super::global_menu::global_menu_attention(snapshot);
        let launcher_width = if attention { 8 } else { 6 }.min(workspace_area.width);
        hits.global_launcher = Rect::new(
            workspace_area.right().saturating_sub(launcher_width),
            footer_y,
            launcher_width,
            1,
        );
        if attention {
            let start_x = workspace_area.right().saturating_sub(6);
            put_text(
                buffer,
                start_x,
                footer_y,
                2,
                "● ",
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            );
            put_text(
                buffer,
                start_x.saturating_add(2),
                footer_y,
                4,
                "menu",
                Style::default().fg(palette.overlay0),
            );
        } else {
            put_right_text(
                buffer,
                workspace_area,
                footer_y,
                "menu",
                Style::default().fg(palette.overlay0),
            );
        }
    }

    super::render_agent_panel(
        buffer,
        detail_area,
        snapshot,
        config,
        state.agent_scroll,
        hits,
    );

    hits.sidebar_toggle = Rect::new(
        area.right().saturating_sub(2),
        area.bottom().saturating_sub(1),
        u16::from(area.width > 1),
        u16::from(area.height > 0),
    );
    put_text(
        buffer,
        hits.sidebar_toggle.x,
        hits.sidebar_toggle.y,
        hits.sidebar_toggle.width,
        "«",
        Style::default().fg(palette.overlay0),
    );
}

/// Whether a workspace needs the user: an agent blocked or finished and not seen yet, or a
/// non-empty `needs_you` workspace token.
pub(crate) fn workspace_needs_you(
    snapshot: &ClientShellSnapshot,
    workspace: &crate::protocol::ClientShellWorkspace,
) -> bool {
    let attention = |status: crate::api::schema::AgentStatus| {
        matches!(
            status,
            crate::api::schema::AgentStatus::Blocked | crate::api::schema::AgentStatus::Done
        )
    };
    attention(workspace.agent_status)
        || snapshot.agents.iter().any(|agent| {
            agent.workspace_id == workspace.workspace_id && attention(agent.agent_status)
        })
        || workspace
            .tokens
            .iter()
            .any(|(name, value)| name == "needs_you" && !value.trim().is_empty())
}

/// The Spaces list the sidebar shows. In focus mode it is flat and keeps only the workspaces
/// that need the user, plus the focused one so the list never loses its reference.
pub(crate) fn sidebar_workspace_entries(
    snapshot: &ClientShellSnapshot,
    collapsed_groups: &HashSet<String>,
    focus_mode: bool,
) -> Vec<WorkspaceEntry> {
    if !focus_mode {
        return workspace_entries(snapshot, collapsed_groups);
    }
    snapshot
        .workspaces
        .iter()
        .enumerate()
        .filter(|(_, workspace)| workspace.focused || workspace_needs_you(snapshot, workspace))
        .map(|(index, _)| WorkspaceEntry {
            index,
            ..WorkspaceEntry::default()
        })
        .collect()
}

pub(crate) fn workspace_entries(
    snapshot: &ClientShellSnapshot,
    collapsed_groups: &HashSet<String>,
) -> Vec<WorkspaceEntry> {
    // Workspaces in a named group are listed together under its header, at the position of the
    // group's first member. Worktree nesting applies only to workspaces outside named groups.
    let mut named = HashMap::<&str, Vec<usize>>::new();
    let mut members = HashMap::<&str, Vec<usize>>::new();
    for (index, workspace) in snapshot.workspaces.iter().enumerate() {
        if let Some(group) = workspace.group.as_deref() {
            named.entry(group).or_default().push(index);
        } else if let Some(worktree) = &workspace.worktree {
            members.entry(&worktree.key).or_default().push(index);
        }
    }
    let grouped = members
        .iter()
        .filter(|(_, indices)| {
            indices.iter().any(|index| {
                snapshot.workspaces[*index]
                    .worktree
                    .as_ref()
                    .is_some_and(|worktree| worktree.is_linked_worktree)
            }) && indices.iter().any(|index| {
                snapshot.workspaces[*index]
                    .worktree
                    .as_ref()
                    .is_some_and(|worktree| !worktree.is_linked_worktree)
            })
        })
        .map(|(key, _)| *key)
        .collect::<HashSet<_>>();
    let mut emitted = HashSet::<&str>::new();
    let mut emitted_named = HashSet::<&str>::new();
    let mut entries = Vec::new();
    for (index, workspace) in snapshot.workspaces.iter().enumerate() {
        if let Some(group) = workspace.group.as_deref() {
            if !emitted_named.insert(group) {
                continue;
            }
            let Some(group_members) = named.get(group) else {
                continue;
            };
            if collapsed_groups.contains(&group_collapse_key(group)) {
                // A collapsed group never hides the focused workspace: the header stays and the
                // focused member shows under it, like a collapsed worktree keeps its active child.
                let focused = group_members
                    .iter()
                    .copied()
                    .find(|member| snapshot.workspaces[*member].focused);
                entries.push(WorkspaceEntry {
                    index: focused.unwrap_or(index),
                    group: Some(group.to_string()),
                    group_header: true,
                    group_collapsed: focused.is_none(),
                    ..WorkspaceEntry::default()
                });
                continue;
            }
            for (position, member) in group_members.iter().copied().enumerate() {
                entries.push(WorkspaceEntry {
                    index: member,
                    group: Some(group.to_string()),
                    group_header: position == 0,
                    ..WorkspaceEntry::default()
                });
            }
            continue;
        }
        let Some(worktree) = workspace
            .worktree
            .as_ref()
            .filter(|worktree| grouped.contains(worktree.key.as_str()))
        else {
            entries.push(WorkspaceEntry {
                index,
                ..WorkspaceEntry::default()
            });
            continue;
        };
        if !emitted.insert(&worktree.key) {
            continue;
        }
        let Some(group_members) = members.get(worktree.key.as_str()) else {
            continue;
        };
        for parent in group_members.iter().copied().filter(|member| {
            snapshot.workspaces[*member]
                .worktree
                .as_ref()
                .is_some_and(|worktree| !worktree.is_linked_worktree)
        }) {
            entries.push(WorkspaceEntry {
                index: parent,
                ..WorkspaceEntry::default()
            });
        }
        if collapsed_groups.contains(&worktree.key) {
            if let Some(active) = group_members.iter().copied().find(|member| {
                let workspace = &snapshot.workspaces[*member];
                workspace.focused
                    && workspace
                        .worktree
                        .as_ref()
                        .is_some_and(|worktree| worktree.is_linked_worktree)
            }) {
                entries.push(WorkspaceEntry {
                    index: active,
                    indented: true,
                    last_child: true,
                    ..WorkspaceEntry::default()
                });
            }
            continue;
        }
        let children = group_members
            .iter()
            .copied()
            .filter(|member| {
                snapshot.workspaces[*member]
                    .worktree
                    .as_ref()
                    .is_some_and(|worktree| worktree.is_linked_worktree)
            })
            .collect::<Vec<_>>();
        for (child_index, child) in children.iter().enumerate() {
            entries.push(WorkspaceEntry {
                index: *child,
                indented: true,
                last_child: child_index + 1 == children.len(),
                ..WorkspaceEntry::default()
            });
        }
    }
    entries
}

/// Collapsed-state key of a named workspace group. Worktree groups use their repository path,
/// which never starts with this prefix.
pub(in crate::client::shell) const GROUP_COLLAPSE_KEY_PREFIX: &str = "group:";

pub(in crate::client::shell) fn group_collapse_key(group: &str) -> String {
    format!("{GROUP_COLLAPSE_KEY_PREFIX}{group}")
}

fn group_member_needs_attention(workspace: &ClientShellWorkspace) -> bool {
    use crate::api::schema::AgentStatus;
    matches!(
        workspace.agent_status,
        AgentStatus::Working | AgentStatus::Blocked | AgentStatus::Done
    ) || workspace
        .tokens
        .iter()
        .any(|(name, value)| name == "needs_you" && !value.trim().is_empty())
}

/// When the group qualifies for `auto_collapse_after` right now, the start of its quiet stretch
/// (the latest time any member was busy). Every member must report an idle time older than the
/// threshold, and none may be focused, working, blocked, done and unseen, or carry a `$needs_you`
/// value: the group the user is in never collapses under them.
pub(in crate::client::shell) fn group_quiet_since(
    snapshot: &ClientShellSnapshot,
    group: &str,
    config: &crate::config::GroupsSidebarConfig,
    now_unix: u64,
) -> Option<u64> {
    let threshold = config.auto_collapse_after?.as_secs();
    let mut latest = None;
    for workspace in snapshot
        .workspaces
        .iter()
        .filter(|workspace| workspace.group.as_deref() == Some(group))
    {
        if workspace.focused || group_member_needs_attention(workspace) {
            return None;
        }
        let idle_since = workspace.idle_since?;
        if now_unix.saturating_sub(idle_since) < threshold {
            return None;
        }
        latest = latest.max(Some(idle_since));
    }
    latest
}

/// The collapsed keys to draw with: the ones the user collapsed, plus the named groups that
/// `auto_collapse_after` collapses, unless the user opened that group during the same quiet
/// stretch (`opened` maps a group key to the stretch it was opened in).
pub(in crate::client::shell) fn effective_collapsed_groups(
    snapshot: &ClientShellSnapshot,
    collapsed: &HashSet<String>,
    opened: Option<&HashMap<String, u64>>,
    config: &crate::config::GroupsSidebarConfig,
    now_unix: u64,
) -> HashSet<String> {
    let mut effective = collapsed.clone();
    if config.auto_collapse_after.is_none() {
        return effective;
    }
    let mut seen = HashSet::new();
    for group in snapshot
        .workspaces
        .iter()
        .filter_map(|workspace| workspace.group.as_deref())
    {
        if !seen.insert(group) {
            continue;
        }
        let Some(quiet_since) = group_quiet_since(snapshot, group, config, now_unix) else {
            continue;
        };
        let key = group_collapse_key(group);
        if opened.and_then(|opened| opened.get(&key)) != Some(&quiet_since) {
            effective.insert(key);
        }
    }
    effective
}

/// Lines an entry takes: the group header, then the workspace rows unless the group is collapsed.
pub(in crate::client::shell) fn entry_height(entry: &WorkspaceEntry, workspace_rows: usize) -> u16 {
    let header = u16::from(entry.group_header);
    if entry.group_collapsed {
        return header;
    }
    header.saturating_add(workspace_rows.max(1).min(u16::MAX as usize) as u16)
}

/// Blank lines after `entry`: `groups.gap` where a group starts or ends (at least the row gap),
/// otherwise the spaces row gap before a top-level entry.
pub(in crate::client::shell) fn entry_gap(
    entry: &WorkspaceEntry,
    next: Option<&WorkspaceEntry>,
    config: &ClientShellConfig,
) -> u16 {
    let Some(next) = next else {
        return 0;
    };
    let row_gap = u16::from(!next.indented) * config.spaces.row_gap;
    if next.group_header || (entry.group.is_some() && next.group.is_none()) {
        config.groups.gap.max(row_gap)
    } else {
        row_gap
    }
}

/// Splits an entry's rect into the workspace rows and, for a group's first member, the header
/// line above them. A collapsed group is the header alone.
/// Columns a group member's rows shift right under the group header: `groups.member_indent`, except
/// for the member that reports a value for `groups.member_indent_except` (the group's parent).
/// Workspaces outside a group are never shifted.
pub(in crate::client::shell) fn group_member_indent(
    groups: &crate::config::GroupsSidebarConfig,
    entry: &WorkspaceEntry,
    workspace: &ClientShellWorkspace,
) -> u16 {
    if entry.group.is_none() || groups.member_indent == 0 {
        return 0;
    }
    let parent = groups.member_indent_except.as_deref().is_some_and(|token| {
        workspace
            .tokens
            .iter()
            .any(|(name, value)| name == token && !value.trim().is_empty())
    });
    if parent {
        0
    } else {
        groups.member_indent
    }
}

pub(in crate::client::shell) fn split_group_header(
    rect: Rect,
    entry: &WorkspaceEntry,
) -> (Rect, Option<Rect>) {
    if !entry.group_header || rect.height == 0 {
        return (rect, None);
    }
    let header = Rect::new(rect.x, rect.y, rect.width, 1);
    let rows = Rect::new(
        rect.x,
        rect.y.saturating_add(1),
        rect.width,
        rect.height.saturating_sub(1),
    );
    (rows, Some(header))
}

/// Whether the entry shows as focused: its workspace, or any member of a collapsed group.
pub(in crate::client::shell) fn entry_focused(
    snapshot: &ClientShellSnapshot,
    entry: &WorkspaceEntry,
    workspace: &ClientShellWorkspace,
) -> bool {
    if !entry.group_collapsed {
        return workspace.focused;
    }
    snapshot.workspaces.iter().any(|member| {
        member.focused
            && member.group.is_some()
            && member.group.as_deref() == entry.group.as_deref()
    })
}

/// Draws the group header line and returns the rect that toggles the group with its key.
pub(in crate::client::shell) fn render_group_header(
    buffer: &mut Buffer,
    line: Rect,
    snapshot: &ClientShellSnapshot,
    group: &str,
    config: &ClientShellConfig,
) -> (Rect, String) {
    let palette = &config.palette;
    let status = snapshot
        .workspaces
        .iter()
        .filter(|workspace| workspace.group.as_deref() == Some(group))
        .map(|workspace| workspace.agent_status)
        .max_by_key(|status| status_priority(*status))
        .unwrap_or(crate::api::schema::AgentStatus::Idle);
    let tokens = snapshot
        .groups
        .iter()
        .find(|candidate| candidate.name == group)
        .map(|candidate| candidate.tokens.iter().cloned().collect::<HashMap<_, _>>())
        .unwrap_or_default();
    let row = crate::ui::sidebar_group_header_row(&config.groups, group, &tokens);
    let x = line.x.saturating_add(1);
    // Same right margin as the member rows (`render_workspace_rows`), so the header ends with them.
    let width = line.right().saturating_sub(2).saturating_sub(x);
    let spans = crate::ui::resolved_token_spans(
        &row,
        (
            status_icon(status, config.indicators()),
            Style::default().fg(status_color(status, palette)),
        ),
        Style::default().fg(status_color(status, palette)),
        Style::default().fg(palette.text),
        Style::default().fg(palette.overlay0),
        Style::default().fg(palette.overlay1),
        palette,
        width as usize,
    );
    Paragraph::new(Line::from(spans)).render(Rect::new(x, line.y, width, 1), buffer);
    (line, group_collapse_key(group))
}

/// The worktree group a parent workspace collapses: only when a linked worktree of its
/// repository is listed under it. A workspace in a named group is listed under that group
/// instead (`workspace_entries`), so it never counts as a child here.
pub(in crate::client::shell) fn parent_group_key(
    snapshot: &ClientShellSnapshot,
    index: usize,
) -> Option<String> {
    let workspace = snapshot.workspaces.get(index)?;
    if workspace.group.is_some() {
        return None;
    }
    let worktree = workspace.worktree.as_ref()?;
    if worktree.is_linked_worktree {
        return None;
    }
    snapshot
        .workspaces
        .iter()
        .any(|candidate| {
            candidate.group.is_none()
                && candidate.worktree.as_ref().is_some_and(|candidate| {
                    candidate.key == worktree.key && candidate.is_linked_worktree
                })
        })
        .then(|| worktree.key.clone())
}

pub(in crate::client::shell) fn workspace_close_is_group(
    snapshot: &ClientShellSnapshot,
    workspace: &ClientShellWorkspace,
) -> bool {
    let Some(worktree) = workspace
        .worktree
        .as_ref()
        .filter(|worktree| !worktree.is_linked_worktree)
    else {
        return false;
    };
    let mut has_child = false;
    for member in &snapshot.workspaces {
        if member.workspace_id == workspace.workspace_id {
            continue;
        }
        if let Some(candidate) = member
            .worktree
            .as_ref()
            .filter(|candidate| candidate.key == worktree.key)
        {
            if !candidate.is_linked_worktree {
                return false;
            }
            has_child = true;
        }
    }
    has_child
}

pub(in crate::client::shell) fn render_parent_group_toggle(
    buffer: &mut Buffer,
    workspace_rect: Rect,
    snapshot: &ClientShellSnapshot,
    workspace_index: usize,
    collapsed_groups: &HashSet<String>,
    palette: &Palette,
) -> Option<(Rect, String)> {
    let key = parent_group_key(snapshot, workspace_index)?;
    let toggle = Rect::new(
        workspace_rect.right().saturating_sub(1),
        workspace_rect.y,
        1,
        1,
    );
    put_text(
        buffer,
        toggle.x,
        toggle.y,
        toggle.width,
        if collapsed_groups.contains(&key) {
            "▸"
        } else {
            "▾"
        },
        Style::default().fg(palette.accent),
    );
    Some((toggle, key))
}

pub(in crate::client::shell) fn displayed_workspace_status(
    snapshot: &ClientShellSnapshot,
    workspace: &ClientShellWorkspace,
    collapsed_groups: &HashSet<String>,
) -> crate::api::schema::AgentStatus {
    let Some(worktree) = workspace
        .worktree
        .as_ref()
        .filter(|worktree| !worktree.is_linked_worktree && workspace.group.is_none())
    else {
        return workspace.agent_status;
    };
    if !collapsed_groups.contains(&worktree.key) {
        return workspace.agent_status;
    }
    snapshot
        .workspaces
        .iter()
        .filter(|candidate| candidate.group.is_none())
        .filter(|candidate| {
            candidate.worktree.as_ref().is_some_and(|member| {
                member.key == worktree.key
                    && (member.is_linked_worktree
                        || candidate.workspace_id == workspace.workspace_id)
            })
        })
        .map(|candidate| candidate.agent_status)
        .max_by_key(|status| status_priority(*status))
        .unwrap_or(workspace.agent_status)
}

pub(in crate::client::shell) fn workspace_rows(
    workspace: &ClientShellWorkspace,
    status: crate::api::schema::AgentStatus,
    indented: bool,
    config: &SpacesSidebarConfig,
) -> Vec<Vec<crate::ui::ResolvedToken>> {
    let label = if indented && !workspace.custom_label {
        workspace
            .branch
            .as_deref()
            .and_then(|branch| branch.strip_prefix("worktree/").or(Some(branch)))
            .unwrap_or(&workspace.label)
    } else {
        &workspace.label
    };
    let token_values = workspace.tokens.iter().cloned().collect::<HashMap<_, _>>();
    crate::ui::sidebar_space_rows(
        config,
        crate::ui::SpaceTokenContext {
            workspace: label,
            branch: workspace.branch.as_deref(),
            state_text: status_text(status),
            ahead_behind: workspace.git_ahead_behind,
            tokens: &token_values,
            suppress_git_details: indented,
        },
    )
}

pub(in crate::client::shell) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Whether `dim_idle_after` applies: the workspace reports when it was last busy and that was
/// longer ago than the configured threshold. Focus and selection are checked by the caller.
pub(in crate::client::shell) fn workspace_idle_dimmed(
    workspace: &crate::protocol::ClientShellWorkspace,
    config: &crate::config::SpacesSidebarConfig,
    now_unix: u64,
) -> bool {
    let (Some(threshold), Some(idle_since)) = (config.dim_idle_after, workspace.idle_since) else {
        return false;
    };
    now_unix.saturating_sub(idle_since) >= threshold.as_secs()
}

/// How a workspace row is highlighted in the sidebar.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::client::shell) struct WorkspaceRowState {
    pub(in crate::client::shell) focused: bool,
    pub(in crate::client::shell) selected: bool,
    pub(in crate::client::shell) navigating: bool,
    pub(in crate::client::shell) dragged: bool,
}

pub(in crate::client::shell) fn render_workspace_rows(
    buffer: &mut Buffer,
    area: Rect,
    status: crate::api::schema::AgentStatus,
    indicators: super::StatusIndicators,
    entry: &WorkspaceEntry,
    member_indent: u16,
    rows: Vec<Vec<crate::ui::ResolvedToken>>,
    row_state: WorkspaceRowState,
    palette: &Palette,
) {
    let WorkspaceRowState {
        focused,
        selected,
        navigating,
        dragged,
    } = row_state;
    for (row_index, row) in rows.iter().enumerate() {
        let y = area.y + row_index as u16;
        if y >= area.bottom() {
            break;
        }
        let mut x = area.x;
        if entry.indented {
            let prefix = if row_index == 0 {
                if entry.last_child {
                    "   └─ "
                } else {
                    "   ├─ "
                }
            } else if entry.last_child {
                "        "
            } else {
                "   │    "
            };
            x = put_segment(
                buffer,
                x,
                y,
                area.right(),
                prefix,
                Style::default().fg(palette.overlay0),
            );
        } else if row_index == 0 {
            x = x.saturating_add(1);
        } else {
            x = x.saturating_add(3);
        }
        x = x.saturating_add(member_indent).min(area.right());
        let highlighted = focused || dragged;
        let workspace_style = Style::default()
            .fg(if highlighted {
                palette.text
            } else {
                palette.subtext0
            })
            .add_modifier(if highlighted {
                Modifier::BOLD
            } else {
                Modifier::empty()
            });
        let secondary_style = Style::default().fg(if focused {
            palette.mauve
        } else {
            palette.overlay0
        });
        let spans = crate::ui::resolved_token_spans(
            row,
            (
                status_icon(status, indicators),
                Style::default().fg(status_color(status, palette)),
            ),
            Style::default().fg(status_color(status, palette)),
            workspace_style,
            secondary_style,
            Style::default().fg(palette.overlay1),
            palette,
            area.right().saturating_sub(2).saturating_sub(x) as usize,
        );
        Paragraph::new(Line::from(spans)).render(
            Rect::new(x, y, area.right().saturating_sub(2).saturating_sub(x), 1),
            buffer,
        );
    }

    let background = if selected {
        Some(workspace_selection_background(palette))
    } else if dragged {
        Some(palette.surface1)
    } else if focused {
        Some(workspace_active_background(palette, navigating))
    } else {
        None
    };
    if let Some(background) = background {
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                buffer[(x, y)].set_bg(background);
            }
        }
    }
}
