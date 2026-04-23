use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::model::HarbourProject;

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

pub fn load_project(mkp_path: &Path) -> Result<HarbourProject> {
    let mut state = ParseState {
        proj: HarbourProject::new(),
        vars: HashMap::new(),
        visited: HashSet::new(),
    };

    parse_file(mkp_path, &mut state)?;

    if state.proj.name.is_empty() {
        state.proj.name = mkp_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("harbour_app")
            .to_string();
    }

    Ok(state.proj)
}

// ---------------------------------------------------------------------------
// Internal parse state (shared across inherited files)
// ---------------------------------------------------------------------------

struct ParseState {
    proj: HarbourProject,
    /// @VARIABLE definitions accumulated while parsing
    vars: HashMap<String, String>,
    visited: HashSet<PathBuf>,
}

// ---------------------------------------------------------------------------
// Core parser
// ---------------------------------------------------------------------------

fn parse_file(path: &Path, state: &mut ParseState) -> Result<()> {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if !state.visited.insert(canonical) {
        return Ok(());
    }

    let base_dir = path.parent().unwrap_or(Path::new("."));
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read '{}'", path.display()))?;

    let lines = join_continuations(&content);
    let mut in_sources = false;

    for raw in lines.lines() {
        let line = raw.trim();

        // blank or comment
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // [SECTION] / [END]
        if line.starts_with('[') && line.ends_with(']') {
            let name = &line[1..line.len() - 1];
            in_sources = name.eq_ignore_ascii_case("SOURCES");
            continue;
        }

        // predicates — strip the ?[COND] wrapper and parse the TRUE branch
        if line.starts_with('?') {
            if let Some(inner) = predicate_true_branch(line) {
                // recurse with just the true-branch content
                let synthetic = format!("__predicate__ = placeholder\n{inner}");
                let tmp_lines = join_continuations(&synthetic);
                for tl in tmp_lines.lines().skip(1) {
                    dispatch_directive(tl.trim(), base_dir, state, in_sources)?;
                }
            }
            continue;
        }

        dispatch_directive(line, base_dir, state, in_sources)?;
    }

    Ok(())
}

/// Route a single non-blank, non-comment line to the right handler.
fn dispatch_directive(
    line: &str,
    base_dir: &Path,
    state: &mut ParseState,
    in_sources: bool,
) -> Result<()> {
    // inherit / include
    if let Some(rest) = line.strip_prefix("inherit ")
        .or_else(|| line.strip_prefix("include "))
    {
        let target = resolve_path(rest.trim(), base_dir);
        if target.exists() {
            parse_file(&target, state)?;
        }
        return Ok(());
    }

    // @VAR = value  (variable definition)
    if let Some(rest) = line.strip_prefix('@') {
        if let Some(eq) = rest.find('=') {
            let key = rest[..eq].trim().to_ascii_uppercase();
            let raw = rest[eq + 1..].trim();
            let val = expand(raw, &state.vars);
            if matches!(key.as_str(), "HARBOUR" | "HARBOUR_EXE" | "HB_PATH") {
                state.proj.harbour_exe = val.clone();
            }
            state.vars.insert(key, val);
        }
        return Ok(());
    }

    // Content inside [SOURCES] section
    if in_sources {
        // skip blank / comment (already filtered, but guard against predicates here)
        let token = line.split_whitespace().next().unwrap_or(line);
        let lower = token.to_ascii_lowercase();

        if lower.ends_with(".prg") {
            state.proj.prg_sources.push(resolve_to_string(token, base_dir));
        } else if lower.ends_with(".mks") {
            let mks = resolve_path(token, base_dir);
            if mks.exists() {
                let srcs = parse_mks(&mks)?;
                state.proj.scattered_sources.extend(srcs);
            }
        }
        // .c / .cpp handled by CMake directly — not needed for the harbour rule
        return Ok(());
    }

    // --directive=value
    if let Some(rest) = line.strip_prefix("--") {
        let (key, raw_val) = split_directive(rest);
        let val = expand(&raw_val, &state.vars);

        match key.as_str() {
            "projectname" => state.proj.name = val,
            "includedir" => {
                if !val.is_empty() {
                    // A single --includedir may expand to multiple space-separated paths
                    for part in val.split_whitespace() {
                        state.proj.include_dirs.push(resolve_to_string(part, base_dir));
                    }
                }
            }
            "lib" => {
                if !val.is_empty() {
                    // @HARBOUR_LIBS expands to multiple lib names
                    for part in val.split_whitespace() {
                        state.proj.libs.push(part.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// MKS parser
// ---------------------------------------------------------------------------

pub fn parse_mks(path: &Path) -> Result<Vec<String>> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read '{}'", path.display()))?;

    Ok(content
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.to_string())
        .collect())
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Joins lines that end with `\` (Makefile-style line continuation).
fn join_continuations(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut buf = String::new();

    for line in content.lines() {
        if line.ends_with('\\') {
            buf.push_str(&line[..line.len() - 1]);
            buf.push(' ');
        } else {
            buf.push_str(line);
            out.push_str(&buf);
            out.push('\n');
            buf.clear();
        }
    }
    if !buf.is_empty() {
        out.push_str(&buf);
    }
    out
}

/// Replace `@VARIABLE` references with their known values.
fn expand(raw: &str, vars: &HashMap<String, String>) -> String {
    let mut result = raw.to_string();
    // Longest keys first to avoid partial replacements
    let mut keys: Vec<&String> = vars.keys().collect();
    keys.sort_by(|a, b| b.len().cmp(&a.len()));

    for key in keys {
        let marker = format!("@{key}");
        if result.contains(&marker) {
            result = result.replace(&marker, vars.get(key).map(|s| s.as_str()).unwrap_or(""));
        }
    }
    result
}

/// Split `key=value` or `key value` from a directive tail (without leading `--`).
fn split_directive(rest: &str) -> (String, String) {
    if let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim().to_ascii_lowercase();
        let val = rest[eq + 1..].trim().to_string();
        (key, val)
    } else {
        let mut parts = rest.splitn(2, ' ');
        let key = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let val = parts.next().unwrap_or("").trim().to_string();
        (key, val)
    }
}

/// Extract the true-branch content from a predicate line `?[COND]content:alt`.
/// Returns `None` if the line can't be parsed as a predicate.
fn predicate_true_branch(line: &str) -> Option<&str> {
    // Format: ?[CONDITION]true_content:false_content
    let rest = line.strip_prefix('?')?;
    let close = rest.find(']')?;
    let after_cond = &rest[close + 1..];
    // true branch is everything before the last `:`
    let colon = after_cond.rfind(':')?;
    Some(after_cond[..colon].trim())
}

fn resolve_path(rel: &str, base: &Path) -> PathBuf {
    let p = Path::new(rel);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        let joined = base.join(rel);
        joined.canonicalize().unwrap_or(joined)
    }
}

fn resolve_to_string(rel: &str, base: &Path) -> String {
    resolve_path(rel, base).to_string_lossy().into_owned()
}
