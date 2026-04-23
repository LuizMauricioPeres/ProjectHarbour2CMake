"""Unit tests for cmaker (stdlib unittest)."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))

from cmaker import HarbourProject, _parse_mkfile, _parse_mks, generate_cmake, load_project

SAMPLE_DIR = Path(__file__).parent / "sample"


# ---------------------------------------------------------------------------
# Parser tests
# ---------------------------------------------------------------------------

class TestParseMkfile(unittest.TestCase):
    def test_simple_keys(self):
        import tempfile, os
        with tempfile.NamedTemporaryFile(suffix=".mkp", mode="w", delete=False) as f:
            f.write("PROJNAME = MyApp\nLIBS = hbvm hbrtl\n")
            name = f.name
        try:
            data = _parse_mkfile(Path(name))
            self.assertEqual(data["PROJNAME"], ["MyApp"])
            self.assertEqual(data["LIBS"], ["hbvm", "hbrtl"])
        finally:
            os.unlink(name)

    def test_ignores_comments(self):
        import tempfile, os
        with tempfile.NamedTemporaryFile(suffix=".mkp", mode="w", delete=False) as f:
            f.write("# comment\nPROJNAME = Foo\n")
            name = f.name
        try:
            data = _parse_mkfile(Path(name))
            self.assertIn("PROJNAME", data)
            self.assertNotIn("#", str(data))
        finally:
            os.unlink(name)

    def test_line_continuation(self):
        import tempfile, os
        with tempfile.NamedTemporaryFile(suffix=".mkp", mode="w", delete=False) as f:
            f.write("LIBS = hbvm \\\n    hbrtl \\\n    gtcgi\n")
            name = f.name
        try:
            data = _parse_mkfile(Path(name))
            self.assertEqual(data["LIBS"], ["hbvm", "hbrtl", "gtcgi"])
        finally:
            os.unlink(name)

    def test_uppercase_keys(self):
        import tempfile, os
        with tempfile.NamedTemporaryFile(suffix=".mkp", mode="w", delete=False) as f:
            f.write("include = ./inc\n")
            name = f.name
        try:
            data = _parse_mkfile(Path(name))
            self.assertIn("INCLUDE", data)
        finally:
            os.unlink(name)

    def test_empty_file(self):
        import tempfile, os
        with tempfile.NamedTemporaryFile(suffix=".mkp", mode="w", delete=False) as f:
            f.write("")
            name = f.name
        try:
            self.assertEqual(_parse_mkfile(Path(name)), {})
        finally:
            os.unlink(name)


class TestParseMks(unittest.TestCase):
    def test_basic(self):
        import tempfile, os
        with tempfile.NamedTemporaryFile(suffix=".mks", mode="w", delete=False) as f:
            f.write("/a/b/foo.prg\n/a/b/bar.prg\n")
            name = f.name
        try:
            self.assertEqual(_parse_mks(Path(name)), ["/a/b/foo.prg", "/a/b/bar.prg"])
        finally:
            os.unlink(name)

    def test_skips_blank_and_comments(self):
        import tempfile, os
        with tempfile.NamedTemporaryFile(suffix=".mks", mode="w", delete=False) as f:
            f.write("# header\n\n/a/b/foo.prg\n")
            name = f.name
        try:
            self.assertEqual(_parse_mks(Path(name)), ["/a/b/foo.prg"])
        finally:
            os.unlink(name)


# ---------------------------------------------------------------------------
# load_project tests
# ---------------------------------------------------------------------------

class TestLoadProject(unittest.TestCase):
    def test_loads_sample(self):
        proj = load_project(SAMPLE_DIR / "myapp.mkp")
        self.assertEqual(proj.name, "MyHarbourApp")
        self.assertIn("./include", proj.include_dirs)
        self.assertIn("hbvm", proj.libs)
        self.assertIn("hbrtl", proj.libs)

    def test_includes_mkc_paths(self):
        proj = load_project(SAMPLE_DIR / "myapp.mkp")
        self.assertIn("./components/db/include", proj.include_dirs)

    def test_includes_mkc_sources(self):
        proj = load_project(SAMPLE_DIR / "myapp.mkp")
        self.assertIn("components/db/dbtable.prg", proj.prg_sources)

    def test_loads_scattered_sources(self):
        proj = load_project(SAMPLE_DIR / "myapp.mkp")
        self.assertIn("/home/barruga/lib/harbour/utils/strutils.prg", proj.scattered_sources)
        self.assertIn("/home/barruga/lib/harbour/report/report.prg", proj.scattered_sources)

    def test_harbour_exe_from_mkp(self):
        proj = load_project(SAMPLE_DIR / "myapp.mkp")
        self.assertEqual(proj.harbour_exe, "/usr/bin/hbcc")


# ---------------------------------------------------------------------------
# CMake generator tests
# ---------------------------------------------------------------------------

class TestGenerateCmake(unittest.TestCase):
    def _proj(self, **kwargs) -> HarbourProject:
        defaults = dict(
            name="TestApp",
            include_dirs=["./include"],
            prg_sources=["src/main.prg"],
            scattered_sources=["/ext/util.prg"],
            libs=["hbvm", "hbrtl"],
            harbour_exe="hbcc",
        )
        defaults.update(kwargs)
        return HarbourProject(**defaults)

    def test_project_declaration(self):
        out = generate_cmake(self._proj())
        self.assertIn("project(TestApp LANGUAGES C)", out)

    def test_include_directories_section(self):
        out = generate_cmake(self._proj())
        self.assertIn("INCLUDE_DIRECTORIES", out)
        self.assertIn("./include", out)
        self.assertIn("${HARBOUR_ROOT}/include", out)

    def test_harbour_compile_rule_section(self):
        out = generate_cmake(self._proj())
        self.assertIn("HARBOUR_COMPILE_RULE", out)
        self.assertIn("add_custom_command", out)
        self.assertIn("main.c", out)
        self.assertIn("util.c", out)

    def test_scattered_sources_section(self):
        out = generate_cmake(self._proj())
        self.assertIn("SCATTERED_SOURCES", out)
        self.assertIn("add_executable(main_app", out)
        self.assertIn("HARBOUR_GENERATED_C", out)

    def test_link_libraries_section(self):
        out = generate_cmake(self._proj())
        self.assertIn("LINK_LIBRARIES", out)
        self.assertIn("target_link_libraries(main_app PRIVATE", out)
        self.assertIn("hbvm", out)
        self.assertIn("hbrtl", out)

    def test_no_duplicate_includes(self):
        proj = self._proj(include_dirs=["./inc", "./inc", "./other"])
        out = generate_cmake(proj)
        self.assertEqual(out.count('"./inc"'), 1)

    def test_custom_command_verbatim(self):
        out = generate_cmake(self._proj())
        self.assertIn("VERBATIM", out)

    def test_cmake_minimum_required(self):
        out = generate_cmake(self._proj())
        self.assertIn("cmake_minimum_required(VERSION 3.15)", out)

    def test_no_prg_sources_warning(self):
        proj = self._proj(prg_sources=[], scattered_sources=[])
        out = generate_cmake(proj)
        self.assertIn("WARNING", out)

    def test_harbour_root_guard(self):
        out = generate_cmake(self._proj())
        self.assertIn("HARBOUR_ROOT", out)
        self.assertIn("FATAL_ERROR", out)

    def test_full_sample_project(self):
        proj = load_project(SAMPLE_DIR / "myapp.mkp")
        out = generate_cmake(proj)
        self.assertIn("project(MyHarbourApp LANGUAGES C)", out)
        self.assertIn("strutils.c", out)
        self.assertIn("dbtable.c", out)
        self.assertIn("target_link_libraries", out)


if __name__ == "__main__":
    unittest.main(verbosity=2)
