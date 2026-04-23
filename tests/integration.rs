use std::path::PathBuf;

use cmaker::{generator::generate, model::HarbourProject, parser::load_project};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

// ---------------------------------------------------------------------------
// Parser tests
// ---------------------------------------------------------------------------

#[test]
fn test_project_name_parsed() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    assert_eq!(proj.name, "MyHarbourApp");
}

#[test]
fn test_harbour_exe_from_at_variable() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    assert_eq!(proj.harbour_exe, "/usr/bin/hbcc");
}

#[test]
fn test_direct_include_dirs_parsed() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    assert!(
        proj.include_dirs.iter().any(|d| d.contains("include")),
        "expected at least one include dir, got: {:?}",
        proj.include_dirs
    );
}

#[test]
fn test_inherited_mkc_include_dirs_merged() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    // db.mkc contributes an include dir via @DB_INC expansion
    assert!(
        proj.include_dirs.iter().any(|d| d.contains("db")),
        "expected db include dir from inherited mkc, got: {:?}",
        proj.include_dirs
    );
}

#[test]
fn test_direct_libs_parsed() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    assert!(proj.libs.contains(&"hbvm".to_string()));
    assert!(proj.libs.contains(&"hbrtl".to_string()));
    assert!(proj.libs.contains(&"gtcgi".to_string()));
    assert!(proj.libs.contains(&"hbmacro".to_string()));
}

#[test]
fn test_inherited_mkc_libs_merged() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    // db.mkc adds hbsix
    assert!(
        proj.libs.contains(&"hbsix".to_string()),
        "expected hbsix from inherited mkc, got: {:?}",
        proj.libs
    );
}

#[test]
fn test_prg_sources_from_sources_section() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    assert!(
        proj.prg_sources.iter().any(|s| s.contains("main.prg")),
        "expected main.prg in prg_sources, got: {:?}",
        proj.prg_sources
    );
    assert!(
        proj.prg_sources.iter().any(|s| s.contains("screen.prg")),
        "expected screen.prg in prg_sources, got: {:?}",
        proj.prg_sources
    );
}

#[test]
fn test_scattered_sources_expanded_from_mks() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    assert!(
        proj.scattered_sources
            .iter()
            .any(|s| s.contains("strutils.prg")),
        "expected strutils.prg from .mks expansion, got: {:?}",
        proj.scattered_sources
    );
    assert!(
        proj.scattered_sources
            .iter()
            .any(|s| s.contains("report.prg")),
        "expected report.prg from .mks expansion",
    );
}

#[test]
fn test_missing_mkp_returns_error() {
    let result = load_project(&fixtures().join("nonexistent.mkp"));
    assert!(result.is_err());
}

#[test]
fn test_inherit_cycle_does_not_loop() {
    // A file that inherits itself must not cause infinite recursion / stack overflow
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cycle.mkp");
    let mut f = std::fs::File::create(&path).unwrap();
    writeln!(f, "inherit cycle.mkp\n--projectname=CycleApp").unwrap();
    let proj = load_project(&path).unwrap();
    assert_eq!(proj.name, "CycleApp");
}

// ---------------------------------------------------------------------------
// Generator tests
// ---------------------------------------------------------------------------

fn minimal_proj() -> HarbourProject {
    HarbourProject {
        name: "TestApp".into(),
        include_dirs: vec!["./include".into()],
        prg_sources: vec!["/project/src/main.prg".into()],
        scattered_sources: vec!["/ext/util.prg".into()],
        libs: vec!["hbvm".into(), "hbrtl".into()],
        harbour_exe: "hbcc".into(),
    }
}

#[test]
fn test_generate_cmake_minimum() {
    let out = generate(&minimal_proj());
    assert!(out.contains("cmake_minimum_required(VERSION 3.15)"));
}

#[test]
fn test_generate_project_declaration() {
    let out = generate(&minimal_proj());
    assert!(out.contains("project(TestApp LANGUAGES C)"));
}

#[test]
fn test_generate_harbour_root_guard() {
    let out = generate(&minimal_proj());
    assert!(out.contains("HARBOUR_ROOT"));
    assert!(out.contains("FATAL_ERROR"));
}

#[test]
fn test_generate_harbour_root_prepended_to_includes() {
    let out = generate(&minimal_proj());
    assert!(out.contains("${HARBOUR_ROOT}/include"));
}

#[test]
fn test_generate_include_directories_section() {
    let out = generate(&minimal_proj());
    assert!(out.contains("INCLUDE_DIRECTORIES"));
    assert!(out.contains("set(ALL_I_PATHS"));
    assert!(out.contains("./include"));
}

#[test]
fn test_generate_harbour_compile_rule_section() {
    let out = generate(&minimal_proj());
    assert!(out.contains("HARBOUR_COMPILE_RULE"));
    assert!(out.contains("add_custom_command("));
    assert!(out.contains("VERBATIM"));
}

#[test]
fn test_generate_custom_command_for_each_prg() {
    let out = generate(&minimal_proj());
    // prg_sources has main.prg, scattered_sources has util.prg
    assert!(out.contains("main.c"), "expected main.c output");
    assert!(out.contains("util.c"), "expected util.c output");
}

#[test]
fn test_generate_prg_as_input_in_command() {
    let out = generate(&minimal_proj());
    assert!(out.contains("/project/src/main.prg"));
    assert!(out.contains("/ext/util.prg"));
}

#[test]
fn test_generate_cmake_binary_dir_used_for_output() {
    let out = generate(&minimal_proj());
    assert!(out.contains("${CMAKE_CURRENT_BINARY_DIR}/main.c"));
}

#[test]
fn test_generate_hb_iflags_applied_in_command() {
    let out = generate(&minimal_proj());
    assert!(out.contains("${_HB_IFLAGS}"));
}

#[test]
fn test_generate_scattered_sources_section() {
    let out = generate(&minimal_proj());
    assert!(out.contains("SCATTERED_SOURCES"));
    assert!(out.contains("add_executable(main_app ${HARBOUR_GENERATED_C})"));
}

#[test]
fn test_generate_target_include_directories() {
    let out = generate(&minimal_proj());
    assert!(out.contains("target_include_directories(main_app PRIVATE ${ALL_I_PATHS})"));
}

#[test]
fn test_generate_link_libraries_section() {
    let out = generate(&minimal_proj());
    assert!(out.contains("LINK_LIBRARIES"));
    assert!(out.contains("target_link_libraries(main_app PRIVATE"));
    assert!(out.contains("hbvm"));
    assert!(out.contains("hbrtl"));
}

#[test]
fn test_generate_no_duplicate_includes() {
    let mut proj = minimal_proj();
    proj.include_dirs = vec!["./inc".into(), "./inc".into(), "./other".into()];
    let out = generate(&proj);
    assert_eq!(out.matches("\"./inc\"").count(), 1, "duplicate include found");
}

#[test]
fn test_generate_warning_when_no_sources() {
    let mut proj = minimal_proj();
    proj.prg_sources.clear();
    proj.scattered_sources.clear();
    let out = generate(&proj);
    assert!(out.contains("WARNING"));
}

#[test]
fn test_generate_full_sample_project() {
    let proj = load_project(&fixtures().join("sample.mkp")).unwrap();
    let out = generate(&proj);

    assert!(out.contains("project(MyHarbourApp LANGUAGES C)"));
    assert!(out.contains("main.c"));
    assert!(out.contains("strutils.c"));
    assert!(out.contains("report.c"));
    assert!(out.contains("target_link_libraries"));
    assert!(out.contains("hbvm"));
    assert!(out.contains("hbsix")); // from inherited db.mkc
}
