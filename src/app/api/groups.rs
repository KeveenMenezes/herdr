use crate::api::schema::{
    GroupInfo, GroupReportMetadataParams, ResponseResult, WorkspaceSetGroupParams,
};
use crate::app::state::GroupMetadata;
use crate::app::App;
use crate::workspace::normalize_group_name;

use super::super::api_helpers::{
    normalize_metadata_source, normalize_metadata_tokens, normalize_metadata_ttl,
    MAX_METADATA_TOKEN_KEYS_PER_RESOURCE,
};
use super::responses::{encode_error, encode_success};

/// Most groups that may hold reported metadata at once.
pub(crate) const MAX_GROUPS_WITH_METADATA: usize = 64;

impl App {
    pub(super) fn handle_workspace_set_group(
        &mut self,
        id: String,
        params: WorkspaceSetGroupParams,
    ) -> String {
        let Some(index) = self.parse_workspace_id(&params.workspace_id) else {
            return super::workspaces::workspace_not_found(id, &params.workspace_id);
        };
        let group = match params
            .group
            .as_deref()
            .map(normalize_group_name)
            .transpose()
        {
            Ok(group) => group,
            Err(message) => return encode_error(id, "invalid_group", message),
        };
        let Some(workspace) = self.state.workspaces.get_mut(index) else {
            return super::workspaces::workspace_not_found(id, &params.workspace_id);
        };
        if workspace.group != group {
            workspace.group = group;
            self.state.mark_session_dirty();
            self.schedule_session_save();
            self.emit_workspace_token_updated(index);
        }
        encode_success(
            id,
            ResponseResult::WorkspaceInfo {
                workspace: self.workspace_info(index),
            },
        )
    }

    pub(super) fn handle_group_list(&mut self, id: String) -> String {
        encode_success(
            id,
            ResponseResult::GroupList {
                groups: self.group_list_info(),
            },
        )
    }

    /// Groups that have a member or reported metadata, sorted by name.
    pub(crate) fn group_list_info(&self) -> Vec<GroupInfo> {
        let mut groups: std::collections::BTreeMap<String, GroupInfo> = self
            .state
            .group_metadata
            .iter()
            .map(|(name, metadata)| {
                (
                    name.clone(),
                    GroupInfo {
                        group: name.clone(),
                        workspace_ids: Vec::new(),
                        tokens: metadata.tokens.values(),
                    },
                )
            })
            .collect();
        for (index, workspace) in self.state.workspaces.iter().enumerate() {
            let Some(name) = workspace.group.as_ref() else {
                continue;
            };
            groups
                .entry(name.clone())
                .or_insert_with(|| GroupInfo {
                    group: name.clone(),
                    workspace_ids: Vec::new(),
                    tokens: Default::default(),
                })
                .workspace_ids
                .push(self.public_workspace_id(index));
        }
        groups.into_values().collect()
    }

    pub(super) fn handle_group_report_metadata(
        &mut self,
        id: String,
        params: GroupReportMetadataParams,
    ) -> String {
        let group = match normalize_group_name(&params.group) {
            Ok(group) => group,
            Err(message) => return encode_error(id, "invalid_group", message),
        };
        let source = match normalize_metadata_source(params.source) {
            Ok(source) => source,
            Err(message) => return encode_error(id, "invalid_metadata_source", message),
        };
        let ttl = match normalize_metadata_ttl(params.ttl_ms) {
            Ok(ttl) => ttl,
            Err(message) => return encode_error(id, "invalid_metadata_ttl", message),
        };
        let tokens = match normalize_metadata_tokens(params.tokens) {
            Ok(tokens) => tokens,
            Err(message) => return encode_error(id, "invalid_metadata_token", message),
        };
        if !self.state.group_metadata.contains_key(&group)
            && self.state.group_metadata.len() >= MAX_GROUPS_WITH_METADATA
        {
            self.state.forget_memberless_group_metadata();
        }
        if !self.state.group_metadata.contains_key(&group)
            && self.state.group_metadata.len() >= MAX_GROUPS_WITH_METADATA
        {
            return encode_error(
                id,
                "group_metadata_limit",
                format!("metadata may be kept for at most {MAX_GROUPS_WITH_METADATA} groups"),
            );
        }
        let metadata = self.state.group_metadata.entry(group.clone()).or_default();
        if !crate::metadata_tokens::sequence_is_fresh(&metadata.sequences, &source, params.seq) {
            return encode_success(id, ResponseResult::Ok {});
        }
        if metadata.tokens.key_count_after_patch(&tokens) > MAX_METADATA_TOKEN_KEYS_PER_RESOURCE {
            self.forget_empty_group_metadata(&group);
            return encode_error(
                id,
                "metadata_token_limit",
                format!(
                    "group metadata may contain at most {MAX_METADATA_TOKEN_KEYS_PER_RESOURCE} tokens"
                ),
            );
        }
        match crate::metadata_tokens::accept_sequence(&mut metadata.sequences, &source, params.seq)
        {
            Ok(true) => {}
            Ok(false) => return encode_success(id, ResponseResult::Ok {}),
            Err(()) => {
                self.forget_empty_group_metadata(&group);
                return encode_error(
                    id,
                    "metadata_sequence_source_limit",
                    format!(
                        "group metadata may track at most {} sequenced sources",
                        crate::metadata_tokens::MAX_SEQUENCE_SOURCES
                    ),
                );
            }
        }
        let changed = metadata
            .tokens
            .patch(tokens, ttl, std::time::Instant::now());
        self.forget_empty_group_metadata(&group);
        if changed {
            self.sync_agent_metadata_deadline();
        }
        encode_success(id, ResponseResult::Ok {})
    }

    fn forget_empty_group_metadata(&mut self, group: &str) {
        let empty = self
            .state
            .group_metadata
            .get(group)
            .is_some_and(|metadata: &GroupMetadata| {
                metadata.tokens.values().is_empty() && metadata.sequences.is_empty()
            });
        if empty {
            self.state.group_metadata.remove(group);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::schema::{ErrorResponse, Method, Request, SuccessResponse};
    use crate::config::Config;
    use crate::workspace::{Workspace, MAX_GROUP_NAME_CHARS};

    fn test_app() -> App {
        let (_api_tx, api_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App::new(
            &Config::default(),
            crate::app::AppPolicy::TEST,
            None,
            api_rx,
            crate::api::EventHub::default(),
        );
        app.state.workspaces = vec![Workspace::test_new("one"), Workspace::test_new("two")];
        app
    }

    fn set_group(app: &mut App, index: usize, group: Option<&str>) -> String {
        let workspace_id = app.public_workspace_id(index);
        app.handle_api_request(Request {
            id: "req".into(),
            method: Method::WorkspaceSetGroup(WorkspaceSetGroupParams {
                workspace_id,
                group: group.map(str::to_string),
            }),
        })
    }

    fn report(app: &mut App, group: &str, tokens: &[(&str, Option<&str>)]) -> String {
        report_with(app, group, tokens, None, None)
    }

    fn report_with(
        app: &mut App,
        group: &str,
        tokens: &[(&str, Option<&str>)],
        seq: Option<u64>,
        ttl_ms: Option<u64>,
    ) -> String {
        app.handle_api_request(Request {
            id: "req".into(),
            method: Method::GroupReportMetadata(GroupReportMetadataParams {
                group: group.into(),
                source: "task".into(),
                tokens: tokens
                    .iter()
                    .map(|(key, value)| ((*key).to_string(), value.map(str::to_string)))
                    .collect(),
                seq,
                ttl_ms,
            }),
        })
    }

    fn error_code(response: &str) -> String {
        let error: ErrorResponse = serde_json::from_str(response).unwrap();
        error.error.code
    }

    #[test]
    fn group_names_are_trimmed_and_validated() {
        assert_eq!(normalize_group_name("  env  ").unwrap(), "env");
        assert!(normalize_group_name("   ").is_err());
        assert!(normalize_group_name("a\nb").is_err());
        assert!(normalize_group_name(&"x".repeat(MAX_GROUP_NAME_CHARS)).is_ok());
        assert!(normalize_group_name(&"x".repeat(MAX_GROUP_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn set_group_assigns_clears_and_reports_the_group() {
        let mut app = test_app();

        let response = set_group(&mut app, 0, Some(" env "));
        let success: SuccessResponse = serde_json::from_str(&response).unwrap();
        let ResponseResult::WorkspaceInfo { workspace } = success.result else {
            panic!("expected workspace info");
        };
        assert_eq!(workspace.group.as_deref(), Some("env"));
        assert_eq!(app.state.workspaces[0].group.as_deref(), Some("env"));
        assert!(app.workspace_info(1).group.is_none());

        set_group(&mut app, 0, None);
        assert!(app.state.workspaces[0].group.is_none());
        assert!(app.workspace_info(0).group.is_none());

        assert_eq!(
            error_code(&set_group(&mut app, 0, Some(""))),
            "invalid_group"
        );
    }

    #[test]
    fn set_group_rejects_unknown_workspace() {
        let mut app = test_app();
        let response = app.handle_api_request(Request {
            id: "req".into(),
            method: Method::WorkspaceSetGroup(WorkspaceSetGroupParams {
                workspace_id: "w99".into(),
                group: Some("env".into()),
            }),
        });
        assert_eq!(error_code(&response), "workspace_not_found");
    }

    #[test]
    fn group_metadata_is_kept_without_members_and_listed_with_members() {
        let mut app = test_app();
        report(
            &mut app,
            "env",
            &[("wip", Some("2/3")), ("wip_over", Some("!"))],
        );
        report(&mut app, "env", &[("wip_over", None)]);
        set_group(&mut app, 1, Some("env"));
        set_group(&mut app, 0, Some("alpha"));

        let groups = app.group_list_info();
        assert_eq!(
            groups.iter().map(|g| g.group.as_str()).collect::<Vec<_>>(),
            ["alpha", "env"]
        );
        assert_eq!(groups[1].workspace_ids, vec![app.public_workspace_id(1)]);
        assert_eq!(
            groups[1].tokens,
            std::collections::HashMap::from([("wip".to_string(), "2/3".to_string())])
        );
        assert!(groups[0].tokens.is_empty());
    }

    #[test]
    fn clearing_every_group_token_forgets_the_group() {
        let mut app = test_app();
        report(&mut app, "env", &[("wip", Some("1/3"))]);
        report(&mut app, "env", &[("wip", None)]);
        assert!(app.state.group_metadata.is_empty());
        assert!(app.group_list_info().is_empty());
    }

    #[test]
    fn group_limit_forgets_groups_without_members_first() {
        let mut app = test_app();
        set_group(&mut app, 0, Some("g0"));
        for index in 0..MAX_GROUPS_WITH_METADATA {
            report(&mut app, &format!("g{index}"), &[("wip", Some("1"))]);
        }

        let _: SuccessResponse =
            serde_json::from_str(&report(&mut app, "new-epic", &[("wip", Some("0/3"))])).unwrap();

        assert_eq!(
            app.state.group_metadata.keys().collect::<Vec<_>>(),
            ["g0", "new-epic"]
        );
    }

    #[test]
    fn expiry_forgets_sequence_state_of_memberless_groups() {
        let mut app = test_app();
        set_group(&mut app, 0, Some("kept"));
        report_with(&mut app, "kept", &[("wip", None)], Some(1), None);
        report_with(&mut app, "gone", &[("wip", None)], Some(1), None);
        assert_eq!(app.state.group_metadata.len(), 2);

        app.state
            .expire_group_metadata_tokens(std::time::Instant::now());

        assert_eq!(
            app.state.group_metadata.keys().collect::<Vec<_>>(),
            ["kept"]
        );
    }

    #[test]
    fn group_metadata_honors_sequences() {
        let mut app = test_app();
        report_with(&mut app, "env", &[("wip", Some("2/3"))], Some(5), None);
        report_with(&mut app, "env", &[("wip", Some("1/3"))], Some(4), None);
        assert_eq!(
            app.group_list_info()[0]
                .tokens
                .get("wip")
                .map(String::as_str),
            Some("2/3")
        );
    }

    #[test]
    fn group_metadata_limits_group_count_and_token_keys() {
        let mut app = test_app();
        for index in 0..MAX_GROUPS_WITH_METADATA {
            report(&mut app, &format!("g{index}"), &[("wip", Some("1"))]);
            app.state
                .workspaces
                .push(crate::workspace::Workspace::test_new(&format!("w{index}")));
            let last = app.state.workspaces.len() - 1;
            app.state.workspaces[last].group = Some(format!("g{index}"));
        }
        assert_eq!(
            error_code(&report(&mut app, "one-too-many", &[("wip", Some("1"))])),
            "group_metadata_limit"
        );
        assert!(!app.state.group_metadata.contains_key("one-too-many"));

        let mut app = test_app();
        let keys: Vec<String> = (0..=MAX_METADATA_TOKEN_KEYS_PER_RESOURCE)
            .map(|index| format!("k{index}"))
            .collect();
        let (last, first) = keys.split_last().unwrap();
        for chunk in first.chunks(8) {
            let tokens: Vec<(&str, Option<&str>)> =
                chunk.iter().map(|key| (key.as_str(), Some("v"))).collect();
            let _: SuccessResponse =
                serde_json::from_str(&report(&mut app, "env", &tokens)).unwrap();
        }
        assert_eq!(
            error_code(&report(&mut app, "env", &[(last.as_str(), Some("v"))])),
            "metadata_token_limit"
        );
        assert_eq!(
            app.group_list_info()[0].tokens.len(),
            MAX_METADATA_TOKEN_KEYS_PER_RESOURCE
        );
    }

    #[test]
    fn group_token_ttl_expires_through_runtime() {
        let mut app = test_app();
        report_with(&mut app, "env", &[("wip", Some("1/3"))], None, Some(1));
        let deadline = app.agent_metadata_deadline.expect("group token deadline");

        app.expire_metadata_at(deadline, deadline);

        assert!(app.state.group_metadata.is_empty());
        assert!(app.agent_metadata_deadline.is_none());
    }
}
