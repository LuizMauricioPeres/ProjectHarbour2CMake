use std::collections::HashSet;
use std::path::Path;

use crate::model::HarbourProject;

pub fn generate(proj: &HarbourProject) -> String {
    let mut out = String::with_capacity(4096);

    emit_header(&mut out, proj);
    emit_include_directories(&mut out, proj);
    emit_harbour_compile_rule(&mut out, proj);
    emit_scattered_sources(&mut out);
    emit_link_libraries(&mut out, proj);

    out
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

fn emit_header(out: &mut String, proj: &HarbourProject) {
    out.push_str("cmake_minimum_required(VERSION 3.15)\n\n");

    section(out, "Project");
    out.push_str(&format!("project({} LANGUAGES C)\n\n", proj.name));
    out.push_str("set(CMAKE_C_STANDARD 11)\n");
    out.push_str("set(CMAKE_C_STANDARD_REQUIRED ON)\n\n");

    // HARBOUR_ROOT guard
    out.push_str("if(NOT HARBOUR_ROOT)\n");
    out.push_str("    set(HARBOUR_ROOT \"$ENV{HARBOUR_ROOT}\")\n");
    out.push_str("endif()\n");
    out.push_str("if(NOT HARBOUR_ROOT)\n");
    out.push_str(
        "    message(FATAL_ERROR \"HARBOUR_ROOT is not set. \
         Pass -DHARBOUR_ROOT=<path> or export the env var.\")\n",
    );
    out.push_str("endif()\n\n");

    out.push_str(&format!(
        "set(HARBOUR_EXE \"{}\" CACHE FILEPATH \
         \"Path to the Harbour compiler executable\")\n\n",
        proj.harbour_exe
    ));
}

fn emit_include_directories(out: &mut String, proj: &HarbourProject) {
    section(out, "INCLUDE_DIRECTORIES");

    // ${HARBOUR_ROOT}/include is always first
    let includes = dedup(
        std::iter::once("${HARBOUR_ROOT}/include".to_string())
            .chain(proj.include_dirs.iter().cloned()),
    );

    out.push_str("set(ALL_I_PATHS\n");
    for inc in &includes {
        out.push_str(&format!("    \"{inc}\"\n"));
    }
    out.push_str(")\n\n");
}

fn emit_harbour_compile_rule(out: &mut String, proj: &HarbourProject) {
    section(out, "HARBOUR_COMPILE_RULE");

    // Build -I flags from ALL_I_PATHS
    out.push_str("set(_HB_IFLAGS \"\")\n");
    out.push_str("foreach(_d ${ALL_I_PATHS})\n");
    out.push_str("    list(APPEND _HB_IFLAGS \"-I${_d}\")\n");
    out.push_str("endforeach()\n\n");

    out.push_str("set(HARBOUR_GENERATED_C \"\")\n\n");

    let all_prg: Vec<String> = dedup(
        proj.prg_sources
            .iter()
            .chain(proj.scattered_sources.iter())
            .cloned(),
    );

    if all_prg.is_empty() {
        out.push_str(
            "# WARNING: No .prg sources found — \
             add them manually or check SOURCES sections in your .mkp.\n\n",
        );
        return;
    }

    for prg in &all_prg {
        let stem = Path::new(prg)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");

        out.push_str("add_custom_command(\n");
        out.push_str(&format!(
            "    OUTPUT  \"${{CMAKE_CURRENT_BINARY_DIR}}/{stem}.c\"\n"
        ));
        out.push_str("    COMMAND \"${HARBOUR_EXE}\"\n");
        out.push_str(&format!("            \"{prg}\"\n"));
        out.push_str(&format!(
            "            -o\"${{CMAKE_CURRENT_BINARY_DIR}}/{stem}.c\"\n"
        ));
        out.push_str("            ${_HB_IFLAGS}\n");
        out.push_str(&format!("    DEPENDS \"{prg}\"\n"));
        out.push_str(&format!(
            "    COMMENT \"Compiling Harbour source {stem}.prg\"\n"
        ));
        out.push_str("    VERBATIM\n");
        out.push_str(")\n");
        out.push_str(&format!(
            "list(APPEND HARBOUR_GENERATED_C \
             \"${{CMAKE_CURRENT_BINARY_DIR}}/{stem}.c\")\n\n"
        ));
    }
}

fn emit_scattered_sources(out: &mut String) {
    section(out, "SCATTERED_SOURCES — add_executable from generated C");
    out.push_str("add_executable(main_app ${HARBOUR_GENERATED_C})\n\n");
    out.push_str("target_include_directories(main_app PRIVATE ${ALL_I_PATHS})\n\n");
}

fn emit_link_libraries(out: &mut String, proj: &HarbourProject) {
    section(out, "LINK_LIBRARIES");

    let libs = dedup(proj.libs.iter().cloned());

    out.push_str("target_link_libraries(main_app PRIVATE\n");
    if libs.is_empty() {
        out.push_str("    # No libraries specified\n");
    } else {
        for lib in &libs {
            out.push_str(&format!("    {lib}\n"));
        }
    }
    out.push_str(")\n");
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn section(out: &mut String, title: &str) {
    let bar = "─".repeat(76usize.saturating_sub(title.len() + 4));
    out.push_str(&format!("# ── {title} {bar}\n"));
}

/// Deduplicate an iterator of strings, preserving first-occurrence order.
fn dedup<I: IntoIterator<Item = String>>(iter: I) -> Vec<String> {
    let mut seen = HashSet::new();
    iter.into_iter()
        .filter(|s| seen.insert(s.clone()))
        .collect()
}
