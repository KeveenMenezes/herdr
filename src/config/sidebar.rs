mod rules;

pub use rules::SidebarTokenRule;

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::detect::Agent;

const MAX_SIDEBAR_ROWS: usize = 16;
const MAX_SIDEBAR_TOKENS_PER_ROW: usize = 16;
const DEFAULT_SIDEBAR_ROW_GAP: u16 = 0;

fn deserialize_sidebar_rows<'de, D, T>(deserializer: D) -> Result<Vec<Vec<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    let rows = Vec::<Vec<T>>::deserialize(deserializer)?;
    validate_sidebar_rows(&rows).map_err(serde::de::Error::custom)?;
    Ok(rows)
}

fn validate_sidebar_rows<T>(rows: &[Vec<T>]) -> Result<(), String> {
    if rows.len() > MAX_SIDEBAR_ROWS {
        return Err(format!(
            "sidebar layouts may contain at most {MAX_SIDEBAR_ROWS} rows"
        ));
    }
    if rows
        .iter()
        .any(|row| row.len() > MAX_SIDEBAR_TOKENS_PER_ROW)
    {
        return Err(format!(
            "sidebar rows may contain at most {MAX_SIDEBAR_TOKENS_PER_ROW} tokens"
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidebarTokenColor {
    r: u8,
    g: u8,
    b: u8,
}

impl SidebarTokenColor {
    pub(crate) fn ratatui(self) -> ratatui::style::Color {
        ratatui::style::Color::Rgb(self.r, self.g, self.b)
    }
}

impl Serialize for SidebarTokenColor {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b))
    }
}

impl<'de> Deserialize<'de> for SidebarTokenColor {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        let hex = value.strip_prefix('#').filter(|hex| {
            hex.is_ascii()
                && matches!(hex.len(), 3 | 6)
                && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        let Some(hex) = hex else {
            return Err(serde::de::Error::custom(
                "sidebar token fg must be #RGB or #RRGGBB",
            ));
        };
        let (r, g, b) = if hex.len() == 3 {
            let mut digits = hex
                .bytes()
                .map(|byte| char::from(byte).to_digit(16).expect("validated hex digit") as u8 * 17);
            (
                digits.next().expect("three hex digits"),
                digits.next().expect("three hex digits"),
                digits.next().expect("three hex digits"),
            )
        } else {
            (
                u8::from_str_radix(&hex[0..2], 16).expect("validated hex digits"),
                u8::from_str_radix(&hex[2..4], 16).expect("validated hex digits"),
                u8::from_str_radix(&hex[4..6], 16).expect("validated hex digits"),
            )
        };
        Ok(Self { r, g, b })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SidebarTokenStyle {
    pub fg: Option<SidebarTokenColor>,
    pub bold: Option<bool>,
    pub dim: Option<bool>,
}

/// How a styled token occurrence is drawn apart from its colors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SidebarTokenDisplay {
    /// Drawn instead of the token's value; rules still match the value.
    pub glyph: Option<String>,
    /// Drops the token, and its separator, when its value is the empty string.
    pub hide_empty: bool,
}

const MAX_SIDEBAR_GLYPH_CHARS: usize = 8;
static NO_SIDEBAR_TOKEN_DISPLAY: SidebarTokenDisplay = SidebarTokenDisplay {
    glyph: None,
    hide_empty: false,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentSidebarToken {
    StateIcon,
    StateText,
    Machine,
    Workspace,
    Tab,
    Pane,
    Agent,
    TerminalTitle,
    TerminalTitleStripped,
    /// Takes the width left on the line, drawn with this character, pushing what follows to the right.
    Fill(char),
    Custom(String),
    Styled {
        token: Box<AgentSidebarToken>,
        style: SidebarTokenStyle,
        rules: Vec<SidebarTokenRule>,
        display: SidebarTokenDisplay,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpaceSidebarToken {
    StateIcon,
    StateText,
    Workspace,
    Branch,
    GitStatus,
    /// Takes the width left on the line, drawn with this character, pushing what follows to the right.
    Fill(char),
    Custom(String),
    Styled {
        token: Box<SpaceSidebarToken>,
        style: SidebarTokenStyle,
        rules: Vec<SidebarTokenRule>,
        display: SidebarTokenDisplay,
    },
}

/// The tokens of a workspace group header line, in order.
pub type GroupHeaderTokens = Vec<GroupSidebarToken>;

/// One item of a workspace group header line (`[ui.sidebar.groups] header`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupSidebarToken {
    /// The most urgent state among the group's workspaces.
    StateIcon,
    /// The group name.
    Group,
    /// Takes the width left on the line, drawn with this character, pushing what follows to the right.
    Fill(char),
    /// A token the group reported with `group.report_metadata`.
    Custom(String),
    Styled {
        token: Box<GroupSidebarToken>,
        style: SidebarTokenStyle,
        rules: Vec<SidebarTokenRule>,
        display: SidebarTokenDisplay,
    },
}

impl GroupSidebarToken {
    fn fill_char(&self) -> Option<char> {
        match self {
            Self::Fill(ch) => Some(*ch),
            _ => None,
        }
    }

    pub(crate) fn style_for_value(&self, value: &str) -> Option<SidebarTokenStyle> {
        match self {
            Self::Styled { style, rules, .. } => rules::matching_style(rules, *style, value),
            _ => Some(SidebarTokenStyle::default()),
        }
    }

    pub(crate) fn display(&self) -> &SidebarTokenDisplay {
        match self {
            Self::Styled { display, .. } => display,
            _ => &NO_SIDEBAR_TOKEN_DISPLAY,
        }
    }

    pub(crate) fn parts(&self) -> (&Self, SidebarTokenStyle) {
        match self {
            Self::Styled { token, style, .. } => (token, *style),
            token => (token, SidebarTokenStyle::default()),
        }
    }
}

impl AgentSidebarToken {
    pub(crate) fn display(&self) -> &SidebarTokenDisplay {
        match self {
            Self::Styled { display, .. } => display,
            _ => &NO_SIDEBAR_TOKEN_DISPLAY,
        }
    }

    fn fill_char(&self) -> Option<char> {
        match self {
            Self::Fill(ch) => Some(*ch),
            _ => None,
        }
    }

    pub(crate) fn style_for_value(&self, value: &str) -> Option<SidebarTokenStyle> {
        match self {
            Self::Styled { style, rules, .. } => rules::matching_style(rules, *style, value),
            _ => Some(SidebarTokenStyle::default()),
        }
    }

    pub(crate) fn parts(&self) -> (&Self, SidebarTokenStyle) {
        match self {
            Self::Styled { token, style, .. } => (token, *style),
            token => (token, SidebarTokenStyle::default()),
        }
    }
}

impl SpaceSidebarToken {
    fn fill_char(&self) -> Option<char> {
        match self {
            Self::Fill(ch) => Some(*ch),
            _ => None,
        }
    }

    pub(crate) fn style_for_value(&self, value: &str) -> Option<SidebarTokenStyle> {
        match self {
            Self::Styled { style, rules, .. } => rules::matching_style(rules, *style, value),
            _ => Some(SidebarTokenStyle::default()),
        }
    }

    pub(crate) fn parts(&self) -> (&Self, SidebarTokenStyle) {
        match self {
            Self::Styled { token, style, .. } => (token, *style),
            token => (token, SidebarTokenStyle::default()),
        }
    }

    pub(crate) fn display(&self) -> &SidebarTokenDisplay {
        match self {
            Self::Styled { display, .. } => display,
            _ => &NO_SIDEBAR_TOKEN_DISPLAY,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStyledSidebarToken {
    token: String,
    #[serde(default)]
    fg: Option<SidebarTokenColor>,
    #[serde(default)]
    bold: Option<bool>,
    #[serde(default)]
    dim: Option<bool>,
    #[serde(default)]
    rules: Vec<SidebarTokenRule>,
    #[serde(default)]
    char: Option<String>,
    #[serde(default)]
    glyph: Option<String>,
    #[serde(default)]
    hide_empty: Option<bool>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawSidebarToken {
    Plain(String),
    Styled(RawStyledSidebarToken),
}

struct RawSidebarTokenParts {
    name: String,
    style: Option<SidebarTokenStyle>,
    rules: Vec<SidebarTokenRule>,
    fill_char: Option<char>,
    display: SidebarTokenDisplay,
}

const FILL_TOKEN: &str = "fill";
const DEFAULT_FILL_CHAR: char = ' ';

fn parse_fill_char(value: &str) -> Result<char, String> {
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None)
            if !ch.is_control() && unicode_width::UnicodeWidthChar::width(ch) == Some(1) =>
        {
            Ok(ch)
        }
        _ => Err("sidebar fill char must be a single one-column character".into()),
    }
}

fn validate_glyph(glyph: &str) -> Result<(), String> {
    if glyph.is_empty()
        || glyph.chars().count() > MAX_SIDEBAR_GLYPH_CHARS
        || glyph.chars().any(char::is_control)
    {
        return Err(format!(
            "sidebar glyph must be 1 to {MAX_SIDEBAR_GLYPH_CHARS} printable characters"
        ));
    }
    Ok(())
}

impl RawSidebarToken {
    fn parts(self) -> Result<RawSidebarTokenParts, String> {
        match self {
            Self::Plain(token) => Ok(RawSidebarTokenParts {
                name: token,
                style: None,
                rules: Vec::new(),
                fill_char: None,
                display: SidebarTokenDisplay::default(),
            }),
            Self::Styled(token) => {
                if token.rules.len() > 16 {
                    return Err("sidebar tokens may contain at most 16 rules".into());
                }
                if !token.rules.is_empty()
                    && matches!(
                        token.token.as_str(),
                        "state_icon" | "git_status" | FILL_TOKEN
                    )
                {
                    return Err("sidebar rules require a text-valued token".into());
                }
                let fill_char = match token.char.as_deref() {
                    Some(_) if token.token != FILL_TOKEN => {
                        return Err("sidebar char is only valid on the fill token".into());
                    }
                    Some(value) => Some(parse_fill_char(value)?),
                    None => None,
                };
                if (token.glyph.is_some() || token.hide_empty.is_some())
                    && matches!(
                        token.token.as_str(),
                        "state_icon" | "git_status" | FILL_TOKEN
                    )
                {
                    return Err("sidebar glyph and hide_empty require a text-valued token".into());
                }
                if let Some(glyph) = token.glyph.as_deref() {
                    validate_glyph(glyph)?;
                }
                Ok(RawSidebarTokenParts {
                    name: token.token,
                    style: Some(SidebarTokenStyle {
                        fg: token.fg,
                        bold: token.bold,
                        dim: token.dim,
                    }),
                    rules: token.rules,
                    fill_char,
                    display: SidebarTokenDisplay {
                        glyph: token.glyph,
                        hide_empty: token.hide_empty.unwrap_or(false),
                    },
                })
            }
        }
    }
}

fn parse_sidebar_token<T>(value: String, builtins: &[(&str, T)]) -> Result<T, String>
where
    T: Clone + From<String>,
{
    if let Some((_, token)) = builtins.iter().find(|(name, _)| *name == value) {
        return Ok(token.clone());
    }
    let Some(name) = value.strip_prefix('$') else {
        return Err(format!(
            "unknown sidebar token `{value}`; custom tokens must start with `$`"
        ));
    };
    if name.is_empty()
        || name.len() > 32
        || !name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
    {
        return Err(format!("invalid custom sidebar token `{value}`"));
    }
    Ok(T::from(name.to_string()))
}

fn serialize_styled_token<S>(
    name: String,
    fill_char: Option<char>,
    style: SidebarTokenStyle,
    rules: &[SidebarTokenRule],
    display: &SidebarTokenDisplay,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::ser::SerializeMap;
    let mut map = serializer.serialize_map(None)?;
    map.serialize_entry("token", &name)?;
    if let Some(ch) = fill_char.filter(|ch| *ch != DEFAULT_FILL_CHAR) {
        map.serialize_entry("char", &ch.to_string())?;
    }
    if let Some(fg) = style.fg {
        map.serialize_entry("fg", &fg)?;
    }
    if let Some(bold) = style.bold {
        map.serialize_entry("bold", &bold)?;
    }
    if let Some(dim) = style.dim {
        map.serialize_entry("dim", &dim)?;
    }
    if !rules.is_empty() {
        map.serialize_entry("rules", rules)?;
    }
    if let Some(glyph) = &display.glyph {
        map.serialize_entry("glyph", glyph)?;
    }
    if display.hide_empty {
        map.serialize_entry("hide_empty", &true)?;
    }
    map.end()
}

fn agent_token_name(token: &AgentSidebarToken) -> String {
    match token {
        AgentSidebarToken::StateIcon => "state_icon".into(),
        AgentSidebarToken::StateText => "state_text".into(),
        AgentSidebarToken::Machine => "machine".into(),
        AgentSidebarToken::Workspace => "workspace".into(),
        AgentSidebarToken::Tab => "tab".into(),
        AgentSidebarToken::Pane => "pane".into(),
        AgentSidebarToken::Agent => "agent".into(),
        AgentSidebarToken::TerminalTitle => "terminal_title".into(),
        AgentSidebarToken::TerminalTitleStripped => "terminal_title_stripped".into(),
        AgentSidebarToken::Fill(_) => FILL_TOKEN.into(),
        AgentSidebarToken::Custom(name) => format!("${name}"),
        AgentSidebarToken::Styled { token, .. } => agent_token_name(token),
    }
}

fn space_token_name(token: &SpaceSidebarToken) -> String {
    match token {
        SpaceSidebarToken::StateIcon => "state_icon".into(),
        SpaceSidebarToken::StateText => "state_text".into(),
        SpaceSidebarToken::Workspace => "workspace".into(),
        SpaceSidebarToken::Branch => "branch".into(),
        SpaceSidebarToken::GitStatus => "git_status".into(),
        SpaceSidebarToken::Fill(_) => FILL_TOKEN.into(),
        SpaceSidebarToken::Custom(name) => format!("${name}"),
        SpaceSidebarToken::Styled { token, .. } => space_token_name(token),
    }
}

impl Serialize for AgentSidebarToken {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Styled {
                token,
                style,
                rules,
                display,
            } => serialize_styled_token(
                agent_token_name(token),
                token.fill_char(),
                *style,
                rules,
                display,
                serializer,
            ),
            Self::Fill(ch) if *ch != DEFAULT_FILL_CHAR => serialize_styled_token(
                FILL_TOKEN.into(),
                Some(*ch),
                SidebarTokenStyle::default(),
                &[],
                &NO_SIDEBAR_TOKEN_DISPLAY,
                serializer,
            ),
            token => serializer.serialize_str(&agent_token_name(token)),
        }
    }
}

impl From<String> for AgentSidebarToken {
    fn from(value: String) -> Self {
        Self::Custom(value)
    }
}

impl<'de> Deserialize<'de> for AgentSidebarToken {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let RawSidebarTokenParts {
            name: value,
            style,
            rules,
            fill_char,
            display,
        } = RawSidebarToken::deserialize(deserializer)?
            .parts()
            .map_err(serde::de::Error::custom)?;
        let token = parse_sidebar_token(
            value,
            &[
                ("state_icon", Self::StateIcon),
                ("state_text", Self::StateText),
                ("machine", Self::Machine),
                ("workspace", Self::Workspace),
                ("tab", Self::Tab),
                ("pane", Self::Pane),
                ("agent", Self::Agent),
                ("terminal_title", Self::TerminalTitle),
                ("terminal_title_stripped", Self::TerminalTitleStripped),
                (FILL_TOKEN, Self::Fill(DEFAULT_FILL_CHAR)),
            ],
        )
        .map_err(serde::de::Error::custom)?;
        let token = match (token, fill_char) {
            (Self::Fill(_), Some(ch)) => Self::Fill(ch),
            (token, _) => token,
        };
        Ok(style.map_or(token.clone(), |style| Self::Styled {
            token: Box::new(token),
            style,
            rules,
            display,
        }))
    }
}

impl Serialize for SpaceSidebarToken {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Styled {
                token,
                style,
                rules,
                display,
            } => serialize_styled_token(
                space_token_name(token),
                token.fill_char(),
                *style,
                rules,
                display,
                serializer,
            ),
            Self::Fill(ch) if *ch != DEFAULT_FILL_CHAR => serialize_styled_token(
                FILL_TOKEN.into(),
                Some(*ch),
                SidebarTokenStyle::default(),
                &[],
                &NO_SIDEBAR_TOKEN_DISPLAY,
                serializer,
            ),
            token => serializer.serialize_str(&space_token_name(token)),
        }
    }
}

impl From<String> for SpaceSidebarToken {
    fn from(value: String) -> Self {
        Self::Custom(value)
    }
}

impl<'de> Deserialize<'de> for SpaceSidebarToken {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let RawSidebarTokenParts {
            name: value,
            style,
            rules,
            fill_char,
            display,
        } = RawSidebarToken::deserialize(deserializer)?
            .parts()
            .map_err(serde::de::Error::custom)?;
        let token = parse_sidebar_token(
            value,
            &[
                ("state_icon", Self::StateIcon),
                ("state_text", Self::StateText),
                ("workspace", Self::Workspace),
                ("branch", Self::Branch),
                ("git_status", Self::GitStatus),
                (FILL_TOKEN, Self::Fill(DEFAULT_FILL_CHAR)),
            ],
        )
        .map_err(serde::de::Error::custom)?;
        let token = match (token, fill_char) {
            (Self::Fill(_), Some(ch)) => Self::Fill(ch),
            (token, _) => token,
        };
        Ok(style.map_or(token.clone(), |style| Self::Styled {
            token: Box::new(token),
            style,
            rules,
            display,
        }))
    }
}

fn group_token_name(token: &GroupSidebarToken) -> String {
    match token {
        GroupSidebarToken::StateIcon => "state_icon".into(),
        GroupSidebarToken::Group => "group".into(),
        GroupSidebarToken::Fill(_) => FILL_TOKEN.into(),
        GroupSidebarToken::Custom(name) => format!("${name}"),
        GroupSidebarToken::Styled { token, .. } => group_token_name(token),
    }
}

impl Serialize for GroupSidebarToken {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Styled {
                token,
                style,
                rules,
                display,
            } => serialize_styled_token(
                group_token_name(token),
                token.fill_char(),
                *style,
                rules,
                display,
                serializer,
            ),
            Self::Fill(ch) if *ch != DEFAULT_FILL_CHAR => serialize_styled_token(
                FILL_TOKEN.into(),
                Some(*ch),
                SidebarTokenStyle::default(),
                &[],
                &NO_SIDEBAR_TOKEN_DISPLAY,
                serializer,
            ),
            token => serializer.serialize_str(&group_token_name(token)),
        }
    }
}

impl From<String> for GroupSidebarToken {
    fn from(value: String) -> Self {
        Self::Custom(value)
    }
}

impl<'de> Deserialize<'de> for GroupSidebarToken {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let RawSidebarTokenParts {
            name: value,
            style,
            rules,
            fill_char,
            display,
        } = RawSidebarToken::deserialize(deserializer)?
            .parts()
            .map_err(serde::de::Error::custom)?;
        let token = parse_sidebar_token(
            value,
            &[
                ("state_icon", Self::StateIcon),
                ("group", Self::Group),
                (FILL_TOKEN, Self::Fill(DEFAULT_FILL_CHAR)),
            ],
        )
        .map_err(serde::de::Error::custom)?;
        let token = match (token, fill_char) {
            (Self::Fill(_), Some(ch)) => Self::Fill(ch),
            (token, _) => token,
        };
        Ok(style.map_or(token.clone(), |style| Self::Styled {
            token: Box::new(token),
            style,
            rules,
            display,
        }))
    }
}

fn deserialize_group_header<'de, D>(deserializer: D) -> Result<GroupHeaderTokens, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let header = Vec::<GroupSidebarToken>::deserialize(deserializer)?;
    if header.len() > MAX_SIDEBAR_TOKENS_PER_ROW {
        return Err(serde::de::Error::custom(format!(
            "sidebar group header may contain at most {MAX_SIDEBAR_TOKENS_PER_ROW} tokens"
        )));
    }
    Ok(header)
}

type AgentSidebarRows = Vec<Vec<AgentSidebarToken>>;
type SpaceSidebarRows = Vec<Vec<SpaceSidebarToken>>;

fn deserialize_rows_by_agent<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<String, AgentSidebarRows>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let rows_by_agent = BTreeMap::<String, AgentSidebarRows>::deserialize(deserializer)?;
    for (id, rows) in &rows_by_agent {
        if crate::detect::parse_canonical_agent_label(id).is_none() {
            return Err(serde::de::Error::custom(format!(
                "unknown canonical agent id `{id}` in sidebar rows_by_agent"
            )));
        }
        validate_sidebar_rows(rows).map_err(serde::de::Error::custom)?;
    }
    Ok(rows_by_agent)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct AgentsSidebarConfig {
    #[serde(deserialize_with = "deserialize_sidebar_rows")]
    pub rows: AgentSidebarRows,
    #[serde(default, deserialize_with = "deserialize_rows_by_agent")]
    pub rows_by_agent: BTreeMap<String, AgentSidebarRows>,
    pub row_gap: u16,
}

impl AgentsSidebarConfig {
    pub(crate) fn rows_for_agent(&self, agent: Option<Agent>) -> &AgentSidebarRows {
        agent
            .and_then(|agent| self.rows_by_agent.get(crate::detect::agent_label(agent)))
            .unwrap_or(&self.rows)
    }
}

impl Default for AgentsSidebarConfig {
    fn default() -> Self {
        Self {
            rows: vec![
                vec![
                    AgentSidebarToken::StateIcon,
                    AgentSidebarToken::Machine,
                    AgentSidebarToken::Workspace,
                    AgentSidebarToken::Tab,
                ],
                vec![AgentSidebarToken::Agent],
            ],
            rows_by_agent: BTreeMap::new(),
            row_gap: DEFAULT_SIDEBAR_ROW_GAP,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct SpacesSidebarConfig {
    #[serde(deserialize_with = "deserialize_sidebar_rows")]
    pub rows: SpaceSidebarRows,
    pub row_gap: u16,
    /// Dim a workspace row once no agent in it has been working or blocked for this long.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim_idle_after: Option<super::ConfigDuration>,
}

impl Default for SpacesSidebarConfig {
    fn default() -> Self {
        Self {
            rows: vec![
                vec![SpaceSidebarToken::StateIcon, SpaceSidebarToken::Workspace],
                vec![SpaceSidebarToken::Branch, SpaceSidebarToken::GitStatus],
            ],
            row_gap: DEFAULT_SIDEBAR_ROW_GAP,
            dim_idle_after: None,
        }
    }
}

/// How workspaces that share a group are drawn: a header line above the members.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct GroupsSidebarConfig {
    #[serde(deserialize_with = "deserialize_group_header")]
    pub header: GroupHeaderTokens,
    /// Blank lines between one group and the entry before it.
    pub gap: u16,
    /// Collapse a group once none of its workspaces has had an agent working or blocked for
    /// this long and none needs attention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_collapse_after: Option<super::ConfigDuration>,
    /// Columns that a group's member rows shift right, under the header. Default: 0.
    #[serde(deserialize_with = "deserialize_member_indent")]
    pub member_indent: u16,
    /// A member that reports a non-empty value for this custom token (`"$role"`) stays at the
    /// edge, as the group's parent. Stored without the `$`.
    #[serde(
        default,
        deserialize_with = "deserialize_member_indent_except",
        serialize_with = "serialize_member_indent_except",
        skip_serializing_if = "Option::is_none"
    )]
    pub member_indent_except: Option<String>,
}

const MAX_GROUP_MEMBER_INDENT: u16 = 8;

fn deserialize_member_indent<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let indent = u16::deserialize(deserializer)?;
    if indent > MAX_GROUP_MEMBER_INDENT {
        return Err(serde::de::Error::custom(format!(
            "member_indent must be at most {MAX_GROUP_MEMBER_INDENT} columns"
        )));
    }
    Ok(indent)
}

fn deserialize_member_indent_except<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    match parse_sidebar_token::<GroupSidebarToken>(value.clone(), &[]) {
        Ok(GroupSidebarToken::Custom(name)) => Ok(Some(name)),
        _ => Err(serde::de::Error::custom(format!(
            "member_indent_except must be a custom token like \"$role\", got `{value}`"
        ))),
    }
}

fn serialize_member_indent_except<S>(
    value: &Option<String>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(name) => serializer.serialize_str(&format!("${name}")),
        None => serializer.serialize_none(),
    }
}

impl Default for GroupsSidebarConfig {
    fn default() -> Self {
        Self {
            header: vec![
                GroupSidebarToken::Styled {
                    token: Box::new(GroupSidebarToken::Group),
                    style: SidebarTokenStyle {
                        bold: Some(true),
                        ..SidebarTokenStyle::default()
                    },
                    rules: Vec::new(),
                    display: SidebarTokenDisplay::default(),
                },
                GroupSidebarToken::Fill(DEFAULT_FILL_CHAR),
                GroupSidebarToken::StateIcon,
            ],
            gap: 0,
            auto_collapse_after: None,
            member_indent: 0,
            member_indent_except: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SidebarConfig {
    pub agents: AgentsSidebarConfig,
    pub spaces: SpacesSidebarConfig,
    pub groups: GroupsSidebarConfig,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_parse_header_tokens_gap_and_auto_collapse() {
        let config: SidebarConfig = toml::from_str(
            r##"[groups]
header = [
  { token = "group", fg = "#a579c3", bold = true },
  { token = "fill", char = "─", fg = "#333333" },
  "state_icon",
  "$wip",
  { token = "$wip_over", fg = "#f44747" },
]
auto_collapse_after = "8h"
gap = 1
"##,
        )
        .unwrap();
        let groups = &config.groups;
        assert_eq!(groups.gap, 1);
        assert_eq!(
            groups.auto_collapse_after.map(|d| d.as_secs()),
            Some(28_800)
        );
        assert_eq!(groups.header.len(), 5);
        assert_eq!(groups.header[0].parts().0, &GroupSidebarToken::Group);
        assert_eq!(groups.header[1].parts().0, &GroupSidebarToken::Fill('─'));
        assert_eq!(groups.header[2], GroupSidebarToken::StateIcon);
        assert_eq!(groups.header[3], GroupSidebarToken::Custom("wip".into()));
        assert_eq!(
            groups.header[4].parts().0,
            &GroupSidebarToken::Custom("wip_over".into())
        );

        let roundtrip: SidebarConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(roundtrip, config);
    }

    #[test]
    fn groups_reject_unknown_tokens_and_rules_on_icons() {
        for (input, expected) in [
            ("[groups]\nheader = [\"branch\"]\n", "unknown sidebar token"),
            (
                "[groups]\nheader = [{ token = \"state_icon\", rules = [{ equals = \"x\", bold = true }] }]\n",
                "text-valued",
            ),
            (
                "[groups]\nheader = [{ token = \"group\", char = \"-\" }]\n",
                "only valid on the fill token",
            ),
            ("[groups]\nauto_collapse_after = \"0s\"\n", "duration"),
        ] {
            let error = toml::from_str::<SidebarConfig>(input)
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{input}: {error}");
        }
    }

    #[test]
    fn groups_parse_member_indent_and_its_parent_token() {
        let config: SidebarConfig =
            toml::from_str("[groups]\nmember_indent = 2\nmember_indent_except = \"$role\"\n")
                .unwrap();
        assert_eq!(config.groups.member_indent, 2);
        assert_eq!(config.groups.member_indent_except.as_deref(), Some("role"));
        let roundtrip: SidebarConfig = toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
        assert_eq!(roundtrip, config);

        for (input, expected) in [
            ("member_indent = 9", "at most 8"),
            ("member_indent_except = \"role\"", "custom token"),
            ("member_indent_except = \"$bad.name\"", "custom token"),
        ] {
            let error = toml::from_str::<SidebarConfig>(&format!("[groups]\n{input}\n"))
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{input}: {error}");
        }
    }

    #[test]
    fn groups_default_to_name_fill_and_state_without_gap_or_collapse() {
        let groups = SidebarConfig::default().groups;
        assert_eq!(groups.header.len(), 3);
        assert_eq!(groups.header[0].parts().0, &GroupSidebarToken::Group);
        assert_eq!(groups.header[1], GroupSidebarToken::Fill(' '));
        assert_eq!(groups.header[2], GroupSidebarToken::StateIcon);
        assert_eq!(groups.gap, 0);
        assert!(groups.auto_collapse_after.is_none());
        assert_eq!(groups.member_indent, 0);
        assert!(groups.member_indent_except.is_none());
    }

    #[test]
    fn spaces_accept_dim_idle_after_durations() {
        let config: SidebarConfig = toml::from_str("[spaces]\ndim_idle_after = \"4h\"\n").unwrap();
        assert_eq!(
            config.spaces.dim_idle_after.map(|d| d.as_secs()),
            Some(14_400)
        );
        assert!(SidebarConfig::default().spaces.dim_idle_after.is_none());
        let error = toml::from_str::<SidebarConfig>("[spaces]\ndim_idle_after = \"4x\"\n")
            .unwrap_err()
            .to_string();
        assert!(error.contains("invalid duration"), "{error}");
    }

    #[test]
    fn defaults_match_the_compact_agent_and_existing_space_layouts() {
        let config = SidebarConfig::default();
        assert_eq!(
            config.agents.rows,
            vec![
                vec![
                    AgentSidebarToken::StateIcon,
                    AgentSidebarToken::Machine,
                    AgentSidebarToken::Workspace,
                    AgentSidebarToken::Tab,
                ],
                vec![AgentSidebarToken::Agent],
            ]
        );
        assert!(config.agents.rows_by_agent.is_empty());
        assert_eq!(config.agents.row_gap, 0);
        assert_eq!(
            config.spaces.rows,
            vec![
                vec![SpaceSidebarToken::StateIcon, SpaceSidebarToken::Workspace],
                vec![SpaceSidebarToken::Branch, SpaceSidebarToken::GitStatus],
            ]
        );
        assert_eq!(config.spaces.row_gap, 0);
    }

    #[test]
    fn parses_builtin_and_arbitrary_custom_tokens() {
        let config: crate::config::Config = toml::from_str(
            r#"
[ui.sidebar.agents]
rows = [["state_icon", "workspace"], ["state_text", "agent", "$summary"], ["terminal_title", "terminal_title_stripped", "$terminal_title"]]
row_gap = 1

[ui.sidebar.agents.rows_by_agent]
claude = [["terminal_title_stripped"], ["agent", "$model"]]

[ui.sidebar.spaces]
rows = [["workspace"], ["$jj_status"]]
row_gap = 3
"#,
        )
        .expect("sidebar token config");

        assert_eq!(
            config.ui.sidebar.agents.rows[1],
            vec![
                AgentSidebarToken::StateText,
                AgentSidebarToken::Agent,
                AgentSidebarToken::Custom("summary".into()),
            ]
        );
        assert_eq!(
            config.ui.sidebar.agents.rows[2],
            vec![
                AgentSidebarToken::TerminalTitle,
                AgentSidebarToken::TerminalTitleStripped,
                AgentSidebarToken::Custom("terminal_title".into()),
            ]
        );
        assert_eq!(
            config.ui.sidebar.agents.rows_by_agent["claude"],
            vec![
                vec![AgentSidebarToken::TerminalTitleStripped],
                vec![
                    AgentSidebarToken::Agent,
                    AgentSidebarToken::Custom("model".into()),
                ],
            ]
        );
        assert_eq!(config.ui.sidebar.agents.row_gap, 1);
        assert_eq!(
            config.ui.sidebar.spaces.rows[1],
            vec![SpaceSidebarToken::Custom("jj_status".into())]
        );
        assert_eq!(config.ui.sidebar.spaces.row_gap, 3);
    }

    #[test]
    fn parses_occurrence_styles_without_changing_plain_tokens() {
        let config: crate::config::Config = toml::from_str(
            r##"
[ui.sidebar.agents]
rows = [[{ token = "workspace", fg = "#abc", bold = false }, "workspace"], [{ token = "$summary", dim = false }]]

[ui.sidebar.agents.rows_by_agent]
claude = [[{ token = "agent", fg = "#112233", bold = true, dim = false }]]

[ui.sidebar.spaces]
rows = [[{ token = "git_status", fg = "#ff00aa" }], [{ token = "$jj", bold = true }]]
"##,
        )
        .unwrap();

        let (token, style) = config.ui.sidebar.agents.rows[0][0].parts();
        assert_eq!(token, &AgentSidebarToken::Workspace);
        assert_eq!(style.bold, Some(false));
        assert_eq!(
            style.fg.unwrap().ratatui(),
            ratatui::style::Color::Rgb(0xaa, 0xbb, 0xcc)
        );
        assert_eq!(
            config.ui.sidebar.agents.rows[0][1],
            AgentSidebarToken::Workspace
        );

        let (token, style) = config.ui.sidebar.agents.rows_by_agent["claude"][0][0].parts();
        assert_eq!(token, &AgentSidebarToken::Agent);
        assert_eq!(style.bold, Some(true));
        assert_eq!(style.dim, Some(false));

        let (token, style) = config.ui.sidebar.spaces.rows[0][0].parts();
        assert_eq!(token, &SpaceSidebarToken::GitStatus);
        assert_eq!(
            style.fg.unwrap().ratatui(),
            ratatui::style::Color::Rgb(0xff, 0x00, 0xaa)
        );
        let (token, style) = config.ui.sidebar.spaces.rows[1][0].parts();
        assert_eq!(token, &SpaceSidebarToken::Custom("jj".into()));
        assert_eq!(style.bold, Some(true));
    }

    #[test]
    fn conditional_sidebar_rules_round_trip() {
        let input = r##"
[agents]
rows = [[{ token = "machine", fg = "#fff", rules = [{ equals = "Local", fg = "#f00" }, { starts_with = "fed", ignore_case = true, bold = true }] }]]
[agents.rows_by_agent]
pi = [[{ token = "$load", rules = [{ gt = 80, dim = false }, { lt = 20.5, dim = true }] }]]
[spaces]
rows = [[{ token = "$status", rules = [{ contains = "error", bold = true }] }]]
"##;
        let config: SidebarConfig = toml::from_str(input).expect("conditional sidebar config");
        let encoded = toml::to_string(&config).unwrap();
        assert!(encoded.contains("rules"));
        assert_eq!(toml::from_str::<SidebarConfig>(&encoded).unwrap(), config);
    }

    #[test]
    fn conditional_sidebar_rules_reject_invalid_conditions_and_nontext_tokens() {
        for rule in [
            "{ bold = true }",
            "{ equals = 'x', contains = 'x' }",
            "{ regex = 'x' }",
            "{ gt = '80' }",
            "{ equals = 80 }",
            "{ gt = nan }",
            "{ lt = inf }",
            "{ gt = 80, ignore_case = false }",
            "{ equals = 'x', underline = true }",
            "{ equals = 'x', fg = 'red' }",
        ] {
            let input = format!("[agents]\nrows = [[{{ token = 'machine', rules = [{rule}] }}]]");
            assert!(toml::from_str::<SidebarConfig>(&input).is_err(), "{rule}");
        }
        for (section, token) in [
            ("agents", "state_icon"),
            ("spaces", "state_icon"),
            ("spaces", "git_status"),
        ] {
            let input = format!(
                "[{section}]\nrows = [[{{ token = '{token}', rules = [{{ equals = 'x' }}] }}]]"
            );
            assert!(toml::from_str::<SidebarConfig>(&input).is_err());
        }
        for count in [16, 17] {
            let rules = std::iter::repeat_n("{ equals = 'x' }", count)
                .collect::<Vec<_>>()
                .join(",");
            let input = format!("[agents]\nrows = [[{{ token = 'machine', rules = [{rules}] }}]]");
            assert_eq!(toml::from_str::<SidebarConfig>(&input).is_ok(), count == 16);
        }
    }

    #[test]
    fn rejects_invalid_occurrence_styles() {
        for entry in [
            r##"{ token = "workspace", fg = "red" }"##,
            r##"{ token = "workspace", fg = "#abcd" }"##,
            r##"{ token = "workspace", underline = true }"##,
        ] {
            let input = format!("[ui.sidebar.agents]\nrows = [[{entry}]]\n");
            assert!(
                toml::from_str::<crate::config::Config>(&input).is_err(),
                "accepted {entry}"
            );
        }
    }

    #[test]
    fn rejects_unknown_bare_and_malformed_custom_tokens() {
        for token in ["summary", "$", "$bad.name"] {
            let input = format!("[ui.sidebar.agents]\\nrows = [[\"{token}\"]]\\n");
            assert!(toml::from_str::<crate::config::Config>(&input).is_err());
        }
    }

    #[test]
    fn rejects_oversized_sidebar_layouts() {
        let too_many_rows = std::iter::repeat_n("[\"agent\"]", MAX_SIDEBAR_ROWS + 1)
            .collect::<Vec<_>>()
            .join(",");
        let input = format!("[ui.sidebar.agents]\nrows = [{too_many_rows}]\n");
        assert!(toml::from_str::<crate::config::Config>(&input).is_err());

        let too_many_tokens = std::iter::repeat_n("\"workspace\"", MAX_SIDEBAR_TOKENS_PER_ROW + 1)
            .collect::<Vec<_>>()
            .join(",");
        let input = format!("[ui.sidebar.spaces]\nrows = [[{too_many_tokens}]]\n");
        assert!(toml::from_str::<crate::config::Config>(&input).is_err());

        let input = format!("[ui.sidebar.agents.rows_by_agent]\nclaude = [{too_many_rows}]\n");
        assert!(toml::from_str::<crate::config::Config>(&input).is_err());
    }

    #[test]
    fn accepts_every_canonical_agent_override_key() {
        let agents = Agent::ALL;
        let entries = agents
            .iter()
            .map(|agent| format!("{} = [[\"agent\"]]", crate::detect::agent_label(*agent)))
            .collect::<Vec<_>>()
            .join("\n");
        let input = format!("[ui.sidebar.agents.rows_by_agent]\n{entries}\n");
        let config: crate::config::Config = toml::from_str(&input).expect("canonical keys");

        assert_eq!(config.ui.sidebar.agents.rows_by_agent.len(), agents.len());
    }

    #[test]
    fn rejects_alias_case_whitespace_and_unknown_override_keys() {
        for key in ["claude-code", "Claude", "' claude '", "unknown"] {
            let input = format!("[ui.sidebar.agents.rows_by_agent]\n{key} = [[\"agent\"]]\n");
            assert!(
                toml::from_str::<crate::config::Config>(&input).is_err(),
                "accepted key {key:?}"
            );
        }
    }

    #[test]
    fn fill_token_parses_round_trips_and_validates_its_char() {
        let input = r##"
[ui.sidebar.spaces]
rows = [["workspace", "fill", { token = "fill", char = "─", fg = "#333" }, { token = "fill", bold = true }]]
[ui.sidebar.agents]
rows = [["agent", "fill", "$ctx"]]
"##;
        let config: crate::config::Config = toml::from_str(input).expect("fill config");
        let row = &config.ui.sidebar.spaces.rows[0];
        assert_eq!(row[1], SpaceSidebarToken::Fill(' '));
        assert_eq!(row[2].parts().0, &SpaceSidebarToken::Fill('─'));
        assert!(row[2].parts().1.fg.is_some());
        assert_eq!(row[3].parts().0, &SpaceSidebarToken::Fill(' '));
        assert_eq!(
            config.ui.sidebar.agents.rows[0][1],
            AgentSidebarToken::Fill(' ')
        );

        let encoded = toml::to_string(&config.ui.sidebar).expect("encode");
        assert!(encoded.contains("char = \"─\""), "{encoded}");
        let decoded: SidebarConfig = toml::from_str(&encoded).expect("decode");
        assert_eq!(decoded, config.ui.sidebar);

        for token in [
            r##"{ token = "workspace", char = "─" }"##,
            r##"{ token = "fill", char = "──" }"##,
            r##"{ token = "fill", char = "" }"##,
            r##"{ token = "fill", char = "界" }"##,
            r##"{ token = "fill", rules = [{ equals = "x" }] }"##,
        ] {
            let input = format!("[ui.sidebar.spaces]\nrows = [[{token}]]\n");
            assert!(
                toml::from_str::<crate::config::Config>(&input).is_err(),
                "{token} should be rejected"
            );
        }
    }

    #[test]
    fn glyph_and_hide_empty_parse_round_trip_and_reject_non_text_tokens() {
        let input = r##"
[ui.sidebar.spaces]
rows = [[{ token = "$stage", glyph = "▮ ", hide_empty = true, rules = [{ equals = "build", fg = "#29b8db" }] }, { token = "workspace", hide_empty = false }]]
[ui.sidebar.agents]
rows = [[{ token = "$role", glyph = "◆" }]]
"##;
        let config: crate::config::Config = toml::from_str(input).expect("glyph config");
        let stage = &config.ui.sidebar.spaces.rows[0][0];
        assert_eq!(stage.display().glyph.as_deref(), Some("▮ "));
        assert!(stage.display().hide_empty);
        assert!(!config.ui.sidebar.spaces.rows[0][1].display().hide_empty);
        assert_eq!(
            config.ui.sidebar.agents.rows[0][0]
                .display()
                .glyph
                .as_deref(),
            Some("◆")
        );
        assert_eq!(
            SpaceSidebarToken::Workspace.display(),
            &SidebarTokenDisplay::default()
        );

        let encoded = toml::to_string(&config.ui.sidebar).expect("encode");
        assert!(encoded.contains("glyph = \"▮ \""), "{encoded}");
        assert!(encoded.contains("hide_empty = true"), "{encoded}");
        let decoded: SidebarConfig = toml::from_str(&encoded).expect("decode");
        assert_eq!(decoded, config.ui.sidebar);

        for token in [
            r##"{ token = "state_icon", glyph = "x" }"##,
            r##"{ token = "git_status", hide_empty = true }"##,
            r##"{ token = "fill", glyph = "x" }"##,
            r##"{ token = "$stage", glyph = "" }"##,
            r##"{ token = "$stage", glyph = "123456789" }"##,
            r##"{ token = "$stage", glyph = "a\u0007" }"##,
        ] {
            let input = format!("[ui.sidebar.spaces]\nrows = [[{token}]]\n");
            assert!(
                toml::from_str::<crate::config::Config>(&input).is_err(),
                "{token} should be rejected"
            );
        }
    }
}
