//! Where a download goes.

use std::path::{Path, PathBuf};

/// A path in `dir` for a file the site calls `suggested`. The name can come from anyone, so it
/// loses any folders and leading dots, and an existing file is never overwritten.
pub fn destination(dir: &Path, suggested: &str) -> PathBuf {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim().trim_start_matches('.');
    let name = Path::new(if clean.is_empty() { "download" } else { clean });
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let extension = name.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut path = dir.join(name);
    let mut number = 1;
    while path.exists() {
        path = dir.join(format!("{stem} ({number}){extension}"));
        number += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_safe() {
        let dir = Path::new("/nowhere");
        for (suggested, name) in [
            ("report.pdf", "report.pdf"),
            ("../../.bashrc", "bashrc"),
            ("C:\\x\\notes.txt", "notes.txt"),
            ("a\nb.txt", "ab.txt"),
            ("..", "download"),
            ("", "download"),
        ] {
            assert_eq!(destination(dir, suggested), dir.join(name), "{suggested:?}");
        }
    }

    #[test]
    fn existing_files_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        for expected in ["a.txt", "a (1).txt", "a (2).txt"] {
            let path = destination(dir.path(), "a.txt");
            assert_eq!(path, dir.path().join(expected));
            std::fs::write(path, "").unwrap();
        }
        std::fs::write(dir.path().join("README"), "").unwrap();
        assert_eq!(destination(dir.path(), "README"), dir.path().join("README (1)"));
    }
}
