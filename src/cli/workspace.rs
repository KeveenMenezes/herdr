use std::collections::HashMap;

use crate::api::schema::{
    GroupReportMetadataParams, Method, Request, WorkspaceCreateParams, WorkspaceRenameParams,
    WorkspaceReportMetadataParams, WorkspaceSetGroupParams,
};

pub(super) fn run_workspace_command(args: &[String]) -> std::io::Result<i32> {
    let Some(subcommand) = args.first().map(|arg| arg.as_str()) else {
        print_workspace_help();
        return Ok(2);
    };

    match subcommand {
        "list" => workspace_list(&args[1..]),
        "create" => workspace_create(&args[1..]),
        "get" => workspace_get(&args[1..]),
        "focus" => workspace_focus(&args[1..]),
        "rename" => workspace_rename(&args[1..]),
        "report-metadata" => workspace_report_metadata(&args[1..]),
        "set-group" => workspace_set_group(&args[1..]),
        "close" => workspace_close(&args[1..]),
        "help" | "--help" | "-h" => {
            print_workspace_help();
            Ok(0)
        }
        _ => {
            print_workspace_help();
            Ok(2)
        }
    }
}

fn workspace_list(args: &[String]) -> std::io::Result<i32> {
    if !args.is_empty() {
        eprintln!("usage: herdr workspace list");
        return Ok(2);
    }

    super::runtime::workspace_list()
}

fn workspace_create(args: &[String]) -> std::io::Result<i32> {
    let mut cwd = None;
    let mut focus = false;
    let mut label = None;
    let mut group = None;
    let mut env = HashMap::new();

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--cwd" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --cwd");
                    return Ok(2);
                };
                cwd = Some(value.clone());
                index += 2;
            }
            "--label" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --label");
                    return Ok(2);
                };
                label = Some(value.clone());
                index += 2;
            }
            "--group" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --group");
                    return Ok(2);
                };
                group = Some(value.clone());
                index += 2;
            }
            "--focus" => {
                focus = true;
                index += 1;
            }
            "--no-focus" => {
                focus = false;
                index += 1;
            }
            "--env" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("missing value for --env");
                    return Ok(2);
                };
                let (key, value) = match super::parse_env_assignment(value) {
                    Ok(pair) => pair,
                    Err(err) => {
                        eprintln!("{err}");
                        return Ok(2);
                    }
                };
                env.insert(key, value);
                index += 2;
            }
            other => {
                eprintln!("unknown option: {other}");
                return Ok(2);
            }
        }
    }

    let params = WorkspaceCreateParams {
        source_workspace_id: None,
        cwd,
        focus,
        label,
        env,
    };
    let Some(group) = group else {
        return super::runtime::workspace_create(params);
    };
    let group = match crate::workspace::normalize_group_name(&group) {
        Ok(group) => group,
        Err(message) => {
            eprintln!("{message}");
            return Ok(2);
        }
    };
    workspace_create_in_group(params, group)
}

/// `workspace.create` is a frozen endpoint method, so `--group` creates the
/// workspace and then joins it with `workspace.set_group`. When joining fails
/// (for example on a server without groups) the new workspace is closed again.
fn workspace_create_in_group(params: WorkspaceCreateParams, group: String) -> std::io::Result<i32> {
    let mut created = super::send_request(&Request {
        id: "cli:workspace:create".into(),
        method: Method::WorkspaceCreate(params),
    })?;
    if created.get("error").is_some() {
        return super::print_response(&created);
    }
    let Some(workspace_id) = created
        .pointer("/result/workspace/workspace_id")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
    else {
        return super::print_response(&created);
    };
    let grouped = super::send_request(&Request {
        id: "cli:workspace:set-group".into(),
        method: Method::WorkspaceSetGroup(WorkspaceSetGroupParams {
            workspace_id: workspace_id.clone(),
            group: Some(group),
        }),
    })?;
    if grouped.get("error").is_some() {
        let _ = super::send_request(&Request {
            id: "cli:workspace:close".into(),
            method: Method::WorkspaceClose(crate::api::schema::WorkspaceCloseParams {
                workspace_id,
                close_group: false,
            }),
        });
        return super::print_response(&grouped);
    }
    if let (Some(slot), Some(workspace)) = (
        created.pointer_mut("/result/workspace"),
        grouped.pointer("/result/workspace"),
    ) {
        *slot = workspace.clone();
    }
    super::print_response(&created)
}

fn workspace_get(args: &[String]) -> std::io::Result<i32> {
    let Some(raw_workspace_id) = args.first() else {
        eprintln!("usage: herdr workspace get <workspace_id>");
        return Ok(2);
    };
    if args.len() != 1 {
        eprintln!("usage: herdr workspace get <workspace_id>");
        return Ok(2);
    }

    super::runtime::workspace_get(super::normalize_workspace_id(raw_workspace_id))
}

fn workspace_focus(args: &[String]) -> std::io::Result<i32> {
    let Some(raw_workspace_id) = args.first() else {
        eprintln!("usage: herdr workspace focus <workspace_id>");
        return Ok(2);
    };
    if args.len() != 1 {
        eprintln!("usage: herdr workspace focus <workspace_id>");
        return Ok(2);
    }

    super::runtime::workspace_focus(super::normalize_workspace_id(raw_workspace_id))
}

fn workspace_rename(args: &[String]) -> std::io::Result<i32> {
    if args.len() < 2 {
        eprintln!("usage: herdr workspace rename <workspace_id> <label>");
        return Ok(2);
    }

    super::runtime::workspace_rename(WorkspaceRenameParams {
        workspace_id: super::normalize_workspace_id(&args[0]),
        label: args[1..].join(" "),
    })
}

fn workspace_report_metadata(args: &[String]) -> std::io::Result<i32> {
    let Some(raw_workspace_id) = args.first() else {
        eprintln!("usage: herdr workspace report-metadata <workspace_id> --source ID [--token NAME=VALUE] [--clear-token NAME] [--seq N] [--ttl-ms N]");
        return Ok(2);
    };
    let report = match parse_metadata_report(&args[1..])? {
        Ok(report) => report,
        Err(code) => return Ok(code),
    };
    super::send_ok_request(Method::WorkspaceReportMetadata(
        WorkspaceReportMetadataParams {
            workspace_id: super::normalize_workspace_id(raw_workspace_id),
            source: report.source,
            tokens: report.tokens,
            seq: report.seq,
            ttl_ms: report.ttl_ms,
        },
    ))
}

/// Flags shared by the workspace and group `report-metadata` commands.
struct MetadataReport {
    source: String,
    tokens: HashMap<String, Option<String>>,
    seq: Option<u64>,
    ttl_ms: Option<u64>,
}

/// Parses `--source`, `--token`, `--clear-token`, `--seq` and `--ttl-ms`;
/// `Err(code)` means a usage error was already printed.
fn parse_metadata_report(args: &[String]) -> std::io::Result<Result<MetadataReport, i32>> {
    let mut source = None;
    let mut tokens = HashMap::new();
    let mut seq = None;
    let mut ttl_ms = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        if !matches!(
            flag,
            "--source" | "--token" | "--clear-token" | "--seq" | "--ttl-ms"
        ) {
            eprintln!("unknown option: {flag}");
            return Ok(Err(2));
        }
        let Some(value) = args.get(index + 1) else {
            eprintln!("missing value for {flag}");
            return Ok(Err(2));
        };
        match flag {
            "--source" => source = Some(value.clone()),
            "--token" => match super::parse_token_assignment(value) {
                Ok((key, value)) => {
                    tokens.insert(key, value);
                }
                Err(message) => {
                    eprintln!("{message}");
                    return Ok(Err(2));
                }
            },
            "--clear-token" => {
                tokens.insert(value.clone(), None);
            }
            "--seq" => seq = Some(super::parse_u64_flag("--seq", value)?),
            _ => ttl_ms = Some(super::parse_u64_flag("--ttl-ms", value)?),
        }
        index += 2;
    }
    let Some(source) = source.filter(|source| !source.trim().is_empty()) else {
        eprintln!("missing required --source");
        return Ok(Err(2));
    };
    if tokens.is_empty() {
        eprintln!("missing token to set or clear");
        return Ok(Err(2));
    }
    Ok(Ok(MetadataReport {
        source,
        tokens,
        seq,
        ttl_ms,
    }))
}

pub(super) fn run_group_command(args: &[String]) -> std::io::Result<i32> {
    match args.first().map(String::as_str) {
        Some("list") if args.len() == 1 => super::runtime::print_method_response(
            "cli:group:list",
            Method::GroupList(Default::default()),
        ),
        Some("report-metadata") => group_report_metadata(&args[1..]),
        Some("help" | "--help" | "-h") => {
            print_group_help();
            Ok(0)
        }
        _ => {
            print_group_help();
            Ok(2)
        }
    }
}

fn group_report_metadata(args: &[String]) -> std::io::Result<i32> {
    let Some(group) = args.first() else {
        eprintln!("usage: herdr group report-metadata <NAME> --source ID [--token NAME=VALUE] [--clear-token NAME] [--seq N] [--ttl-ms N]");
        return Ok(2);
    };
    let report = match parse_metadata_report(&args[1..])? {
        Ok(report) => report,
        Err(code) => return Ok(code),
    };
    super::send_ok_request(Method::GroupReportMetadata(GroupReportMetadataParams {
        group: group.clone(),
        source: report.source,
        tokens: report.tokens,
        seq: report.seq,
        ttl_ms: report.ttl_ms,
    }))
}

fn print_group_help() {
    eprintln!("herdr group commands:");
    eprintln!("  herdr group list");
    eprintln!("  herdr group report-metadata <NAME> --source ID [--token NAME=VALUE] [--clear-token NAME] [--seq N] [--ttl-ms N]");
}

fn workspace_set_group(args: &[String]) -> std::io::Result<i32> {
    const USAGE: &str = "usage: herdr workspace set-group <workspace_id> <NAME|--clear>";
    let (raw_workspace_id, group) = match args {
        [workspace_id, flag] if flag == "--clear" => (workspace_id, None),
        [workspace_id, name] if !name.starts_with("--") => (workspace_id, Some(name.clone())),
        _ => {
            eprintln!("{USAGE}");
            return Ok(2);
        }
    };
    super::runtime::print_method_response(
        "cli:workspace:set-group",
        Method::WorkspaceSetGroup(WorkspaceSetGroupParams {
            workspace_id: super::normalize_workspace_id(raw_workspace_id),
            group,
        }),
    )
}

fn workspace_close(args: &[String]) -> std::io::Result<i32> {
    let (raw_workspace_id, close_group) = match args {
        [workspace_id] => (workspace_id, false),
        [workspace_id, flag] if flag == "--group" => (workspace_id, true),
        _ => {
            eprintln!("usage: herdr workspace close <workspace_id> [--group]");
            return Ok(2);
        }
    };

    super::runtime::workspace_close(crate::api::schema::WorkspaceCloseParams {
        workspace_id: super::normalize_workspace_id(raw_workspace_id),
        close_group,
    })
}

fn print_workspace_help() {
    eprintln!("herdr workspace commands:");
    eprintln!("  herdr workspace list");
    eprintln!("  herdr workspace create [--cwd PATH] [--label TEXT] [--group NAME] [--env KEY=VALUE] [--focus] [--no-focus]");
    eprintln!("  herdr workspace get <workspace_id>");
    eprintln!("  herdr workspace focus <workspace_id>");
    eprintln!("  herdr workspace rename <workspace_id> <label>");
    eprintln!("  herdr workspace report-metadata <workspace_id> --source ID [--token NAME=VALUE] [--clear-token NAME] [--seq N] [--ttl-ms N]");
    eprintln!("  herdr workspace set-group <workspace_id> <NAME|--clear>");
    eprintln!("  herdr workspace close <workspace_id> [--group]");
}
