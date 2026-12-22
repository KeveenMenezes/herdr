use super::*;

/// A client-only preview. Snapshot identity prevents Enter from using a reused workspace ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WorkspaceNavigationTarget {
    pub(super) endpoint_id: ClientEndpointId,
    pub(super) workspace_id: String,
    boot_id: String,
    generation: Option<u64>,
}

/// Display-only continuity while a direct focus request awaits its authoritative snapshot.
pub(super) struct PendingWorkspaceHighlight {
    pub(super) target: WorkspaceNavigationTarget,
    pub(super) request_id: String,
    expires_at: std::time::Instant,
}

/// The group of the row selected in the picker.
struct SelectedGroup {
    endpoint_id: ClientEndpointId,
    key: String,
    header: bool,
    collapsed: bool,
    hides_selected: bool,
}

impl WorkspaceNavigationTarget {
    pub(super) fn matches(&self, endpoint_id: &ClientEndpointId, workspace_id: &str) -> bool {
        &self.endpoint_id == endpoint_id && self.workspace_id == workspace_id
    }
}

impl ClientShellState {
    pub(crate) fn tick_workspace_highlight(&mut self, now: std::time::Instant) -> bool {
        if self
            .pending_workspace_highlight
            .as_ref()
            .is_some_and(|pending| now >= pending.expires_at)
        {
            self.pending_workspace_highlight = None;
            return true;
        }
        false
    }

    pub(super) fn reconcile_pending_workspace_highlight(&mut self) {
        if self
            .pending_workspace_highlight
            .as_ref()
            .is_some_and(|pending| {
                pending.target.endpoint_id != self.active_endpoint_id
                    || !self.navigation_target_valid(&pending.target)
                    || self.snapshot.as_deref().is_some_and(|snapshot| {
                        snapshot.focused_workspace_id.as_deref()
                            == Some(pending.target.workspace_id.as_str())
                    })
            })
        {
            self.pending_workspace_highlight = None;
        }
    }

    pub(super) fn navigation_target(
        &self,
        endpoint_id: &ClientEndpointId,
        workspace_id: &str,
    ) -> Option<WorkspaceNavigationTarget> {
        let endpoint = self
            .endpoints
            .iter()
            .find(|entry| &entry.endpoint_id == endpoint_id)?;
        let snapshot = endpoint.snapshot.as_deref()?;
        Some(WorkspaceNavigationTarget {
            endpoint_id: endpoint_id.clone(),
            workspace_id: workspace_id.to_owned(),
            boot_id: snapshot.boot_id.clone(),
            generation: endpoint.snapshot_generation,
        })
    }

    pub(super) fn focused_navigation_target(&self) -> Option<WorkspaceNavigationTarget> {
        let workspace_id = self.snapshot.as_deref()?.focused_workspace_id.as_deref()?;
        self.navigation_target(&self.active_endpoint_id, workspace_id)
    }

    pub(super) fn navigation_target_valid(&self, target: &WorkspaceNavigationTarget) -> bool {
        self.endpoints.iter().any(|endpoint| {
            endpoint.endpoint_id == target.endpoint_id
                && endpoint.status == ClientEndpointStatus::Online
                && endpoint.snapshot_generation == target.generation
                && endpoint.snapshot.as_deref().is_some_and(|snapshot| {
                    snapshot.boot_id == target.boot_id
                        && snapshot
                            .workspaces
                            .iter()
                            .any(|workspace| workspace.workspace_id == target.workspace_id)
                })
        })
    }

    pub(super) fn workspace_preview_action_blocked(&self) -> bool {
        self.navigate_workspace_id.as_ref().is_some_and(|target| {
            target.endpoint_id != self.active_endpoint_id || !self.navigation_target_valid(target)
        })
    }

    /// Enter on a collapsed group's header opens the group and keeps navigating; the next
    /// Enter goes to the selected member.
    pub(super) fn open_selected_collapsed_group(&mut self, outcome: &mut ClientShellInput) -> bool {
        let Some(target) = self.navigate_workspace_id.clone() else {
            return false;
        };
        let Some(snapshot) = self.endpoint_snapshot(&target.endpoint_id) else {
            return false;
        };
        let collapsed = self.effective_collapsed_groups(&target.endpoint_id);
        let Some(group) = render::workspace_entries(snapshot, &collapsed)
            .into_iter()
            .find(|entry| {
                entry.group_collapsed
                    && snapshot
                        .workspaces
                        .get(entry.index)
                        .is_some_and(|workspace| workspace.workspace_id == target.workspace_id)
            })
            .and_then(|entry| entry.group)
        else {
            return false;
        };
        self.toggle_collapsed_group(
            &target.endpoint_id,
            render::sidebar::group_collapse_key(&group),
        );
        self.persist_chrome_preferences(outcome);
        outcome.repaint = true;
        true
    }

    /// `ui.sidebar_reveal_on_picker`: the workspace picker expands a collapsed sidebar so it walks
    /// the full list (groups, focus mode) instead of the rail. Not persisted, not a manual choice.
    pub(super) fn reveal_sidebar_for_picker(&mut self, outcome: &mut ClientShellInput) {
        if !self.config.sidebar_reveal_on_picker
            || !self.sidebar_collapsed
            || self.mobile_layout_active()
        {
            return;
        }
        self.sidebar_collapsed = false;
        self.picker_revealed_sidebar = true;
        self.invalidate_pane_surface();
        outcome.resize = true;
    }

    /// Collapses the sidebar the picker expanded once the picker is over: out of Navigate, with no
    /// dialog opened from it still showing (a cancelled close or rename returns to the picker).
    /// Returns whether the layout changed; the caller invalidates the surface or sends the resize.
    pub(super) fn settle_picker_sidebar_reveal(&mut self) -> bool {
        if !self.picker_revealed_sidebar
            || self.mode == ClientShellMode::Navigate
            || self.overlay.is_some()
        {
            return false;
        }
        self.picker_revealed_sidebar = false;
        self.sidebar_collapsed = true;
        self.reveal_navigation_workspace = true;
        true
    }

    /// The rows the picker walks for one endpoint, as the current layout lists them.
    fn picker_entries(
        &self,
        endpoint_id: &ClientEndpointId,
        snapshot: &ClientShellSnapshot,
    ) -> Vec<WorkspaceEntry> {
        let mobile = self.mobile_layout_active();
        let surface_available = self.snapshot.is_some() && self.pane_surface.is_some();
        if self.sidebar_focus && !mobile {
            render::sidebar_workspace_entries(snapshot, &HashSet::new(), true)
        } else if self.sidebar_collapsed && !mobile && surface_available {
            (0..snapshot.workspaces.len())
                .map(|index| WorkspaceEntry {
                    index,
                    ..WorkspaceEntry::default()
                })
                .collect()
        } else if mobile && surface_available {
            render::workspace_entries(snapshot, &HashSet::new())
        } else {
            render::workspace_entries(snapshot, &self.effective_collapsed_groups(endpoint_id))
        }
    }

    fn navigate_targets(&self) -> Vec<WorkspaceNavigationTarget> {
        let mut targets = Vec::new();
        for endpoint in &self.endpoints {
            if endpoint.status != ClientEndpointStatus::Online {
                continue;
            }
            let Some(snapshot) = endpoint.snapshot.as_deref() else {
                continue;
            };
            for entry in self.picker_entries(&endpoint.endpoint_id, snapshot) {
                targets.push(WorkspaceNavigationTarget {
                    endpoint_id: endpoint.endpoint_id.clone(),
                    workspace_id: snapshot.workspaces[entry.index].workspace_id.clone(),
                    boot_id: snapshot.boot_id.clone(),
                    generation: endpoint.snapshot_generation,
                });
            }
        }
        targets
    }

    fn select_navigate_target(&mut self, target: WorkspaceNavigationTarget) {
        let mobile = self.mobile_layout_active();
        self.collapsed_endpoints.remove(&target.endpoint_id);
        if self.endpoints.len() == 1 && !mobile {
            self.reveal_workspace(&target.workspace_id);
        }
        self.navigate_workspace_id = Some(target);
        self.reveal_mobile_workspace = mobile;
        self.reveal_navigation_workspace =
            !mobile || self.snapshot.is_none() || self.pane_surface.is_none();
    }

    pub(super) fn move_navigate_workspace(&mut self, delta: isize) {
        let mobile = self.mobile_layout_active();
        let mut targets = self.navigate_targets();
        if targets.is_empty() {
            return;
        }
        let current = self
            .navigate_workspace_id
            .as_ref()
            .and_then(|selected| targets.iter().position(|target| target == selected));
        let next = match current {
            Some(current) if mobile => {
                (current as isize + delta).clamp(0, targets.len() as isize - 1) as usize
            }
            Some(current) => (current as isize + delta).rem_euclid(targets.len() as isize) as usize,
            None if delta < 0 => targets.len() - 1,
            None => 0,
        };
        let target = targets.swap_remove(next);
        self.select_navigate_target(target);
    }

    pub(super) fn select_navigate_edge(&mut self, last: bool) {
        let mut targets = self.navigate_targets().into_iter();
        let target = if last { targets.last() } else { targets.next() };
        if let Some(target) = target {
            self.select_navigate_target(target);
        }
    }

    /// The group the selected row belongs to. None where the layout lists workspaces without
    /// collapsible groups (focus mode, the narrow sidebar, mobile).
    fn selected_group(&self) -> Option<SelectedGroup> {
        let surface_available = self.snapshot.is_some() && self.pane_surface.is_some();
        if self.sidebar_focus
            || self.mobile_layout_active()
            || (self.sidebar_collapsed && surface_available)
        {
            return None;
        }
        let target = self.navigate_workspace_id.as_ref()?;
        let snapshot = self.endpoint_snapshot(&target.endpoint_id)?;
        let entry = self
            .picker_entries(&target.endpoint_id, snapshot)
            .into_iter()
            .find(|entry| snapshot.workspaces[entry.index].workspace_id == target.workspace_id)?;
        let (key, header) = if let Some(group) = entry.group.as_deref() {
            (
                render::sidebar::group_collapse_key(group),
                entry.group_header,
            )
        } else if let Some(key) = render::sidebar::parent_group_key(snapshot, entry.index) {
            (key, true)
        } else if entry.indented {
            let worktree = snapshot.workspaces[entry.index].worktree.as_ref()?;
            (worktree.key.clone(), false)
        } else {
            return None;
        };
        Some(SelectedGroup {
            endpoint_id: target.endpoint_id.clone(),
            collapsed: self
                .effective_collapsed_groups(&target.endpoint_id)
                .contains(&key),
            key,
            header,
            hides_selected: entry.group_collapsed,
        })
    }

    /// The selected row is a collapsed group standing in for its hidden first member.
    pub(super) fn selected_workspace_is_hidden(&self) -> bool {
        self.selected_group()
            .is_some_and(|group| group.hides_selected)
    }

    /// Opens the collapsed group whose header is selected. Returns false when there is none.
    pub(super) fn expand_selected_group(&mut self, outcome: &mut ClientShellInput) -> bool {
        let Some(group) = self
            .selected_group()
            .filter(|group| group.header && group.collapsed)
        else {
            return false;
        };
        self.toggle_collapsed_group(&group.endpoint_id, group.key);
        self.persist_chrome_preferences(outcome);
        true
    }

    /// Collapses the selected row's group and selects its header.
    pub(super) fn collapse_selected_group(&mut self, outcome: &mut ClientShellInput) {
        let Some(group) = self.selected_group().filter(|group| !group.collapsed) else {
            return;
        };
        self.toggle_collapsed_group(&group.endpoint_id, group.key.clone());
        self.persist_chrome_preferences(outcome);
        let header = self
            .endpoint_snapshot(&group.endpoint_id)
            .and_then(|snapshot| {
                self.picker_entries(&group.endpoint_id, snapshot)
                    .into_iter()
                    .find(|entry| match entry.group.as_deref() {
                        Some(name) => render::sidebar::group_collapse_key(name) == group.key,
                        None => {
                            render::sidebar::parent_group_key(snapshot, entry.index).as_ref()
                                == Some(&group.key)
                        }
                    })
                    .map(|entry| snapshot.workspaces[entry.index].workspace_id.clone())
            })
            .and_then(|workspace_id| self.navigation_target(&group.endpoint_id, &workspace_id));
        if let Some(header) = header {
            self.select_navigate_target(header);
        }
    }

    /// Closing the workspace selected in the picker moves the selection to the next one that
    /// stays, or the previous one at the end of the list.
    pub(super) fn select_neighbor_of_closing_workspace(
        &mut self,
        workspace_id: &str,
        close_group: bool,
    ) {
        if self.mode != ClientShellMode::Navigate {
            return;
        }
        let Some(selected) = self
            .navigate_workspace_id
            .as_ref()
            .filter(|target| target.endpoint_id == self.active_endpoint_id)
        else {
            return;
        };
        let Some(snapshot) = self.snapshot.as_deref() else {
            return;
        };
        let group_key = snapshot
            .workspaces
            .iter()
            .find(|workspace| close_group && workspace.workspace_id == workspace_id)
            .and_then(|workspace| workspace.worktree.as_ref())
            .map(|worktree| worktree.key.as_str());
        let closing = |id: &str| {
            id == workspace_id
                || group_key.is_some_and(|key| {
                    snapshot.workspaces.iter().any(|workspace| {
                        workspace.workspace_id == id
                            && workspace
                                .worktree
                                .as_ref()
                                .is_some_and(|worktree| worktree.key == key)
                    })
                })
        };
        if !closing(&selected.workspace_id) {
            return;
        }
        let targets = self.navigate_targets();
        let position = targets
            .iter()
            .position(|target| target == selected)
            .unwrap_or(0);
        let neighbor = targets[position..]
            .iter()
            .chain(targets[..position].iter().rev())
            .find(|target| {
                target.endpoint_id == selected.endpoint_id && !closing(&target.workspace_id)
            })
            .cloned();
        match neighbor {
            Some(target) => self.select_navigate_target(target),
            None => self.navigate_workspace_id = None,
        }
    }

    pub(super) fn accept_navigate_workspace(&mut self, outcome: &mut ClientShellInput) {
        let Some(target) = self.navigate_workspace_id.clone() else {
            self.mode = self.copy_or_terminal_mode();
            outcome.repaint = true;
            return;
        };
        if !self.navigation_target_valid(&target) {
            self.receive_endpoint_unavailable(
                "Workspace is no longer available; select a connected workspace".into(),
            );
            outcome.repaint = true;
            return;
        }
        let action_index = outcome.actions.len();
        if self.focus_or_activate(
            target.endpoint_id.clone(),
            ClientEndpointFocusTarget::Workspace(target.workspace_id.clone()),
            outcome,
        ) {
            // Endpoint handoffs already retain their coherent source frame in the runtime.
            // Only retain a highlight if a focus request was actually enqueued.
            if let Some(ClientShellAction::Endpoint { request, .. }) =
                outcome.actions.get(action_index)
            {
                self.pending_workspace_highlight = Some(PendingWorkspaceHighlight {
                    target,
                    request_id: request.id.clone(),
                    // A later focus can be coalesced with this one before a snapshot is sent.
                    expires_at: std::time::Instant::now() + std::time::Duration::from_secs(1),
                });
                self.reconcile_pending_workspace_highlight();
            }
            self.mode = ClientShellMode::Terminal;
            self.navigate_workspace_id = None;
        }
        outcome.repaint = true;
    }
}
