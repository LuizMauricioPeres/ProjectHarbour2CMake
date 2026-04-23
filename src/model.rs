/// All data extracted from an MKP project tree (including inherited MKC files).
#[derive(Debug)]
pub struct HarbourProject {
    /// Value of `--projectname=`
    pub name: String,
    /// Collected `--includedir=` values (deduplicated, absolute when possible)
    pub include_dirs: Vec<String>,
    /// `.prg` files listed in `[SOURCES]` sections
    pub prg_sources: Vec<String>,
    /// `.prg` files expanded from `.mks` scattered-source files
    pub scattered_sources: Vec<String>,
    /// `--lib=` values (may be multi-word after `@` expansion)
    pub libs: Vec<String>,
    /// Path to the Harbour compiler (from `@HARBOUR` / `@HARBOUR_EXE`)
    pub harbour_exe: String,
}

impl HarbourProject {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            include_dirs: Vec::new(),
            prg_sources: Vec::new(),
            scattered_sources: Vec::new(),
            libs: Vec::new(),
            harbour_exe: "hbcc".to_string(),
        }
    }
}

impl Default for HarbourProject {
    fn default() -> Self {
        Self::new()
    }
}
