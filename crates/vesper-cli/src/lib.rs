//! The command line of the Vesper shell: `-h`/`--help` and `-V`/`--version` print and exit, and
//! without arguments the bar opens. In English, like the log messages.

use std::ffi::OsString;
use std::io::Write as _;
use std::process::ExitCode;
use std::sync::LazyLock;

use telaio_app::{AppIdentity, cli};

/// Who Vesper is, for every piece of `telaio-app`.
pub const IDENTITY: AppIdentity = AppIdentity {
    name: "Vesper",
    slug: "vesper",
    app_id: "codes.tanis.vesper",
    version: env!("CARGO_PKG_VERSION"),
    env_prefix: "VESPER",
    repository: "https://github.com/tanisperez/vesper",
};

/// The short git commit of this build, captured by `build.rs`. `None` outside a repository.
pub const COMMIT: Option<&str> = option_env!("VESPER_COMMIT");

const HELP: &str = "Usage: vesper-shell [OPTIONS]

Opens the bar of the desktop. It needs a Wayland compositor with wlr-layer-shell, such as KWin.

Options:
  -h, --help     Print this help and exit
  -V, --version  Print the version and exit
";

/// The version as shown to people: `0.4.0-dev (4e74e2d)` for a development build with a known
/// commit, the bare version otherwise.
fn format_version_label(version: &str, commit: Option<&str>) -> String {
    match commit {
        Some(commit) if version.ends_with("-dev") => format!("{version} ({commit})"),
        _ => version.to_string(),
    }
}

/// The version of this build, as shown to people.
pub fn version_label() -> &'static str {
    static LABEL: LazyLock<String> =
        LazyLock::new(|| format_version_label(IDENTITY.version, COMMIT));
    &LABEL
}

/// What the arguments ask to print, `None` to open the bar.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Usage(String),
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Option<Command> {
    let arg = args.into_iter().next()?;
    Some(match arg.to_str() {
        Some("-h" | "--help") => Command::Help,
        Some("-V" | "--version") => Command::Version,
        _ => Command::Usage(arg.to_string_lossy().into_owned()),
    })
}

/// Runs what only prints, before anything else is set up. `None` when the bar has to open.
pub fn run_if_cli(args: impl IntoIterator<Item = OsString>) -> Option<ExitCode> {
    // A closed output (`vesper-shell --help | head -1`) is not worth a panic.
    let print = |text: String| {
        let _ = std::io::stdout().write_all(text.as_bytes());
        cli::EXIT_SUCCESS
    };
    let code = match parse(args)? {
        Command::Help => print(format!("Vesper {}\n\n{HELP}", version_label())),
        Command::Version => print(format!("Vesper {}\n", version_label())),
        Command::Usage(argument) => {
            let text = format!(
                "error: unknown argument '{argument}'\nRun 'vesper-shell --help' to see the options.\n"
            );
            let _ = std::io::stderr().write_all(text.as_bytes());
            cli::EXIT_USAGE
        }
    };
    Some(ExitCode::from(code))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn only_a_development_build_shows_its_commit() {
        let label = |version| format_version_label(version, Some("4e74e2d"));
        assert_eq!(label("0.4.0-dev"), "0.4.0-dev (4e74e2d)");
        assert_eq!(label("0.4.0"), "0.4.0");
        assert_eq!(format_version_label("0.4.0-dev", None), "0.4.0-dev");
    }

    #[test]
    fn without_arguments_the_bar_opens() {
        let read = |list: &[&str]| parse(list.iter().map(OsString::from));
        assert_eq!(read(&[]), None);
        assert_eq!(read(&["-h"]), Some(Command::Help));
        assert_eq!(read(&["--version"]), Some(Command::Version));
        assert_eq!(read(&["x"]), Some(Command::Usage("x".to_string())));
    }
}
