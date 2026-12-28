//! Immutable [`LaunchPlan`] unifying path resolution, command building, secret redaction,
//! endpoint derivation, validation, and runtime snapshot isolation.

use std::path::PathBuf;

use crate::binary::{BinaryInfo, BinaryMode};
use crate::catalog::{Catalog, ParamValues};
use crate::command::{
    EndpointInfo, build_argv, endpoint_from_effective, format_command_bash,
    format_command_powershell,
};
use crate::runner::LaunchRequest;
use crate::state::is_secret_flag;
use crate::validator::{ValidateOptions, ValidationReport, expand_tilde, validate_launch};

/// Redaction placeholder used in masked command previews and default copies.
pub const REDACTED_VALUE: &str = "***";

/// Immutable, self-consistent snapshot of a server launch configuration.
///
/// Preview, pre-launch validation, actual process execution, `/health` polling, and live API
/// endpoints all derive from the same `LaunchPlan`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub binary: BinaryInfo,
    pub working_dir: PathBuf,
    pub argv: Vec<String>,
    pub redacted_argv: Vec<String>,
    pub command_bash_redacted: String,
    pub command_powershell_redacted: String,
    pub command_bash_full: String,
    pub command_powershell_full: String,
    pub endpoint: EndpointInfo,
    pub validation: ValidationReport,
    pub has_secrets: bool,
    health_key: Option<String>,
}

impl LaunchPlan {
    /// Build a complete `LaunchPlan` from current launcher settings, catalog, and parameter values.
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        probed_binary: Option<&BinaryInfo>,
        executable_input: &str,
        subcommand_override: Option<&str>,
        working_dir_input: &str,
        catalog: &Catalog,
        values: &ParamValues,
        extra_args: &str,
        validate_opts: ValidateOptions,
    ) -> Self {
        let working_dir = resolve_working_dir(working_dir_input);
        let binary = probed_binary.cloned().unwrap_or_else(|| {
            let trimmed = executable_input.trim();
            let exe_path = if trimmed.is_empty() {
                PathBuf::from("llama-server")
            } else {
                expand_tilde(trimmed)
            };
            let mode = match subcommand_override {
                Some(s) if !s.trim().is_empty() && !s.eq_ignore_ascii_case("none") => {
                    BinaryMode::UnifiedSubcommand(s.trim().to_string())
                }
                _ => BinaryMode::Standalone,
            };
            BinaryInfo {
                executable: exe_path,
                mode,
                version_raw: String::new(),
                version_short: String::new(),
            }
        });

        let (effective, _) = crate::command::effective_values(catalog, values, extra_args);
        let endpoint = endpoint_from_effective(&effective, catalog);
        let health_key = effective
            .get("--api-key")
            .and_then(|v| v.as_str())
            .and_then(|s| s.split(',').map(str::trim).find(|s| !s.is_empty()))
            .map(String::from)
            .or_else(|| {
                if !validate_opts.check_paths
                    || !endpoint
                        .host
                        .trim_matches(['[', ']'])
                        .parse::<std::net::IpAddr>()
                        .is_ok_and(|ip| ip.is_loopback())
                {
                    return None;
                }
                let file = effective.get("--api-key-file")?.as_str()?;
                let path = crate::validator::resolve_relative(file, &working_dir);
                if !path.is_file() {
                    return None;
                }
                use std::io::Read;
                let mut keys = String::new();
                std::fs::File::open(path)
                    .ok()?
                    .take(65536)
                    .read_to_string(&mut keys)
                    .ok()?;
                keys.lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty() && !line.starts_with('#'))
                    .map(String::from)
            });
        let validation = validate_launch(
            executable_input,
            working_dir_input,
            catalog,
            values,
            extra_args,
            validate_opts,
        );

        let (
            argv,
            redacted_argv,
            has_secrets,
            command_bash_redacted,
            command_powershell_redacted,
            command_bash_full,
            command_powershell_full,
        ) = match build_argv(&binary, catalog, values, extra_args) {
            Ok(raw_argv) => {
                let (masked, secrets_present) = redact_argv(&raw_argv, catalog);
                let bash_redacted = format_command_bash(&masked);
                let ps_redacted = format_command_powershell(&masked);
                let bash_full = format_command_bash(&raw_argv);
                let ps_full = format_command_powershell(&raw_argv);
                (
                    raw_argv,
                    masked,
                    secrets_present,
                    bash_redacted,
                    ps_redacted,
                    bash_full,
                    ps_full,
                )
            }
            Err(err) => {
                let msg = format!("# {}", err.message);
                (
                    Vec::new(),
                    Vec::new(),
                    false,
                    msg.clone(),
                    msg.clone(),
                    msg.clone(),
                    msg,
                )
            }
        };

        Self {
            binary,
            working_dir,
            argv,
            redacted_argv,
            command_bash_redacted,
            command_powershell_redacted,
            command_bash_full,
            command_powershell_full,
            endpoint,
            validation,
            health_key,
            has_secrets,
        }
    }

    /// Replace only the validation report (e.g. after debounced background path/port validation).
    pub fn with_validation(mut self, validation: ValidationReport) -> Self {
        self.validation = validation;
        self
    }

    /// Construct a [`LaunchRequest`] directly from this immutable plan snapshot.
    pub fn to_launch_request(&self) -> LaunchRequest {
        let mut req = LaunchRequest::new(self.argv.clone());
        if !self.working_dir.as_os_str().is_empty() {
            req.working_dir = Some(self.working_dir.clone());
        }
        req.health_key = self.health_key.clone();
        req.health_url = Some(self.endpoint.health_url.clone());
        req.web_url = Some(self.endpoint.web_url.clone());
        req
    }
}

/// Resolve the effective working directory, expanding leading `~/`.
pub fn resolve_working_dir(working_dir_input: &str) -> PathBuf {
    let trimmed = working_dir_input.trim();
    if trimmed.is_empty() {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    } else {
        expand_tilde(trimmed)
    }
}

/// Produce a redacted copy of `argv` with secret flag values replaced by `***`, plus a boolean
/// indicating whether any secret was masked.
pub fn redact_argv(argv: &[String], catalog: &Catalog) -> (Vec<String>, bool) {
    let mut out = Vec::with_capacity(argv.len());
    let mut has_secrets = false;
    let mut i = 0;

    while i < argv.len() {
        let tok = &argv[i];
        if i == 0 {
            out.push(tok.clone());
            i += 1;
            continue;
        }
        if tok.starts_with('-')
            && let Some((flag_part, _)) = tok.split_once('=')
            && is_secret_flag(flag_part, catalog)
        {
            out.push(format!("{flag_part}={REDACTED_VALUE}"));
            has_secrets = true;
            i += 1;
            continue;
        }
        if is_secret_flag(tok, catalog) {
            out.push(tok.clone());
            if i + 1 < argv.len() {
                out.push(REDACTED_VALUE.to_string());
                has_secrets = true;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        out.push(tok.clone());
        i += 1;
    }

    (out, has_secrets)
}
