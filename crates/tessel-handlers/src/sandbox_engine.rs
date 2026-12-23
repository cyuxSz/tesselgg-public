#![forbid(unsafe_code)]
use anyhow::{bail, Result};
use rhai::{Engine, Scope};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

pub const MAX_SCRIPT_BYTES: usize = 32 * 1024;
pub const MAX_RHAI_OPERATIONS: u64 = 50_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SandboxedAction {
    AddArg(String),
    SetEnv { key: String, value: String },
    PatchIni { rel_file: String, section: String, key: String, value: String },
}

#[derive(Debug, Clone, Copy)]
pub struct SeatScriptContext { pub seat_index: i64, pub total_players: i64, pub width: i64, pub height: i64 }

fn is_safe_ini_rel(rel: &str) -> bool {
    let t = rel.trim();
    !t.is_empty() && t.len() <= 128 && !t.starts_with(['/', '\\']) && !t.contains("..") && !t.contains(':') && !t.contains('\0')
}

pub fn run_handler_script_sandboxed(script: &str, ctx: SeatScriptContext) -> Result<Vec<SandboxedAction>> {
    if script.len() > MAX_SCRIPT_BYTES { bail!("Script excede 32 KiB."); }
    let actions: Arc<Mutex<Vec<SandboxedAction>>> = Arc::new(Mutex::new(Vec::new()));
    let mut engine = Engine::new_raw();
    engine.set_max_operations(MAX_RHAI_OPERATIONS);
    engine.set_max_expr_depths(24, 16);
    engine.set_max_string_size(4096);
    engine.set_max_array_size(128);
    engine.set_max_call_levels(16);

    let a1 = Arc::clone(&actions);
    engine.register_fn("add_arg", move |arg: &str| {
        if !arg.chars().any(|c| matches!(c, '\0' | '\n' | '\r' | '|' | '&' | ';' | '`')) {
            if let Ok(mut l) = a1.lock() { if l.len() < 64 { l.push(SandboxedAction::AddArg(arg.into())); } }
        }
    });
    let a2 = Arc::clone(&actions);
    engine.register_fn("set_env", move |key: &str, value: &str| {
        if !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !value.contains('\0') {
            if let Ok(mut l) = a2.lock() { if l.len() < 64 { l.push(SandboxedAction::SetEnv { key: key.into(), value: value.into() }); } }
        }
    });
    let a3 = Arc::clone(&actions);
    engine.register_fn("patch_ini", move |rel: &str, sec: &str, k: &str, v: &str| {
        if is_safe_ini_rel(rel) && !sec.contains('\n') && !k.contains('\n') && !v.contains('\n') {
            if let Ok(mut l) = a3.lock() { if l.len() < 64 { l.push(SandboxedAction::PatchIni { rel_file: rel.trim().into(), section: sec.trim().into(), key: k.trim().into(), value: v.trim().into() }); } }
        }
    });

    let mut scope = Scope::new();
    scope.push_constant("SEAT", ctx.seat_index);
    scope.push_constant("PLAYERS", ctx.total_players);
    scope.push_constant("WIDTH", ctx.width);
    scope.push_constant("HEIGHT", ctx.height);
    engine.run_with_scope(&mut scope, script).map_err(|e| anyhow::anyhow!("Sandbox Rhai: {e}"))?;
    Ok(actions.lock().map(|g| g.clone()).unwrap_or_default())
}
