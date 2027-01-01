//! A source file over 800 lines is due for splitting into real modules (CLAUDE.md).

use std::path::Path;

fn check(dir: &Path, long: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            check(&path, long);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let lines = std::fs::read_to_string(&path).map_or(0, |s| s.lines().count());
            if lines > 800 {
                long.push(format!("{} has {lines} lines", path.display()));
            }
        }
    }
}

#[test]
fn source_files_stay_under_the_line_limit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut long = Vec::new();
    for part in [
        "dogear-core/src",
        "dogear-core/tests",
        "dogear-web/src",
        "dogear-native/src",
    ] {
        check(&root.join(part), &mut long);
    }
    assert!(long.is_empty(), "{}", long.join("\n"));
}
