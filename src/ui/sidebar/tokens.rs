use crate::config::{
    AgentSidebarToken, AgentsSidebarConfig, GroupSidebarToken, GroupsSidebarConfig,
    SidebarTokenStyle, SpaceSidebarToken, SpacesSidebarConfig,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedToken {
    pub kind: ResolvedTokenKind,
    pub style: SidebarTokenStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResolvedTokenKind {
    StateIcon,
    StateText(String),
    Machine(String),
    Workspace(String),
    Tab(String),
    Pane(String),
    Agent(String),
    TerminalTitle(String),
    Branch(String),
    GitStatus {
        ahead: usize,
        behind: usize,
    },
    /// Takes the width the rest of the line leaves, drawn with this character.
    Fill(char),
    /// A configured glyph drawn instead of the token's value (styled by the value's rules).
    Glyph(String),
    Custom(String),
}

impl ResolvedTokenKind {
    fn text_value(&self) -> Option<&str> {
        match self {
            Self::StateText(value)
            | Self::Machine(value)
            | Self::Workspace(value)
            | Self::Tab(value)
            | Self::Pane(value)
            | Self::Agent(value)
            | Self::TerminalTitle(value)
            | Self::Branch(value)
            | Self::Custom(value) => Some(value),
            Self::StateIcon | Self::GitStatus { .. } | Self::Fill(_) | Self::Glyph(_) => None,
        }
    }
}

impl ResolvedToken {
    fn new(kind: ResolvedTokenKind, style: SidebarTokenStyle) -> Self {
        Self { kind, style }
    }

    #[cfg(test)]
    pub(super) fn unstyled(kind: ResolvedTokenKind) -> Self {
        Self::new(kind, SidebarTokenStyle::default())
    }
}

pub(crate) struct AgentTokenContext<'a> {
    pub(crate) machine: Option<&'a str>,
    pub(crate) workspace: &'a str,
    pub(crate) tab: Option<&'a str>,
    pub(crate) pane: Option<&'a str>,
    pub(crate) agent_label: Option<&'a str>,
    pub(crate) terminal_title: Option<&'a str>,
    pub(crate) terminal_title_stripped: Option<&'a str>,
    pub(crate) canonical_agent: Option<crate::detect::Agent>,
    pub(crate) tokens: &'a std::collections::HashMap<String, String>,
}

pub(crate) fn agent_rows(
    config: &AgentsSidebarConfig,
    context: AgentTokenContext<'_>,
    state_text: &str,
) -> Vec<Vec<ResolvedToken>> {
    config
        .rows_for_agent(context.canonical_agent)
        .iter()
        .filter_map(|row| {
            let resolved = row
                .iter()
                .filter_map(|configured| {
                    let (token, style) = configured.parts();
                    let kind = match token {
                        AgentSidebarToken::StateIcon => Some(ResolvedTokenKind::StateIcon),
                        AgentSidebarToken::StateText => {
                            Some(ResolvedTokenKind::StateText(state_text.to_string()))
                        }
                        AgentSidebarToken::Machine => context
                            .machine
                            .map(|value| ResolvedTokenKind::Machine(value.to_string())),
                        AgentSidebarToken::Workspace => {
                            Some(ResolvedTokenKind::Workspace(context.workspace.to_string()))
                        }
                        AgentSidebarToken::Tab => context
                            .tab
                            .map(|value| ResolvedTokenKind::Tab(value.to_string())),
                        AgentSidebarToken::Pane => context
                            .pane
                            .map(|value| ResolvedTokenKind::Pane(value.to_string())),
                        AgentSidebarToken::Agent => context
                            .agent_label
                            .map(|value| ResolvedTokenKind::Agent(value.to_string())),
                        AgentSidebarToken::TerminalTitle => context
                            .terminal_title
                            .map(|value| ResolvedTokenKind::TerminalTitle(value.to_string())),
                        AgentSidebarToken::TerminalTitleStripped => context
                            .terminal_title_stripped
                            .map(|value| ResolvedTokenKind::TerminalTitle(value.to_string())),
                        AgentSidebarToken::Fill(ch) => Some(ResolvedTokenKind::Fill(*ch)),
                        AgentSidebarToken::Custom(name) => context
                            .tokens
                            .get(name)
                            .cloned()
                            .map(ResolvedTokenKind::Custom),
                        AgentSidebarToken::Styled { .. } => None,
                    }?;
                    let display = configured.display();
                    if display.hide_empty && kind.text_value() == Some("") {
                        return None;
                    }
                    let style = kind
                        .text_value()
                        .map_or(Some(style), |value| configured.style_for_value(value))?;
                    let kind = display.glyph.clone().map_or(kind, ResolvedTokenKind::Glyph);
                    Some(ResolvedToken::new(kind, style))
                })
                .collect::<Vec<_>>();
            // A row of only fill items has nothing to show: it disappears like an empty row.
            resolved
                .iter()
                .any(|token| !matches!(token.kind, ResolvedTokenKind::Fill(_)))
                .then_some(resolved)
        })
        .collect()
}

pub(crate) struct SpaceTokenContext<'a> {
    pub(crate) workspace: &'a str,
    pub(crate) branch: Option<&'a str>,
    pub(crate) state_text: &'a str,
    pub(crate) ahead_behind: Option<(usize, usize)>,
    pub(crate) tokens: &'a std::collections::HashMap<String, String>,
    pub(crate) suppress_git_details: bool,
}

pub(crate) fn space_rows(
    config: &SpacesSidebarConfig,
    context: SpaceTokenContext<'_>,
) -> Vec<Vec<ResolvedToken>> {
    config
        .rows
        .iter()
        .filter_map(|row| {
            let resolved = row
                .iter()
                .filter_map(|configured| {
                    let (token, style) = configured.parts();
                    let kind = match token {
                        SpaceSidebarToken::StateIcon => Some(ResolvedTokenKind::StateIcon),
                        SpaceSidebarToken::StateText => {
                            Some(ResolvedTokenKind::StateText(context.state_text.to_string()))
                        }
                        SpaceSidebarToken::Workspace => {
                            Some(ResolvedTokenKind::Workspace(context.workspace.to_string()))
                        }
                        SpaceSidebarToken::Branch if !context.suppress_git_details => context
                            .branch
                            .map(|branch| ResolvedTokenKind::Branch(branch.to_string())),
                        SpaceSidebarToken::Branch => None,
                        SpaceSidebarToken::GitStatus if !context.suppress_git_details => context
                            .ahead_behind
                            .filter(|(ahead, behind)| *ahead > 0 || *behind > 0)
                            .map(|(ahead, behind)| ResolvedTokenKind::GitStatus { ahead, behind }),
                        SpaceSidebarToken::GitStatus => None,
                        SpaceSidebarToken::Fill(ch) => Some(ResolvedTokenKind::Fill(*ch)),
                        SpaceSidebarToken::Custom(name) => context
                            .tokens
                            .get(name)
                            .cloned()
                            .map(ResolvedTokenKind::Custom),
                        SpaceSidebarToken::Styled { .. } => None,
                    }?;
                    let display = configured.display();
                    if display.hide_empty && kind.text_value() == Some("") {
                        return None;
                    }
                    let style = kind
                        .text_value()
                        .map_or(Some(style), |value| configured.style_for_value(value))?;
                    let kind = display.glyph.clone().map_or(kind, ResolvedTokenKind::Glyph);
                    Some(ResolvedToken::new(kind, style))
                })
                .collect::<Vec<_>>();
            // A row of only fill items has nothing to show: it disappears like an empty row.
            resolved
                .iter()
                .any(|token| !matches!(token.kind, ResolvedTokenKind::Fill(_)))
                .then_some(resolved)
        })
        .collect()
}

/// Resolves the `[ui.sidebar.groups] header` line. The group name resolves as a workspace-like
/// label so the renderer styles it with the header style; `$name` reads the group's tokens.
pub(crate) fn group_header_row(
    config: &GroupsSidebarConfig,
    group: &str,
    tokens: &std::collections::HashMap<String, String>,
) -> Vec<ResolvedToken> {
    config
        .header
        .iter()
        .filter_map(|configured| {
            let (token, style) = configured.parts();
            let kind = match token {
                GroupSidebarToken::StateIcon => Some(ResolvedTokenKind::StateIcon),
                GroupSidebarToken::Group => Some(ResolvedTokenKind::Workspace(group.to_string())),
                GroupSidebarToken::Fill(ch) => Some(ResolvedTokenKind::Fill(*ch)),
                GroupSidebarToken::Custom(name) => tokens
                    .get(name)
                    .filter(|value| !value.is_empty())
                    .cloned()
                    .map(ResolvedTokenKind::Custom),
                GroupSidebarToken::Styled { .. } => None,
            }?;
            let style = kind
                .text_value()
                .map_or(Some(style), |value| configured.style_for_value(value))?;
            let kind = configured
                .display()
                .glyph
                .clone()
                .map_or(kind, ResolvedTokenKind::Glyph);
            Some(ResolvedToken::new(kind, style))
        })
        .collect()
}

pub(crate) fn separator(previous: &ResolvedToken, current: &ResolvedToken) -> &'static str {
    if matches!(previous.kind, ResolvedTokenKind::Fill(_))
        || matches!(current.kind, ResolvedTokenKind::Fill(_))
    {
        ""
    } else if matches!(previous.kind, ResolvedTokenKind::Glyph(_)) {
        // A glyph carries its own spacing, e.g. "▮ ".
        ""
    } else if matches!(previous.kind, ResolvedTokenKind::StateIcon)
        || matches!(current.kind, ResolvedTokenKind::GitStatus { .. })
    {
        " "
    } else {
        " · "
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AgentSidebarToken, SpaceSidebarToken};

    struct Entry {
        workspace: String,
        tab: Option<String>,
        pane: Option<String>,
        agent_label: Option<String>,
        terminal_title: Option<String>,
        terminal_title_stripped: Option<String>,
        canonical_agent: Option<crate::detect::Agent>,
        tokens: std::collections::HashMap<String, String>,
    }

    fn entry() -> Entry {
        Entry {
            workspace: "repo".into(),
            tab: None,
            pane: None,
            agent_label: Some("pi".into()),
            terminal_title: None,
            terminal_title_stripped: None,
            canonical_agent: Some(crate::detect::Agent::Pi),
            tokens: std::collections::HashMap::new(),
        }
    }

    fn context(entry: &Entry) -> AgentTokenContext<'_> {
        AgentTokenContext {
            machine: None,
            workspace: &entry.workspace,
            tab: entry.tab.as_deref(),
            pane: entry.pane.as_deref(),
            agent_label: entry.agent_label.as_deref(),
            terminal_title: entry.terminal_title.as_deref(),
            terminal_title_stripped: entry.terminal_title_stripped.as_deref(),
            canonical_agent: entry.canonical_agent,
            tokens: &entry.tokens,
        }
    }

    #[test]
    fn conditional_styles_merge_first_match_and_keep_missing_values_absent() {
        let config: AgentsSidebarConfig = toml::from_str(r##"
rows = [["state_icon", { token = "machine", fg = "#fff", bold = true, dim = true, rules = [{ equals = "Local", fg = "#f00", bold = false }, { contains = "Loc", fg = "#0f0", dim = false }] }], [{ token = "$missing", rules = [{ equals = "", bold = true }] }]]
"##).unwrap();
        let entry = entry();
        for (machine, color, bold, dim) in [
            ("Local", (255, 0, 0), false, true),
            ("Localhost", (0, 255, 0), true, false),
            ("local", (255, 255, 255), true, true),
        ] {
            let mut context = context(&entry);
            context.machine = Some(machine);
            let rows = agent_rows(&config, context, "working");
            assert_eq!(rows.len(), 1);
            assert_eq!(
                rows[0][0],
                ResolvedToken::unstyled(ResolvedTokenKind::StateIcon)
            );
            let token = &rows[0][1];
            assert_eq!(token.kind, ResolvedTokenKind::Machine(machine.into()));
            assert_eq!(
                token.style.fg.unwrap().ratatui(),
                ratatui::style::Color::Rgb(color.0, color.1, color.2)
            );
            assert_eq!(token.style.bold, Some(bold));
            assert_eq!(token.style.dim, Some(dim));
        }
        assert_eq!(agent_rows(&config, context(&entry), "working")[0].len(), 1);
    }

    #[test]
    fn conditional_style_survives_truncation_and_removes_theme_modifiers() {
        use ratatui::style::{Color, Modifier, Style};
        let config: AgentsSidebarConfig = toml::from_str(r##"
rows = [[{ token = "workspace", rules = [{ equals = "long-workspace-name", fg = "#f00", bold = false, dim = false }] }]]
"##).unwrap();
        let mut entry = entry();
        entry.workspace = "long-workspace-name".into();
        let rows = agent_rows(&config, context(&entry), "working");
        let theme = Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::BOLD | Modifier::DIM);
        for width in [4, 40] {
            let spans = super::super::resolved_token_spans(
                &rows[0],
                ("*", theme),
                theme,
                theme,
                theme,
                theme,
                &super::super::Palette::catppuccin(),
                width,
            );
            assert_eq!(spans.len(), 1);
            assert!(super::super::display_width(&spans[0].content) <= width);
            assert_eq!(spans[0].style.fg, Some(Color::Rgb(255, 0, 0)));
            assert!(!spans[0]
                .style
                .add_modifier
                .intersects(Modifier::BOLD | Modifier::DIM));
            assert!(spans[0]
                .style
                .sub_modifier
                .contains(Modifier::BOLD | Modifier::DIM));
        }
    }

    #[test]
    fn custom_numeric_rules_resolve_in_agent_overrides_and_space_rows() {
        let config: crate::config::SidebarConfig = toml::from_str(
            r#"
[agents]
rows = [["workspace"]]
[agents.rows_by_agent]
pi = [[{ token = "$load", rules = [{ gt = 80, bold = true }, { gt = 50, dim = true }] }]]
[spaces]
rows = [[{ token = "$load", rules = [{ lt = 50, dim = true }] }]]
"#,
        )
        .unwrap();
        let mut entry = entry();
        for (value, bold, dim) in [
            ("90", Some(true), None),
            ("60", None, Some(true)),
            ("20", None, None),
            ("90%", None, None),
        ] {
            entry.tokens.insert("load".into(), value.into());
            let rows = agent_rows(&config.agents, context(&entry), "working");
            assert_eq!(rows[0][0].kind, ResolvedTokenKind::Custom(value.into()));
            assert_eq!(rows[0][0].style.bold, bold);
            assert_eq!(rows[0][0].style.dim, dim);
            let spaces = space_rows(
                &config.spaces,
                SpaceTokenContext {
                    workspace: "repo",
                    branch: None,
                    state_text: "working",
                    ahead_behind: None,
                    suppress_git_details: false,
                    tokens: &entry.tokens,
                },
            );
            assert_eq!(spaces[0][0].style.dim, (value == "20").then_some(true));
        }
    }

    #[test]
    fn conditional_hide_removes_tokens_and_empty_rows() {
        let config: crate::config::SidebarConfig = toml::from_str(
            r##"
[agents]
rows = [[{ token = "machine", fg = "#61afef", rules = [{ equals = "Local", hide = true }] }, "agent"]]
[agents.rows_by_agent]
pi = [[{ token = "$load", rules = [{ lt = 50, hide = true }] }], ["agent"]]
[spaces]
rows = [[{ token = "$load", rules = [{ lt = 50, hide = true }] }], ["workspace"]]
"##,
        ).unwrap();
        let encoded = toml::to_string(&config).unwrap();
        assert!(encoded.contains("hide = true"));
        let config: crate::config::SidebarConfig = toml::from_str(&encoded).unwrap();
        let mut entry = entry();
        entry.canonical_agent = None;
        for (machine, count) in [("Local", 1), ("Remote", 2)] {
            let mut ctx = context(&entry);
            ctx.machine = Some(machine);
            let rows = agent_rows(&config.agents, ctx, "working");
            assert_eq!(rows[0].len(), count);
            assert_eq!(
                rows[0].last().unwrap().kind,
                ResolvedTokenKind::Agent("pi".into())
            );
        }
        entry.canonical_agent = Some(crate::detect::Agent::Pi);
        for (value, count) in [("20", 1), ("90", 2)] {
            entry.tokens.insert("load".into(), value.into());
            assert_eq!(
                agent_rows(&config.agents, context(&entry), "working").len(),
                count
            );
            let rows = space_rows(
                &config.spaces,
                SpaceTokenContext {
                    workspace: "repo",
                    branch: None,
                    state_text: "working",
                    ahead_behind: None,
                    suppress_git_details: false,
                    tokens: &entry.tokens,
                },
            );
            assert_eq!(rows.len(), count);
        }
    }

    #[test]
    fn conditional_hide_preserves_first_match_wins() {
        for first in ["hide = false", "bold = true"] {
            let config: AgentsSidebarConfig = toml::from_str(&format!(
                "rows = [[{{ token = 'agent', rules = [{{ equals = 'pi', {first} }}, {{ contains = '', hide = true }}] }}]]"
            )).unwrap();
            let entry = entry();
            let rows = agent_rows(&config, context(&entry), "working");
            assert_eq!(rows[0][0].kind, ResolvedTokenKind::Agent("pi".into()));
        }
    }

    #[test]
    fn missing_custom_tokens_elide_rows_and_separators() {
        let entry = entry();
        let config = AgentsSidebarConfig {
            rows: vec![
                vec![
                    AgentSidebarToken::StateIcon,
                    AgentSidebarToken::Custom("missing".into()),
                ],
                vec![AgentSidebarToken::Custom("missing".into())],
                vec![AgentSidebarToken::Agent],
            ],
            ..Default::default()
        };

        let rows = agent_rows(&config, context(&entry), "working");

        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0],
            vec![ResolvedToken::unstyled(ResolvedTokenKind::StateIcon)]
        );
        assert_eq!(
            rows[1],
            vec![ResolvedToken::unstyled(ResolvedTokenKind::Agent(
                "pi".into()
            ))]
        );
    }

    #[test]
    fn machine_token_only_resolves_for_multi_machine_rows() {
        let entry = entry();
        let config = AgentsSidebarConfig {
            rows: vec![vec![
                AgentSidebarToken::Machine,
                AgentSidebarToken::Workspace,
            ]],
            ..Default::default()
        };

        assert_eq!(
            agent_rows(&config, context(&entry), "working"),
            vec![vec![ResolvedToken::unstyled(ResolvedTokenKind::Workspace(
                "repo".into()
            ))]]
        );

        let mut remote_context = context(&entry);
        remote_context.machine = Some("Build");
        assert_eq!(
            agent_rows(&config, remote_context, "working"),
            vec![vec![
                ResolvedToken::unstyled(ResolvedTokenKind::Machine("Build".into())),
                ResolvedToken::unstyled(ResolvedTokenKind::Workspace("repo".into())),
            ]]
        );
    }

    #[test]
    fn state_text_and_arbitrary_values_are_independent_tokens() {
        let mut entry = entry();
        entry
            .tokens
            .insert("summary".into(), "reviewing auth".into());
        let config = AgentsSidebarConfig {
            rows: vec![vec![
                AgentSidebarToken::StateText,
                AgentSidebarToken::Custom("summary".into()),
            ]],
            ..Default::default()
        };

        assert_eq!(
            agent_rows(&config, context(&entry), "deep in the mines"),
            vec![vec![
                ResolvedToken::unstyled(ResolvedTokenKind::StateText("deep in the mines".into())),
                ResolvedToken::unstyled(ResolvedTokenKind::Custom("reviewing auth".into())),
            ]]
        );
    }

    #[test]
    fn terminal_title_builtins_are_distinct_from_custom_tokens() {
        let mut entry = entry();
        entry.terminal_title = Some("⠋ raw title".into());
        entry.terminal_title_stripped = Some("raw title".into());
        entry
            .tokens
            .insert("terminal_title".into(), "custom title".into());
        let config = AgentsSidebarConfig {
            rows: vec![vec![
                AgentSidebarToken::TerminalTitle,
                AgentSidebarToken::TerminalTitleStripped,
                AgentSidebarToken::Custom("terminal_title".into()),
            ]],
            ..Default::default()
        };

        assert_eq!(
            agent_rows(&config, context(&entry), "working"),
            vec![vec![
                ResolvedToken::unstyled(ResolvedTokenKind::TerminalTitle("⠋ raw title".into())),
                ResolvedToken::unstyled(ResolvedTokenKind::TerminalTitle("raw title".into())),
                ResolvedToken::unstyled(ResolvedTokenKind::Custom("custom title".into())),
            ]]
        );
    }

    #[test]
    fn known_agent_override_replaces_default_rows() {
        let mut config = AgentsSidebarConfig {
            rows: vec![vec![AgentSidebarToken::Workspace]],
            ..Default::default()
        };
        config
            .rows_by_agent
            .insert("pi".into(), vec![vec![AgentSidebarToken::Agent]]);
        let mut pi = entry();
        pi.agent_label = Some("renamed pi".into());

        assert_eq!(
            agent_rows(&config, context(&pi), "working"),
            vec![vec![ResolvedToken::unstyled(ResolvedTokenKind::Agent(
                "renamed pi".into()
            ))]]
        );

        pi.canonical_agent = None;
        assert_eq!(
            agent_rows(&config, context(&pi), "working"),
            vec![vec![ResolvedToken::unstyled(ResolvedTokenKind::Workspace(
                "repo".into()
            ))]]
        );
    }

    #[test]
    fn grouped_children_suppress_all_builtin_git_details() {
        let config = SpacesSidebarConfig::default();

        assert_eq!(
            space_rows(
                &config,
                SpaceTokenContext {
                    workspace: "feature",
                    branch: Some("worktree/feature"),
                    state_text: "idle",
                    ahead_behind: Some((2, 1)),
                    tokens: &std::collections::HashMap::new(),
                    suppress_git_details: true,
                },
            ),
            vec![vec![
                ResolvedToken::unstyled(ResolvedTokenKind::StateIcon),
                ResolvedToken::unstyled(ResolvedTokenKind::Workspace("feature".into())),
            ]]
        );
    }

    #[test]
    fn workspace_custom_token_can_replace_git_specific_details() {
        let tokens = std::collections::HashMap::from([("jj_status".into(), "2 changes".into())]);
        let config = SpacesSidebarConfig {
            rows: vec![vec![SpaceSidebarToken::Custom("jj_status".into())]],
            ..Default::default()
        };

        assert_eq!(
            space_rows(
                &config,
                SpaceTokenContext {
                    workspace: "repo",
                    branch: None,
                    state_text: "idle",
                    ahead_behind: None,
                    tokens: &tokens,
                    suppress_git_details: false,
                },
            ),
            vec![vec![ResolvedToken::unstyled(ResolvedTokenKind::Custom(
                "2 changes".into()
            ))]]
        );
    }

    fn row_text(
        rows: &[ResolvedToken],
        width: usize,
    ) -> Vec<(String, Option<ratatui::style::Color>)> {
        super::super::resolved_token_spans(
            rows,
            ("*", ratatui::style::Style::default()),
            ratatui::style::Style::default(),
            ratatui::style::Style::default(),
            ratatui::style::Style::default(),
            ratatui::style::Style::default(),
            &super::super::Palette::catppuccin(),
            width,
        )
        .into_iter()
        .map(|span| (span.content.into_owned(), span.style.fg))
        .collect()
    }

    fn joined(spans: &[(String, Option<ratatui::style::Color>)]) -> String {
        spans.iter().map(|(text, _)| text.as_str()).collect()
    }

    #[test]
    fn fill_pushes_the_rest_of_the_line_to_the_right_without_separators() {
        let config: SpacesSidebarConfig = toml::from_str(
            r##"rows = [["workspace", "fill", "$bar"], ["$a", { token = "fill", char = "─", fg = "#333" }, "$b"]]"##,
        )
        .unwrap();
        let tokens = std::collections::HashMap::from([
            ("bar".to_string(), "▰▱".to_string()),
            ("a".to_string(), "x".to_string()),
            ("b".to_string(), "y".to_string()),
        ]);
        let rows = space_rows(
            &config,
            SpaceTokenContext {
                workspace: "ws",
                branch: None,
                state_text: "idle",
                ahead_behind: None,
                tokens: &tokens,
                suppress_git_details: false,
            },
        );
        assert_eq!(
            rows[0][1],
            ResolvedToken::unstyled(ResolvedTokenKind::Fill(' '))
        );
        assert_eq!(joined(&row_text(&rows[0], 10)), "ws      ▰▱");

        let second = row_text(&rows[1], 6);
        assert_eq!(joined(&second), "x────y");
        assert_eq!(
            second[1].1,
            Some(ratatui::style::Color::Rgb(0x33, 0x33, 0x33))
        );

        // No room left: the fill shrinks to nothing and the text is truncated as before.
        assert_eq!(
            super::super::display_width(&joined(&row_text(&rows[0], 3))),
            3
        );
        assert!(!joined(&row_text(&rows[0], 4)).contains("  "));
    }

    #[test]
    fn several_fills_share_the_leftover_width() {
        let rows = vec![
            ResolvedToken::unstyled(ResolvedTokenKind::Custom("a".into())),
            ResolvedToken::unstyled(ResolvedTokenKind::Fill('.')),
            ResolvedToken::unstyled(ResolvedTokenKind::Custom("b".into())),
            ResolvedToken::unstyled(ResolvedTokenKind::Fill('-')),
            ResolvedToken::unstyled(ResolvedTokenKind::Custom("c".into())),
        ];
        assert_eq!(joined(&row_text(&rows, 8)), "a...b--c");
    }

    #[test]
    fn fill_in_agent_rows_aligns_the_last_token_to_the_right_edge() {
        let config: AgentsSidebarConfig =
            toml::from_str(r##"rows = [["agent", "fill", "$ctx"]]"##).unwrap();
        let mut entry = entry();
        entry.tokens.insert("ctx".into(), "▰▰▱".into());
        let rows = agent_rows(&config, context(&entry), "working");
        let text = joined(&row_text(&rows[0], 12));
        assert_eq!(text, "pi       ▰▰▱");
    }

    #[test]
    fn text_left_of_fill_truncates_while_the_bar_on_the_right_stays_whole() {
        let config: AgentsSidebarConfig = toml::from_str(
            r##"rows = [["terminal_title_stripped", "fill", "$ctx_bar_ok", "$ctx_bar_warn"]]"##,
        )
        .unwrap();
        let mut entry = entry();
        entry.terminal_title_stripped = Some("env · Environment · controller".into());
        entry
            .tokens
            .insert("ctx_bar_warn".into(), "■ ■ ■ □ □".into());
        let rows = agent_rows(&config, context(&entry), "working");
        for width in 12..=40 {
            let text = joined(&row_text(&rows[0], width));
            assert_eq!(super::super::display_width(&text), width, "{text:?}");
            assert!(text.ends_with("■ ■ ■ □ □"), "{text:?}");
            if width < 39 {
                assert!(text.starts_with("en"), "{text:?}");
                assert!(text.contains('…'), "{text:?}");
            }
        }
        // The user's sidebar: 25 columns minus the 3-column indent of a second row.
        assert_eq!(joined(&row_text(&rows[0], 22)), "env · Enviro…■ ■ ■ □ □");
        // Too narrow for the title's minimum and the bar: the bar still keeps its full width.
        assert_eq!(joined(&row_text(&rows[0], 10)), "…■ ■ ■ □ □");
    }

    #[test]
    fn a_row_with_only_fill_left_disappears() {
        let config: AgentsSidebarConfig =
            toml::from_str(r##"rows = [["agent"], ["$title", "fill", "$ctx"]]"##).unwrap();
        let mut entry = entry();
        assert_eq!(agent_rows(&config, context(&entry), "working").len(), 1);
        entry.tokens.insert("ctx".into(), "▰▱".into());
        assert_eq!(agent_rows(&config, context(&entry), "working").len(), 2);
    }

    fn stage_rows(tokens: &[(&str, &str)]) -> Vec<Vec<ResolvedToken>> {
        let config: SpacesSidebarConfig = toml::from_str(
            r##"rows = [[
  "state_icon",
  { token = "$role", glyph = "◆ ", hide_empty = true, rules = [{ equals = "epic", fg = "#a579c3" }] },
  { token = "$stage", glyph = "▮ ", hide_empty = true, rules = [{ equals = "build", fg = "#29b8db" }] },
  "workspace",
]]"##,
        )
        .unwrap();
        let tokens = tokens
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        space_rows(
            &config,
            SpaceTokenContext {
                workspace: "8880 task",
                branch: None,
                state_text: "idle",
                ahead_behind: None,
                tokens: &tokens,
                suppress_git_details: false,
            },
        )
    }

    #[test]
    fn glyph_replaces_the_value_and_keeps_the_rule_color_without_a_separator_after_it() {
        let rows = stage_rows(&[("role", ""), ("stage", "build")]);
        assert_eq!(rows[0].len(), 3, "the empty $role is dropped");
        assert_eq!(rows[0][1].kind, ResolvedTokenKind::Glyph("▮ ".into()));
        let spans = row_text(&rows[0], 30);
        assert_eq!(joined(&spans), "* ▮ 8880 task");
        let glyph = spans.iter().find(|(text, _)| text == "▮ ").unwrap();
        assert_eq!(glyph.1, Some(ratatui::style::Color::Rgb(0x29, 0xb8, 0xdb)));

        let rows = stage_rows(&[("role", "epic")]);
        let spans = row_text(&rows[0], 30);
        assert_eq!(joined(&spans), "* ◆ 8880 task");
        let glyph = spans.iter().find(|(text, _)| text == "◆ ").unwrap();
        assert_eq!(glyph.1, Some(ratatui::style::Color::Rgb(0xa5, 0x79, 0xc3)));
    }

    #[test]
    fn hide_empty_drops_an_empty_value_and_its_separator_only_when_asked() {
        let config: SpacesSidebarConfig = toml::from_str(
            r##"rows = [["workspace", { token = "$a", hide_empty = true }, { token = "$b" }, "$c"]]"##,
        )
        .unwrap();
        let tokens = std::collections::HashMap::from([
            ("a".to_string(), String::new()),
            ("b".to_string(), String::new()),
            ("c".to_string(), "z".to_string()),
        ]);
        let rows = space_rows(
            &config,
            SpaceTokenContext {
                workspace: "ws",
                branch: None,
                state_text: "idle",
                ahead_behind: None,
                tokens: &tokens,
                suppress_git_details: false,
            },
        );
        assert_eq!(
            rows[0]
                .iter()
                .map(|token| token.kind.clone())
                .collect::<Vec<_>>(),
            vec![
                ResolvedTokenKind::Workspace("ws".into()),
                ResolvedTokenKind::Custom(String::new()),
                ResolvedTokenKind::Custom("z".into()),
            ]
        );
    }

    #[test]
    fn glyph_and_hide_empty_work_in_agent_rows() {
        let config: AgentsSidebarConfig = toml::from_str(
            r##"rows = [[{ token = "$mark", glyph = "●", hide_empty = true }, "agent"]]"##,
        )
        .unwrap();
        let mut entry = entry();
        entry.tokens.insert("mark".into(), "x".into());
        let rows = agent_rows(&config, context(&entry), "working");
        assert_eq!(joined(&row_text(&rows[0], 20)), "●pi");
        entry.tokens.insert("mark".into(), String::new());
        let rows = agent_rows(&config, context(&entry), "working");
        assert_eq!(joined(&row_text(&rows[0], 20)), "pi");
    }

    #[test]
    fn group_header_shows_name_rule_state_and_reported_tokens() {
        let config: crate::config::SidebarConfig = toml::from_str(
            r##"[groups]
header = [
  { token = "group", bold = true },
  { token = "fill", char = "─", fg = "#333333" },
  "state_icon",
  "$wip",
  { token = "$wip_over", fg = "#f44747" },
]
"##,
        )
        .unwrap();
        let mut tokens = std::collections::HashMap::new();
        tokens.insert("wip".to_string(), "2/3".to_string());
        let row = group_header_row(&config.groups, "env", &tokens);
        assert_eq!(joined(&row_text(&row, 14)), "env──────* 2/3");

        tokens.clear();
        tokens.insert("wip_over".to_string(), "4/3".to_string());
        let row = group_header_row(&config.groups, "env", &tokens);
        let spans = row_text(&row, 14);
        assert_eq!(joined(&spans), "env──────* 4/3");
        assert_eq!(
            spans.last().and_then(|(_, fg)| *fg),
            Some(ratatui::style::Color::Rgb(0xf4, 0x47, 0x47))
        );
    }

    #[test]
    fn group_header_drops_empty_group_tokens() {
        let config: crate::config::GroupsSidebarConfig =
            toml::from_str(r##"header = ["group", "$wip"]"##).unwrap();
        let mut tokens = std::collections::HashMap::new();
        tokens.insert("wip".to_string(), String::new());
        assert_eq!(group_header_row(&config, "env", &tokens).len(), 1);
    }

    #[test]
    fn group_header_draws_a_glyph_styled_by_the_real_value() {
        let config: crate::config::GroupsSidebarConfig = toml::from_str(
            r##"header = ["group", { token = "$wip_over", glyph = "! ", rules = [{ equals = "1", fg = "#f44747" }] }]"##,
        )
        .unwrap();
        let mut tokens = std::collections::HashMap::new();
        tokens.insert("wip_over".to_string(), "1".to_string());
        let row = group_header_row(&config, "env", &tokens);
        assert_eq!(row[1].kind, ResolvedTokenKind::Glyph("! ".into()));
        assert!(row[1].style.fg.is_some());
    }
}
