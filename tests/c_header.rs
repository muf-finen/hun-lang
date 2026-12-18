//! include/hun.h must work from C and from C++.
//!
//! A C++ program that includes the header has to see every function with
//! C linkage, or it links against mangled names that the cdylib does not
//! export. The check redeclares each function with `extern "C"` after the
//! include: a C++ compiler rejects that when the header gave the function
//! C++ linkage. Only syntax is checked, so no linker or built library is
//! needed. Linux and macOS CI must have a compiler; on Windows the tests
//! skip when no gcc-style compiler is on PATH (MSVC is not one).

use std::path::PathBuf;
use std::process::Command;

const FUNCTIONS: &[&str] = &[
    "char *hun_run_json(const char *source, int rounds, const char *ai_kv, const char *sensor_kv);",
    "void hun_free_string(char *p);",
    "int hun_exit_code_for_outcome(const char *outcome);",
    "void *hun_session_open(const char *source, const char *seeds_kv, const char *sensor_kv);",
    "char *hun_session_step(void *handle, const char *ai_kv, const char *sensor_kv);",
    "void hun_session_close(void *handle);",
];

fn include_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include")
}

fn compiler(env_var: &str, candidates: &[&str]) -> Option<String> {
    if let Ok(c) = std::env::var(env_var) {
        if !c.is_empty() {
            return Some(c);
        }
    }
    for c in candidates {
        if Command::new(c).arg("--version").output().is_ok() {
            return Some(c.to_string());
        }
    }
    if cfg!(windows) {
        eprintln!("skipped: no gcc-style compiler on PATH for {env_var} (tried {candidates:?})");
        return None;
    }
    panic!("no compiler found for {env_var}; tried {candidates:?} (set {env_var})");
}

fn syntax_check(compiler: &str, lang: &str, name: &str, source: &str) -> (bool, String) {
    let dir = std::env::temp_dir().join(format!("hun_c_header_{}_{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ext = if lang == "c++" { "cpp" } else { "c" };
    let file = dir.join(format!("{name}.{ext}"));
    std::fs::write(&file, source).unwrap();
    let out = Command::new(compiler)
        .args(["-fsyntax-only", "-Wall", "-Werror", "-x", lang])
        .arg("-I")
        .arg(include_dir())
        .arg(&file)
        .output()
        .expect("run compiler");
    let _ = std::fs::remove_dir_all(&dir);
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn every_function_has_c_linkage_when_included_from_cpp() {
    let Some(cxx) = compiler("CXX", &["c++", "g++", "clang++"]) else {
        return;
    };
    let mut src = String::from("#include \"hun.h\"\n");
    for f in FUNCTIONS {
        src.push_str("extern \"C\" ");
        src.push_str(f);
        src.push('\n');
    }
    let (ok, err) = syntax_check(&cxx, "c++", "linkage", &src);
    assert!(ok, "hun.h gives some function C++ linkage:\n{err}");
}

#[test]
fn header_compiles_as_c_and_can_be_included_twice() {
    let Some(cc) = compiler("CC", &["cc", "gcc", "clang"]) else {
        return;
    };
    let src = "#include \"hun.h\"\n#include \"hun.h\"\n\
               int main(void) {\n\
                 void *h = hun_session_open(\"\", \"\", 0);\n\
                 char *s = hun_session_step(h, 0, 0);\n\
                 hun_free_string(s);\n\
                 hun_session_close(h);\n\
                 return hun_exit_code_for_outcome(\"ok\");\n\
               }\n";
    let (ok, err) = syntax_check(&cc, "c", "plain_c", src);
    assert!(ok, "hun.h does not compile as C:\n{err}");
}
