//! Library source entries written where an editor can open them:
//! `$XDG_CACHE_HOME/kotlin-analyzer/library-sources/<archive>/<entry>`.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// The cache directory of the server.
pub fn cache_directory() -> Option<PathBuf> {
    Some(project_model::user_directories::cache()?.join("kotlin-analyzer"))
}

/// The file holding `entry` of `archive`, written once; `None` when it
/// can't be written, or `entry` would leave the archive's directory.
pub fn materialize(archive: &Path, entry: &str, text: &str) -> Option<PathBuf> {
    let path = entry_path(&directory_of(&cache_directory()?, archive), entry)?;
    let current = std::fs::read_to_string(&path).ok();
    if current.as_deref() != Some(text) {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, text).ok()?;
    }
    Some(path)
}

/// Where the archive entry `entry` (`okhttp3/Request.kt`: an archive writes
/// `/` on every system) is written under `directory`, built part by part —
/// `None` for an entry that would leave it (`..`, an absolute path), which
/// an archive may name.
fn entry_path(directory: &Path, entry: &str) -> Option<PathBuf> {
    let mut path = directory.to_path_buf();
    for part in entry.split(['/', '\\']) {
        let leaves = part == ".." || part.contains(':');
        if leaves {
            return None;
        }
        if part.is_empty() || part == "." {
            continue;
        }
        path.push(part);
    }
    (path != directory).then_some(path)
}

/// Where `archive`'s entries are written under the cache directory
/// `cache`: `library-sources/<archive>-<hash>/`.
pub fn directory_of(cache: &Path, archive: &Path) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    archive.hash(&mut hasher);
    let archive_name = archive
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    cache
        .join("library-sources")
        .join(format!("{archive_name}-{:016x}", hasher.finish()))
}

/// Where rendered declarations go: `library-sources/<archive>/decompiled/…`
/// (the analysis names their entries so).
const DECOMPILED_DIRECTORY: &str = "decompiled";

/// For a file of library declarations rendered from class files (one
/// [`materialize`] wrote), its header's first line: where it comes from
/// and why there are no sources. `None` for any other file.
pub fn decompiled_notice(path: &Path) -> Option<String> {
    notice_under(&cache_directory()?.join("library-sources"), path)
}

/// [`decompiled_notice`] of a file under `library_sources`.
fn notice_under(library_sources: &Path, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(library_sources).ok()?;
    let is_decompiled = inside
        .components()
        .nth(1)
        .is_some_and(|component| component.as_os_str() == DECOMPILED_DIRECTORY);
    if !is_decompiled {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let first = text.lines().next()?.strip_prefix("// ")?;
    Some(first.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_written_inside_its_archives_directory_or_not_at_all() {
        let directory = std::env::temp_dir()
            .join("library-sources")
            .join("okhttp-0123");
        assert_eq!(
            entry_path(&directory, "okhttp3/internal/Request.kt"),
            Some(
                directory
                    .join("okhttp3")
                    .join("internal")
                    .join("Request.kt")
            )
        );
        assert_eq!(
            entry_path(&directory, "./okhttp3//Request.kt"),
            Some(directory.join("okhttp3").join("Request.kt"))
        );
        for leaving in [
            "../elsewhere/Request.kt",
            "okhttp3/../../Request.kt",
            r"okhttp3\..\..\Request.kt",
            "C:/Windows/Request.kt",
            "",
        ] {
            assert_eq!(entry_path(&directory, leaving), None, "{leaving:?}");
        }
        // An absolute entry stays inside: its leading `/` is no root here.
        assert_eq!(
            entry_path(&directory, "/okhttp3/Request.kt"),
            Some(directory.join("okhttp3").join("Request.kt"))
        );
    }

    #[test]
    fn a_rendered_files_notice_is_its_first_line_and_other_files_have_none() {
        let root =
            std::env::temp_dir().join(format!("kotlin-analyzer-notice-{}", std::process::id()));
        let rendered = root.join("okhttp-0123/decompiled/okhttp3/Request.kt");
        let source = root.join("okhttp-sources-0123/okhttp3/Request.kt");
        for (path, text) in [
            (
                &rendered,
                "// Decompiled by kotlin-analyzer from okhttp.jar: no sources.\n// more\n",
            ),
            (&source, "// Decompiled, says a comment\npackage okhttp3\n"),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        assert_eq!(
            notice_under(&root, &rendered).as_deref(),
            Some("Decompiled by kotlin-analyzer from okhttp.jar: no sources.")
        );
        assert_eq!(notice_under(&root, &source), None, "sources, not rendered");
        assert_eq!(notice_under(&root.join("elsewhere"), &rendered), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
