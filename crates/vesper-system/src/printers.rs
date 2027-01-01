//! The printers of CUPS, through its programs. Only the ones that speak IPP can be added, which need no driver: almost
//! all of the last ten years, in the network or behind a USB cable.

use std::env;
use std::io::{Error, Result};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;

/// How long the network is listened to, in seconds.
const LISTEN: &str = "4";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    /// How CUPS calls it.
    pub id: String,
    pub address: String,
    /// Somebody turned it off when it is not.
    pub on: bool,
    /// The one that the programs offer first.
    pub usual: bool,
}

/// One that can be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub address: String,
}

/// Whether the computer has CUPS.
pub fn are_there() -> bool {
    static THERE: OnceLock<bool> = OnceLock::new();
    *THERE.get_or_init(|| {
        let folders = env::var_os("PATH").unwrap_or_default();
        env::split_paths(&folders).any(|folder| folder.join("lpstat").is_file())
    })
}

/// It waits for another program.
pub fn all() -> Vec<Printer> {
    let told = |what: &str| ask("lpstat", &[what]).unwrap_or_default();
    // Each one listens to the network for a second.
    let (devices, states) = thread::scope(|scope| {
        let states = scope.spawn(|| told("-p"));
        (told("-v"), states.join().unwrap_or_default())
    });
    read(&devices, &states, &told("-d"))
}

fn read(devices: &str, states: &str, usual: &str) -> Vec<Printer> {
    let usual = usual.trim().strip_prefix("system default destination: ");
    let devices = devices
        .lines()
        .filter_map(|line| line.strip_prefix("device for ")?.split_once(": "));
    devices
        .map(|(id, address)| {
            let off = format!("printer {id} disabled");
            Printer {
                id: id.to_string(),
                address: address.to_string(),
                on: !states.lines().any(|line| line.starts_with(&off)),
                usual: usual == Some(id),
            }
        })
        .collect()
}

/// The ones that say that they are there and are not added yet. It takes some seconds.
pub fn find() -> Vec<Found> {
    let arguments = [
        "-T",
        LISTEN,
        "_ipp._tcp",
        "-x",
        "echo",
        "{service_uri}",
        "{service_name}",
        ";",
    ];
    let known = all();
    // It fails when there is none.
    let heard = ask("ippfind", &arguments).unwrap_or_default();
    let mut found = heard_in(&heard);
    found.retain(|found| known.iter().all(|known| known.address != found.address));
    found
}

/// What they say comes from the network.
fn heard_in(text: &str) -> Vec<Found> {
    let lines = text.lines().filter_map(|line| line.split_once(' '));
    lines
        .filter(|(address, name)| address.starts_with("ipp://") && !name.trim().is_empty())
        .map(|(address, name)| Found {
            name: name.trim().to_string(),
            address: address.to_string(),
        })
        .collect()
}

/// As CUPS lets a printer be called.
fn id(name: &str) -> String {
    let plain = |letter: char| match letter.is_alphanumeric() {
        true => letter,
        false => '_',
    };
    let id: String = name.chars().take(60).map(plain).collect();
    let id = id.trim_matches('_');
    if id.is_empty() {
        "Printer".to_string()
    } else {
        id.to_string()
    }
}

pub fn add(found: &Found) -> Result<()> {
    let id = id(&found.name);
    let arguments = ["-p", &id, "-E", "-v", &found.address, "-m", "everywhere"];
    ask("lpadmin", &arguments).map(drop)
}

pub fn remove(id: &str) -> Result<()> {
    ask("lpadmin", &["-x", id]).map(drop)
}

/// Makes it the first one for this user.
pub fn prefer(id: &str) -> Result<()> {
    ask("lpoptions", &["-d", id]).map(drop)
}

/// What a program of CUPS answers. Who may not do it gets an error, and no question that nobody would see.
fn ask(program: &str, arguments: &[&str]) -> Result<String> {
    // Without a terminal there is nowhere to ask for a password.
    let mut asking = Command::new("setsid");
    asking.args(["--wait", program]).args(arguments);
    let answer = asking.env("LC_ALL", "C").stdin(Stdio::null()).output()?;
    if answer.status.success() {
        return Ok(String::from_utf8_lossy(&answer.stdout).into_owned());
    }
    let error = String::from_utf8_lossy(&answer.stderr);
    Err(Error::other(error.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_printers_are_read_with_their_state() {
        let devices = "device for Office: ipp://office.local:631/ipp/print\ndevice for Old: usb://HP/Old?serial=1\n";
        let states = "printer Office is idle.  enabled since Fri Jan  1 23:51:50 2027\nprinter Old disabled since Fri Jan  1 2027 -\n\tPaused\n";
        let printer = |id: &str, address: &str, on, usual| Printer {
            id: id.to_string(),
            address: address.to_string(),
            on,
            usual,
        };
        let expected = [
            printer("Office", "ipp://office.local:631/ipp/print", true, true),
            printer("Old", "usb://HP/Old?serial=1", false, false),
        ];
        assert_eq!(
            read(devices, states, "system default destination: Office\n"),
            expected
        );
        assert_eq!(
            read(
                "lpstat: No destinations added.",
                "",
                "no system default destination"
            ),
            []
        );
    }

    #[test]
    fn what_is_heard_has_an_address_and_a_name() {
        let found =
            heard_in("ipp://a.local:631/ipp/print The one upstairs\n-x y\nipp://b.local/ \n");
        let expected = Found {
            name: "The one upstairs".to_string(),
            address: "ipp://a.local:631/ipp/print".to_string(),
        };
        assert_eq!(found, [expected]);
        assert_eq!(id("The one (upstairs)"), "The_one__upstairs");
        assert_eq!(id("-x"), "x");
        assert_eq!(id("//"), "Printer");
    }
}
