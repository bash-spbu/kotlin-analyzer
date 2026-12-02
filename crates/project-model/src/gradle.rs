//! Running a build's Gradle (`docs/spec/jdk.md`): its wrapper or `gradle`,
//! on a JDK that Gradle version runs on.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::jdk::{JavaEnvironment, Releases};

/// The Gradle wrapper script's file name in a build's root: on Windows the
/// batch file next to the shell script.
pub const WRAPPER: &str = if cfg!(windows) {
    "gradlew.bat"
} else {
    "gradlew"
};

/// What starts the build's Gradle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launcher {
    /// The build's wrapper, run itself.
    Wrapper(PathBuf),
    /// The wrapper without its executable bit (a ZIP download, a checkout
    /// that lost the mode): `sh` runs it.
    WrapperThroughShell(PathBuf),
    /// No wrapper: `gradle` on `PATH`.
    OnPath,
}

impl Launcher {
    /// The launcher of the build at `root`.
    pub fn of(root: &Path) -> Launcher {
        let wrapper = root.join(WRAPPER);
        if !wrapper.is_file() {
            return Launcher::OnPath;
        }
        if is_executable(&wrapper) {
            Launcher::Wrapper(wrapper)
        } else {
            Launcher::WrapperThroughShell(wrapper)
        }
    }

    /// What's named when it can't be run: the wrapper, or `gradle`.
    pub fn program(&self) -> PathBuf {
        match self {
            Launcher::Wrapper(wrapper) | Launcher::WrapperThroughShell(wrapper) => wrapper.clone(),
            Launcher::OnPath => PathBuf::from("gradle"),
        }
    }

    fn command(&self) -> Command {
        match self {
            Launcher::Wrapper(wrapper) => Command::new(wrapper),
            Launcher::WrapperThroughShell(wrapper) => {
                let mut command = Command::new("sh");
                command.arg(wrapper);
                command
            }
            Launcher::OnPath => Command::new("gradle"),
        }
    }
}

#[cfg(unix)]
fn is_executable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file).is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(_file: &Path) -> bool {
    true
}

/// The build at `root`'s Gradle, run in `root`: `JAVA_HOME` is set when
/// `java`'s usual JDK isn't one the wrapper's Gradle version runs on and
/// an installed one is, or when the JDK is a downloaded one.
pub fn command(root: &Path, java: &JavaEnvironment) -> Command {
    let mut command = Launcher::of(root).command();
    let runtime = match wrapper_version(root) {
        Some(version) => java.runtime_within(version.java_releases()),
        None => java.runtime(),
    };
    if let Some(java_home) = runtime
        .as_ref()
        .and_then(|runtime| runtime.java_home_to_set())
    {
        command.env("JAVA_HOME", java_home);
    }
    command.current_dir(root);
    command
}

/// A Gradle version's feature release: `8.10.2` is 8.10.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GradleVersion {
    pub major: u32,
    pub minor: u32,
}

/// The first Gradle version that runs on each Java feature release
/// (Gradle's compatibility matrix), oldest first.
const FIRST_GRADLE_RUNNING_ON: [(u32, GradleVersion); 18] = [
    (8, GradleVersion::new(0, 0)),
    (9, GradleVersion::new(4, 3)),
    (10, GradleVersion::new(4, 7)),
    (11, GradleVersion::new(5, 0)),
    (12, GradleVersion::new(5, 4)),
    (13, GradleVersion::new(6, 0)),
    (14, GradleVersion::new(6, 3)),
    (15, GradleVersion::new(6, 7)),
    (16, GradleVersion::new(7, 0)),
    (17, GradleVersion::new(7, 3)),
    (18, GradleVersion::new(7, 5)),
    (19, GradleVersion::new(7, 6)),
    (20, GradleVersion::new(8, 3)),
    (21, GradleVersion::new(8, 5)),
    (22, GradleVersion::new(8, 8)),
    (23, GradleVersion::new(8, 10)),
    (24, GradleVersion::new(8, 14)),
    (25, GradleVersion::new(9, 1)),
];

impl GradleVersion {
    pub const fn new(major: u32, minor: u32) -> GradleVersion {
        GradleVersion { major, minor }
    }

    /// `8.10.2`, `9.0-rc-1`, `7.6`.
    pub fn parse(text: &str) -> Option<GradleVersion> {
        let mut parts = text.split(['.', '-']);
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        Some(GradleVersion { major, minor })
    }

    /// The Java releases this Gradle runs on: from 17 for Gradle 9, else 8,
    /// up to the newest it's known to.
    pub fn java_releases(self) -> Releases {
        let oldest = if self.major >= 9 { 17 } else { 8 };
        let newest = FIRST_GRADLE_RUNNING_ON
            .iter()
            .filter(|(_, first)| *first <= self)
            .map(|(release, _)| *release)
            .max()
            .unwrap_or(oldest);
        Releases { oldest, newest }
    }
}

/// The Gradle version the build at `root`'s wrapper downloads: its
/// `distributionUrl`'s `gradle-<version>-bin.zip`.
pub fn wrapper_version(root: &Path) -> Option<GradleVersion> {
    let properties = root
        .join("gradle")
        .join("wrapper")
        .join("gradle-wrapper.properties");
    let text = std::fs::read_to_string(properties).ok()?;
    let url = text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "distributionUrl").then(|| value.trim().to_owned())
    })?;
    let file_name = url.rsplit('/').next()?;
    let version = file_name
        .strip_prefix("gradle-")?
        .strip_suffix(".zip")?
        .rsplit_once('-')?
        .0;
    GradleVersion::parse(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jdk::test_jdks::{fake_jdk, scratch};

    #[test]
    fn a_build_runs_its_own_wrapper_else_gradle_on_the_path() {
        let root = scratch("wrapper");
        assert_eq!(Launcher::of(&root), Launcher::OnPath);
        assert_eq!(
            command(&root, &JavaEnvironment::default()).get_program(),
            "gradle"
        );
        std::fs::write(root.join(WRAPPER), "").unwrap();
        make_executable(&root.join(WRAPPER));
        assert_eq!(Launcher::of(&root), Launcher::Wrapper(root.join(WRAPPER)));
        let wrapper = command(&root, &JavaEnvironment::default());
        assert_eq!(wrapper.get_program(), root.join(WRAPPER).as_os_str());
        assert_eq!(wrapper.get_current_dir(), Some(root.as_path()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    fn make_executable(file: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(not(unix))]
    fn make_executable(_file: &Path) {}

    #[cfg(unix)]
    #[test]
    fn a_wrapper_without_its_executable_bit_runs_through_sh() {
        use std::os::unix::fs::PermissionsExt;
        let root = scratch("wrapper-mode");
        let wrapper = root.join(WRAPPER);
        std::fs::write(&wrapper, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            Launcher::of(&root),
            Launcher::WrapperThroughShell(wrapper.clone())
        );
        let through_shell = command(&root, &JavaEnvironment::default());
        assert_eq!(through_shell.get_program(), "sh");
        let arguments: Vec<&std::ffi::OsStr> = through_shell.get_args().collect();
        assert_eq!(arguments, [wrapper.as_os_str()]);
        assert_eq!(Launcher::of(&root).program(), wrapper);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn write_wrapper_properties(root: &Path, distribution_url: &str) {
        let directory = root.join("gradle").join("wrapper");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("gradle-wrapper.properties"),
            format!(
                "distributionBase=GRADLE_USER_HOME\ndistributionUrl={distribution_url}\nzipStoreBase=GRADLE_USER_HOME\n"
            ),
        )
        .unwrap();
    }

    #[test]
    fn the_wrappers_gradle_version_is_its_distributions() {
        let root = scratch("wrapper-version");
        assert_eq!(wrapper_version(&root), None);
        let cases = [
            (
                "https\\://services.gradle.org/distributions/gradle-8.10.2-bin.zip",
                Some(GradleVersion::new(8, 10)),
            ),
            (
                "https\\://nexus.example/gradle/gradle-7.6-all.zip",
                Some(GradleVersion::new(7, 6)),
            ),
            (
                "https\\://services.gradle.org/distributions/gradle-9.0-rc-1-bin.zip",
                Some(GradleVersion::new(9, 0)),
            ),
            ("https\\://example/custom-distribution.zip", None),
        ];
        for (url, expected) in cases {
            write_wrapper_properties(&root, url);
            assert_eq!(wrapper_version(&root), expected, "{url}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_gradle_version_runs_on_the_java_releases_its_matrix_says() {
        let releases = |major, minor| GradleVersion::new(major, minor).java_releases();
        assert_eq!(
            releases(7, 6),
            Releases {
                oldest: 8,
                newest: 19
            }
        );
        assert_eq!(releases(8, 10).newest, 23);
        assert_eq!(releases(8, 9).newest, 22);
        assert_eq!(
            releases(9, 4),
            Releases {
                oldest: 17,
                newest: 25
            }
        );
        assert_eq!(releases(4, 2).newest, 8);
    }

    #[test]
    fn gradle_runs_on_a_jdk_its_version_supports() {
        let root = scratch("gradle-jdk");
        let home = root.join("user");
        fake_jdk(&root.join("java-home"), "25.0.1");
        fake_jdk(&home.join(".jdks/temurin-17.0.9"), "17.0.9");
        let environment = JavaEnvironment {
            java_home: Some(root.join("java-home")),
            path: Vec::new(),
            home: Some(home.clone()),
            macos_stub: None,
        };
        let java_home_of = |command: &Command| {
            command
                .get_envs()
                .find(|(name, _)| *name == "JAVA_HOME")
                .and_then(|(_, value)| value.map(PathBuf::from))
        };
        assert_eq!(
            java_home_of(&command(&root, &environment)),
            None,
            "no wrapper version: JAVA_HOME's JDK"
        );
        write_wrapper_properties(
            &root,
            "https\\://services.gradle.org/distributions/gradle-7.6.4-bin.zip",
        );
        assert_eq!(
            java_home_of(&command(&root, &environment)),
            Some(home.join(".jdks/temurin-17.0.9")),
            "Gradle 7.6 doesn't run on 25"
        );
        write_wrapper_properties(
            &root,
            "https\\://services.gradle.org/distributions/gradle-9.1.0-bin.zip",
        );
        assert_eq!(java_home_of(&command(&root, &environment)), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
