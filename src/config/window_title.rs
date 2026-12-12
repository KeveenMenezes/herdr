/// Maximum characters in a rendered outer terminal window title.
pub(crate) const MAX_WINDOW_TITLE_CHARS: usize = 200;

pub(crate) fn default_window_title() -> String {
    "{hostname}: {workspace}".to_string()
}

pub(crate) fn sanitize_window_title_text(value: &str) -> Option<String> {
    let sanitized = value
        .chars()
        .filter(|ch| !matches!(*ch, '\u{1b}' | '\u{7}' | '\u{9c}') && !ch.is_control())
        .take(MAX_WINDOW_TITLE_CHARS)
        .collect::<String>()
        .trim()
        .to_string();
    (!sanitized.is_empty()).then_some(sanitized)
}

/// A value the server can substitute into `ui.window_title`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowTitleToken {
    /// Host the Herdr server runs on.
    Hostname,
    /// Active workspace display name.
    Workspace,
    /// Active tab display name.
    Tab,
    /// Manual name of the focused pane.
    Pane,
    /// Focused pane's terminal title, with spinner frames stripped.
    TerminalTitle,
    /// Group of the active workspace.
    Group,
    /// Metadata token reported for the active workspace, written `{$name}`.
    Metadata(String),
}

impl WindowTitleToken {
    /// `{group}` and `{$name}` are often empty; when they are, they disappear
    /// together with the separator before them.
    fn is_optional(&self) -> bool {
        matches!(self, Self::Group | Self::Metadata(_))
    }

    fn parse(name: &str) -> Option<Self> {
        match name {
            "hostname" => Some(Self::Hostname),
            "workspace" => Some(Self::Workspace),
            "tab" => Some(Self::Tab),
            "pane" => Some(Self::Pane),
            "terminal_title" => Some(Self::TerminalTitle),
            "group" => Some(Self::Group),
            _ => {
                let key = name.strip_prefix('$')?;
                let valid = !key.is_empty()
                    && key.len() <= 32
                    && key
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'));
                valid.then(|| Self::Metadata(key.to_string()))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowTitlePart {
    Literal(String),
    Token(WindowTitleToken),
}

/// Parsed `ui.window_title` format string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowTitleTemplate {
    parts: Vec<WindowTitlePart>,
}

impl WindowTitleTemplate {
    /// Parses a window title format. An empty format disables outer window
    /// titles and parses to `Ok(None)`.
    pub fn parse(template: &str) -> Result<Option<Self>, String> {
        if template.is_empty() {
            return Ok(None);
        }

        let mut parts = Vec::new();
        let mut literal = String::new();
        let mut chars = template.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '{' if chars.peek() == Some(&'{') => {
                    chars.next();
                    literal.push('{');
                }
                '}' if chars.peek() == Some(&'}') => {
                    chars.next();
                    literal.push('}');
                }
                '{' => {
                    let mut name = String::new();
                    let mut closed = false;
                    for ch in chars.by_ref() {
                        if ch == '}' {
                            closed = true;
                            break;
                        }
                        name.push(ch);
                    }
                    if !closed {
                        return Err("has an unclosed '{'".to_string());
                    }
                    let Some(token) = WindowTitleToken::parse(name.trim()) else {
                        return Err(format!("has unknown token '{{{name}}}'"));
                    };
                    if !literal.is_empty() {
                        parts.push(WindowTitlePart::Literal(std::mem::take(&mut literal)));
                    }
                    parts.push(WindowTitlePart::Token(token));
                }
                '}' => return Err("has an unmatched '}'".to_string()),
                _ => literal.push(ch),
            }
        }
        if !literal.is_empty() {
            parts.push(WindowTitlePart::Literal(literal));
        }

        Ok((!parts.is_empty()).then_some(Self { parts }))
    }

    #[cfg(test)]
    pub fn parts(&self) -> &[WindowTitlePart] {
        &self.parts
    }

    pub fn uses(&self, token: &WindowTitleToken) -> bool {
        self.parts
            .iter()
            .any(|part| matches!(part, WindowTitlePart::Token(other) if other == token))
    }

    /// Renders the template, resolving each token with `resolve`.
    ///
    /// A literal between two tokens is a separator. An empty `{group}` or `{$name}` drops
    /// together with the separator before it (the last pending separator wins); the
    /// other tokens always count as rendered, even when empty, so templates that only
    /// use them render exactly as before. Text
    /// before the first token and after the last one always stays, so
    /// `herdr · {group} · {workspace} · {$stage}` renders `herdr · w3` outside a group
    /// and task, and `[{pane}]` still renders `[]`. A bracket that wraps a dropped token
    /// goes with it: `{workspace} [{$stage}]` renders `w3`, not `w3]`.
    pub fn render(&self, mut resolve: impl FnMut(&WindowTitleToken, &mut String)) -> String {
        let first_token = self
            .parts
            .iter()
            .position(|part| matches!(part, WindowTitlePart::Token(_)));
        let last_token = self
            .parts
            .iter()
            .rposition(|part| matches!(part, WindowTitlePart::Token(_)));
        let mut title = String::new();
        let mut rendered_token = false;
        let mut separator: Option<&str> = None;
        let mut value = String::new();
        // The closing bracket owed by a dropped token, stripped from the next literal.
        let mut drop_closer: Option<char> = None;
        for (index, part) in self.parts.iter().enumerate() {
            match part {
                WindowTitlePart::Literal(literal) => {
                    let literal = match drop_closer.take() {
                        Some(closer) => literal.strip_prefix(closer).unwrap_or(literal),
                        None => literal.as_str(),
                    };
                    let outside = first_token.is_none_or(|first| index < first)
                        || last_token.is_none_or(|last| index > last);
                    if outside {
                        title.push_str(literal);
                    } else {
                        separator = Some(literal);
                    }
                }
                WindowTitlePart::Token(token) => {
                    value.clear();
                    resolve(token, &mut value);
                    // Only the optional tokens drop with their separator; the
                    // original tokens keep their literal text even when empty, so
                    // existing templates render exactly as before.
                    if value.is_empty() && token.is_optional() {
                        drop_closer = match separator {
                            Some(pending) => {
                                let opener = pending.chars().last();
                                let closer = opener.and_then(closing_bracket);
                                if let Some(opener) = opener.filter(|_| closer.is_some()) {
                                    // the opener may be multibyte (« “): cut by its UTF-8 length
                                    separator = Some(&pending[..pending.len() - opener.len_utf8()]);
                                }
                                closer
                            }
                            None if !rendered_token => {
                                let closer = title.chars().last().and_then(closing_bracket);
                                if closer.is_some() {
                                    title.pop();
                                }
                                closer
                            }
                            None => None,
                        };
                        continue;
                    }
                    if rendered_token {
                        title.push_str(separator.unwrap_or_default());
                    }
                    separator = None;
                    title.push_str(&value);
                    rendered_token = true;
                }
            }
        }
        title
    }
}

fn closing_bracket(opening: char) -> Option<char> {
    match opening {
        '[' => Some(']'),
        '(' => Some(')'),
        '{' => Some('}'),
        '<' => Some('>'),
        '«' => Some('»'),
        '“' => Some('”'),
        _ => None,
    }
}

pub(crate) fn window_title_diagnostics(template: &str) -> Option<String> {
    WindowTitleTemplate::parse(template)
        .err()
        .map(|err| format!("ui.window_title {err}; leaving the outer terminal title alone"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tokens_literals_and_escapes() {
        let template = WindowTitleTemplate::parse("{hostname}: {workspace} {{a}}")
            .expect("parse")
            .expect("template");

        assert_eq!(
            template.parts(),
            [
                WindowTitlePart::Token(WindowTitleToken::Hostname),
                WindowTitlePart::Literal(": ".into()),
                WindowTitlePart::Token(WindowTitleToken::Workspace),
                WindowTitlePart::Literal(" {a}".into()),
            ]
        );
        assert!(template.uses(&WindowTitleToken::Hostname));
        assert!(!template.uses(&WindowTitleToken::TerminalTitle));
    }

    #[test]
    fn parses_group_and_metadata_tokens() {
        let template = WindowTitleTemplate::parse("{group}:{$stage}:{ $wip-1 }")
            .expect("parse")
            .expect("template");
        assert_eq!(
            template.parts(),
            [
                WindowTitlePart::Token(WindowTitleToken::Group),
                WindowTitlePart::Literal(":".into()),
                WindowTitlePart::Token(WindowTitleToken::Metadata("stage".into())),
                WindowTitlePart::Literal(":".into()),
                WindowTitlePart::Token(WindowTitleToken::Metadata("wip-1".into())),
            ]
        );
        for bad in ["{$}", "{$bad.name}", "{stage}"] {
            assert!(window_title_diagnostics(bad).is_some(), "{bad} should fail");
        }
    }

    fn render_with(template: &str, values: &[(&str, &str)]) -> String {
        WindowTitleTemplate::parse(template)
            .expect("parse")
            .expect("template")
            .render(|token, out| {
                let name = match token {
                    WindowTitleToken::Group => "group".to_string(),
                    WindowTitleToken::Workspace => "workspace".to_string(),
                    WindowTitleToken::Pane => "pane".to_string(),
                    WindowTitleToken::Metadata(key) => format!("${key}"),
                    other => format!("{other:?}"),
                };
                if let Some((_, value)) = values.iter().find(|(key, _)| *key == name) {
                    out.push_str(value);
                }
            })
    }

    #[test]
    fn empty_tokens_drop_with_their_separator() {
        let template = "herdr · {group} · {workspace} · {$stage}";
        assert_eq!(render_with(template, &[("workspace", "w3")]), "herdr · w3");
        assert_eq!(
            render_with(template, &[("group", "env"), ("workspace", "w3")]),
            "herdr · env · w3"
        );
        assert_eq!(
            render_with(template, &[("workspace", "w3"), ("$stage", "build")]),
            "herdr · w3 · build"
        );
        assert_eq!(
            render_with(
                template,
                &[("group", "env"), ("workspace", "w3"), ("$stage", "build")]
            ),
            "herdr · env · w3 · build"
        );
        assert_eq!(
            render_with("{group} / {workspace}", &[("workspace", "w3")]),
            "w3"
        );
        assert_eq!(render_with("[{pane}]", &[]), "[]");
        assert_eq!(
            render_with("{workspace} [{$stage}]", &[("workspace", "w3")]),
            "w3"
        );
        assert_eq!(
            render_with(
                "{workspace} [{$stage}]",
                &[("workspace", "w3"), ("$stage", "build")]
            ),
            "w3 [build]"
        );
        assert_eq!(
            render_with(
                "{workspace} ({group}) · {pane}",
                &[("workspace", "w3"), ("pane", "p")]
            ),
            "w3 · p"
        );
        // multibyte openers (« “) drop whole, as separator or as leading literal
        assert_eq!(
            render_with("{workspace} «{$stage}»", &[("workspace", "w3")]),
            "w3"
        );
        assert_eq!(
            render_with("{workspace} “{$stage}”", &[("workspace", "w3")]),
            "w3"
        );
        assert_eq!(
            render_with(
                "{workspace} «{$stage}»",
                &[("workspace", "w3"), ("$stage", "build")]
            ),
            "w3 «build»"
        );
        assert_eq!(
            render_with("«{$stage}» {workspace}", &[("workspace", "w3")]),
            "w3"
        );
        assert_eq!(
            render_with("[{$stage}] {workspace}", &[("workspace", "w3")]),
            "w3"
        );
        assert_eq!(
            render_with(
                "[{$stage}] {workspace}",
                &[("workspace", "w3"), ("$stage", "b")]
            ),
            "[b] w3"
        );
        assert_eq!(
            render_with("{group}/{workspace}/{pane}", &[("group", "g")]),
            "g//"
        );
        assert_eq!(
            render_with(
                "W={workspace}|P={pane}|O={terminal_title}",
                &[("workspace", "w")]
            ),
            "W=w|P=|O="
        );
    }

    #[test]
    fn default_template_parses() {
        assert!(WindowTitleTemplate::parse(&default_window_title())
            .expect("parse")
            .is_some());
    }

    #[test]
    fn empty_template_disables_window_titles() {
        assert_eq!(WindowTitleTemplate::parse(""), Ok(None));
        assert!(window_title_diagnostics("").is_none());
    }

    #[test]
    fn invalid_templates_report_diagnostics() {
        assert!(window_title_diagnostics("{hostname")
            .expect("diagnostic")
            .contains("unclosed"));
        assert!(window_title_diagnostics("a } b")
            .expect("diagnostic")
            .contains("unmatched"));
        assert!(window_title_diagnostics("{session}")
            .expect("diagnostic")
            .contains("unknown token '{session}'"));
    }

    #[test]
    fn sanitizes_and_bounds_rendered_titles() {
        assert_eq!(
            sanitize_window_title_text("  herdr\u{1b} api\u{7}\n  ").as_deref(),
            Some("herdr api")
        );
        assert_eq!(sanitize_window_title_text("\u{7}\n"), None);
        assert_eq!(
            sanitize_window_title_text(&"x".repeat(MAX_WINDOW_TITLE_CHARS + 1))
                .expect("title")
                .chars()
                .count(),
            MAX_WINDOW_TITLE_CHARS
        );
    }

    #[test]
    fn token_names_tolerate_surrounding_whitespace() {
        let template = WindowTitleTemplate::parse("{ tab }")
            .expect("parse")
            .expect("template");

        assert_eq!(
            template.parts(),
            [WindowTitlePart::Token(WindowTitleToken::Tab)]
        );
    }
}
