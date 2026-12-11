use crate::utils::AbortSignal;
use std::fmt;

/// Semantic process exit codes for CLI, shell pipeline, and CI/CD integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AppExitCode {
    /// Normal completion (in `--schema` mode, stdout is guaranteed valid JSON).
    Ok = 0,
    /// Generic / unclassified runtime error.
    Runtime = 1,
    /// Invalid CLI arguments, configuration, or schema definition.
    InvalidInput = 2,
    /// Transient transport or upstream provider error (429 / 5xx / timeout).
    TransientNetwork = 3,
    /// Model output failed JSON / schema validation after retries exhausted.
    SchemaValidation = 4,
    /// Tool execution failed, timed out, hit `max_tool_rounds`, or was declined.
    ToolFailed = 5,
    /// Interrupted by user signal (Ctrl+C / SIGINT).
    Interrupted = 130,
}

impl AppExitCode {
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn into_process_exit_code(self) -> std::process::ExitCode {
        std::process::ExitCode::from(self.as_u8())
    }
}

/// Error wrapper carrying an explicit [`AppExitCode`] through `anyhow::Error` chains.
#[derive(Debug)]
pub struct CodedError {
    pub code: AppExitCode,
    pub source: Option<anyhow::Error>,
    pub silent: bool,
}

impl CodedError {
    pub fn new(code: AppExitCode, err: impl Into<anyhow::Error>) -> Self {
        Self {
            code,
            source: Some(err.into()),
            silent: false,
        }
    }

    pub fn silent(code: AppExitCode) -> Self {
        Self {
            code,
            source: None,
            silent: true,
        }
    }
}

impl fmt::Display for CodedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.source {
            Some(err) => write!(f, "{err}"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for CodedError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_deref().and_then(|e| e.source())
    }
}

pub fn coded_err(code: AppExitCode, err: impl Into<anyhow::Error>) -> anyhow::Error {
    anyhow::Error::new(CodedError::new(code, err))
}

pub fn silent_exit_err(code: AppExitCode) -> anyhow::Error {
    anyhow::Error::new(CodedError::silent(code))
}

/// Classify a top-level `anyhow::Error` into `(AppExitCode, silent)`.
///
/// Priority:
/// 1. Explicit [`CodedError`] anywhere in the error chain.
/// 2. Active [`AbortSignal`] or explicit abort sentinel (`Aborted.` / `Aborted!`) -> `130`.
/// 3. Transient network/provider errors via `is_transient` -> `3`.
/// 4. Fallback -> `1`.
pub fn classify_error(
    err: &anyhow::Error,
    abort_signal: Option<&AbortSignal>,
    is_transient: fn(&anyhow::Error) -> bool,
) -> (AppExitCode, bool) {
    if let Some(coded) = err.chain().find_map(|c| c.downcast_ref::<CodedError>()) {
        return (coded.code, coded.silent);
    }
    if abort_signal.is_some_and(|sig| sig.aborted()) {
        return (AppExitCode::Interrupted, false);
    }
    let msg = format!("{err:#}");
    if msg == "Aborted." || msg == "Aborted!" {
        return (AppExitCode::Interrupted, false);
    }
    if is_transient(err) {
        return (AppExitCode::TransientNetwork, false);
    }
    (AppExitCode::Runtime, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::is_transient_error;
    use crate::utils::{create_abort_signal, pretty_error};
    use anyhow::anyhow;

    #[test]
    fn test_classify_coded_error_and_context_chain() {
        let err = coded_err(AppExitCode::InvalidInput, anyhow!("bad schema"))
            .context("failed to initialize CLI");
        let (code, silent) = classify_error(&err, None, is_transient_error);
        assert_eq!(code, AppExitCode::InvalidInput);
        assert!(!silent);

        let err4 = coded_err(AppExitCode::SchemaValidation, anyhow!("invalid json"));
        assert_eq!(
            classify_error(&err4, None, is_transient_error),
            (AppExitCode::SchemaValidation, false)
        );

        let err5 = coded_err(AppExitCode::ToolFailed, anyhow!("max rounds"));
        assert_eq!(
            classify_error(&err5, None, is_transient_error),
            (AppExitCode::ToolFailed, false)
        );
    }

    #[test]
    fn test_classify_silent_exit() {
        let err = silent_exit_err(AppExitCode::Runtime);
        let (code, silent) = classify_error(&err, None, is_transient_error);
        assert_eq!(code, AppExitCode::Runtime);
        assert!(silent);
    }

    #[test]
    fn test_classify_transient_error() {
        let err = anyhow!("HTTP status: 429 too many requests");
        let (code, silent) = classify_error(&err, None, is_transient_error);
        assert_eq!(code, AppExitCode::TransientNetwork);
        assert!(!silent);
    }

    #[test]
    fn test_classify_interrupted_signal_and_message() {
        let sig = create_abort_signal();
        sig.set_ctrlc();
        let err = anyhow!("anything");
        assert_eq!(
            classify_error(&err, Some(&sig), is_transient_error),
            (AppExitCode::Interrupted, false)
        );

        let abort_msg = anyhow!("Aborted!");
        assert_eq!(
            classify_error(&abort_msg, None, is_transient_error),
            (AppExitCode::Interrupted, false)
        );
    }

    #[test]
    fn test_classify_generic_runtime_fallback() {
        let err = anyhow!("unexpected failure");
        assert_eq!(
            classify_error(&err, None, is_transient_error),
            (AppExitCode::Runtime, false)
        );
    }

    #[test]
    fn test_coded_error_preserves_pretty_error_without_duplication() {
        let inner = anyhow!("root cause").context("mid layer");
        let wrapped = coded_err(AppExitCode::InvalidInput, inner);
        let rendered = pretty_error(&wrapped);
        assert!(rendered.contains("Error: mid layer"));
        assert!(rendered.contains("root cause"));
        assert_eq!(rendered.matches("root cause").count(), 1);
    }
}
