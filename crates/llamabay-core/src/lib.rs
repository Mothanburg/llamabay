//! Core domain engine for LlamaBay.

rust_i18n::i18n!("../../locales", fallback = "en");

pub mod binary;
pub mod catalog;
pub mod command;
pub mod gguf;
pub mod i18n;
pub mod introspect;
pub mod overlay;
pub mod plan;
pub mod runner;
pub mod state;
pub mod validator;

pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
