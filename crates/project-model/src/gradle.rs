//! Running a build's Gradle.

use std::path::{Path, PathBuf};

/// The Gradle wrapper script's file name in a build's root: on Windows the
/// batch file next to the shell script.
pub const WRAPPER: &str = if cfg!(windows) {
    "gradlew.bat"
} else {
    "gradlew"
};

/// What runs the build at `root`: its wrapper when it has one, else
/// `gradle` on `PATH`.
pub fn program(root: &Path) -> PathBuf {
    let wrapper = root.join(WRAPPER);
    if wrapper.is_file() {
        wrapper
    } else {
        PathBuf::from("gradle")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_runs_its_own_wrapper_else_gradle_on_the_path() {
        let root =
            std::env::temp_dir().join(format!("kotlin-analyzer-wrapper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(program(&root), PathBuf::from("gradle"));
        std::fs::write(root.join(WRAPPER), "").unwrap();
        assert_eq!(program(&root), root.join(WRAPPER));
        let _ = std::fs::remove_dir_all(&root);
    }
}
