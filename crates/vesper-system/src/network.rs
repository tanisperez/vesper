//! The cable, the connection in use and the private networks, from NetworkManager. Only the page of the settings
//! needs them, so they are followed while it is open.
//!
//! The changes go through `nmcli`, which keeps the rest of a connection and its passwords as they were.

use std::collections::HashSet;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};

use async_channel::{Receiver, Sender};
use futures_util::FutureExt as _;
use vesper_core::network::{Cable, Current, Network, Vpn};
use zbus::{OwnedObjectPath, OwnedVariant};

use crate::bus::{self, Bus, Object, Objects, Properties, get};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const OBJECTS: &str = "/org/freedesktop";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const SAVED: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const ADDRESSES: &str = "org.freedesktop.NetworkManager.IP4Config";
/// The kind of device that has a cable.
const ETHERNET: u32 = 1;
const ACTIVATED: u32 = 2;
const CABLE: &str = "802-3-ethernet";
const WIFI: &str = "802-11-wireless";

/// How a connection is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Automatic(bool),
    Metered(bool),
    /// The address with its network, and the gateway. `None` leaves it to the network.
    Address(Option<(String, String)>),
    /// Without any, they are the ones of the network.
    Servers(Vec<IpAddr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A connection by its id. The card is where it is in use.
    Change {
        id: String,
        card: String,
        change: Change,
    },
    /// A private network, by its id.
    Turn(String, bool),
    Delete(String),
    /// The file of a private network.
    Add(PathBuf),
}

/// What the state keeps between two readings.
#[derive(Default)]
struct Known {
    /// The saved connections that are not private networks.
    others: HashSet<OwnedObjectPath>,
    problem: Option<String>,
}

/// Tells the state each time it changes and does what is asked, until one of both ends.
pub async fn run(requests: Receiver<Request>, states: Sender<Network>) {
    let bus = match Bus::system().await {
        Ok(bus) => bus,
        Err(error) => return log::warn!("no system bus for the network: {error}"),
    };
    let known = Arc::new(Mutex::new(Known::default()));
    let (nudge, nudges) = async_channel::unbounded();
    let answered = known.clone();
    let follow = async move {
        let rules = [bus::changes(ROOT), bus::objects(OBJECTS)];
        let read = |bus: Bus| {
            let known = known.clone();
            async move { read(&bus, &known).await }.boxed()
        };
        if let Err(error) = bus.follow(&rules, Some(nudges), &states, read).await {
            log::warn!("the network is not followed: {error}");
        }
        states.is_closed()
    };
    let answer = async move {
        while let Ok(request) = requests.recv().await {
            let problem = bus::apart(move || answer(&request)).await;
            let problem = problem.and_then(Result::err);
            if let Some(problem) = &problem {
                log::warn!("could not change the network: {problem}");
            }
            lock(&answered).problem = problem;
            let _ = nudge.try_send(());
        }
    };
    bus::until_one_ends(follow, answer).await;
}

fn lock(known: &Mutex<Known>) -> std::sync::MutexGuard<'_, Known> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The words for `nmcli` that change a connection.
fn words(change: &Change) -> Vec<(&'static str, String)> {
    let yes = |on: bool| if on { "yes" } else { "no" }.to_string();
    match change {
        Change::Automatic(on) => vec![("connection.autoconnect", yes(*on))],
        Change::Metered(true) => vec![("connection.metered", "yes".to_string())],
        Change::Metered(false) => vec![("connection.metered", "unknown".to_string())],
        Change::Address(Some((address, gateway))) => vec![
            ("ipv4.addresses", address.clone()),
            ("ipv4.gateway", gateway.clone()),
            ("ipv4.method", "manual".to_string()),
        ],
        // The method first: a fixed one cannot be without an address.
        Change::Address(None) => vec![
            ("ipv4.method", "auto".to_string()),
            ("ipv4.gateway", String::new()),
            ("ipv4.addresses", String::new()),
        ],
        Change::Servers(servers) => {
            let of = |four: bool| {
                let some = servers.iter().filter(|server| server.is_ipv4() == four);
                some.map(IpAddr::to_string).collect::<Vec<_>>().join(",")
            };
            vec![
                ("ipv4.dns", of(true)),
                ("ipv4.ignore-auto-dns", yes(!servers.is_empty())),
                ("ipv6.dns", of(false)),
                ("ipv6.ignore-auto-dns", yes(!servers.is_empty())),
            ]
        }
    }
}

/// What the program of the system says about the file of a private network.
fn kind(file: &Path) -> Option<&'static str> {
    match file.extension()?.to_str()? {
        "conf" => Some("wireguard"),
        "ovpn" => Some("openvpn"),
        _ => None,
    }
}

fn answer(request: &Request) -> Result<(), String> {
    match request {
        Request::Change { id, card, change } => {
            let mut arguments = vec!["connection", "modify", "uuid", id.as_str()];
            let words = words(change);
            for (name, value) in &words {
                arguments.extend([*name, value.as_str()]);
            }
            nmcli(&arguments)?;
            match change {
                Change::Automatic(_) => Ok(()),
                // Without leaving the network, when the card can.
                _ => nmcli(&["device", "reapply", card])
                    .or_else(|_| nmcli(&["connection", "up", "uuid", id]))
                    .map(drop),
            }
        }
        Request::Turn(id, true) => nmcli(&["connection", "up", "uuid", id]).map(drop),
        Request::Turn(id, false) => nmcli(&["connection", "down", "uuid", id]).map(drop),
        Request::Delete(id) => nmcli(&["connection", "delete", "uuid", id]).map(drop),
        Request::Add(file) => {
            let kind = kind(file).ok_or_else(|| file.display().to_string())?;
            let name = file.to_string_lossy();
            let said = nmcli(&["connection", "import", "type", kind, "file", &name])?;
            let Some(id) = id_in(&said) else {
                return Ok(());
            };
            // It would be on from now on, and the user has a switch for that.
            nmcli(&[
                "connection",
                "modify",
                "uuid",
                id,
                "connection.autoconnect",
                "no",
            ])?;
            let _ = nmcli(&["connection", "down", "uuid", id]);
            Ok(())
        }
    }
}

/// The id of the connection that `nmcli` says that it made.
fn id_in(said: &str) -> Option<&str> {
    let (_, rest) = said.rsplit_once('(')?;
    let (id, _) = rest.split_once(')')?;
    let plain = |letter: char| letter.is_ascii_hexdigit() || letter == '-';
    (id.len() == 36 && id.chars().all(plain)).then_some(id)
}

fn nmcli(arguments: &[&str]) -> Result<String, String> {
    let mut program = Command::new("nmcli");
    program.args(["--wait", "30"]).args(arguments);
    let answer = program.output().map_err(|error| error.to_string())?;
    match answer.status.success() {
        true => Ok(String::from_utf8_lossy(&answer.stdout).into_owned()),
        false => Err(String::from_utf8_lossy(&answer.stderr).trim().to_string()),
    }
}

/// The settings of a saved connection, by their groups.
type Settings = std::collections::HashMap<String, Properties>;

async fn settings(bus: &Bus, path: &OwnedObjectPath) -> Option<Settings> {
    let connection = Object {
        service: SERVICE,
        path: path.as_str(),
        interface: SAVED,
    };
    let answer = bus.call(connection, "GetSettings", &()).await.ok()?;
    answer.body().deserialize().ok()
}

async fn read(bus: &Bus, known: &Mutex<Known>) -> Network {
    let objects = bus.objects(SERVICE, OBJECTS).await;
    let current = match in_use(&objects) {
        Some((path, mut current)) => {
            if let Some(settings) = settings(bus, &path).await {
                set(&mut current, &settings);
            }
            Some(current)
        }
        None => None,
    };
    let mut vpns = Vec::new();
    let saved = objects.iter().filter(|(_, all)| all.contains_key(SAVED));
    for (path, _) in saved {
        if lock(known).others.contains(path) {
            continue;
        }
        match settings(bus, path).await.map(|settings| vpn(&settings)) {
            Some(Some((id, name))) => vpns.push(with_state(&objects, id, name)),
            Some(None) => drop(lock(known).others.insert(path.clone())),
            None => {}
        }
    }
    vpns.sort_by_cached_key(|vpn| (vpn.name.to_lowercase(), vpn.id.clone()));
    Network {
        cables: cables(&objects),
        current,
        vpns,
        problem: lock(known).problem.clone(),
    }
}

/// The id and the name, when it is a private network.
fn vpn(settings: &Settings) -> Option<(String, String)> {
    let connection = settings.get("connection")?;
    let kind = get::<String>(connection, "type")?;
    matches!(kind.as_str(), "vpn" | "wireguard")
        .then(|| Some((get(connection, "uuid")?, get(connection, "id")?)))?
}

/// The connections that are on or on their way.
fn active(objects: &Objects) -> impl Iterator<Item = &Properties> {
    objects.values().filter_map(|all| all.get(ACTIVE))
}

fn with_state(objects: &Objects, id: String, name: String) -> Vpn {
    let mut own = active(objects).filter(|one| get::<String>(one, "Uuid").as_ref() == Some(&id));
    let state = own.next().and_then(|one| get::<u32>(one, "State"));
    Vpn {
        id,
        name,
        on: state == Some(ACTIVATED),
        busy: matches!(state, Some(1 | 3)),
    }
}

/// The device of a path of the bus.
fn device<'a>(objects: &'a Objects, path: &OwnedObjectPath) -> Option<&'a Properties> {
    objects.get(path)?.get(DEVICE)
}

fn addresses<'a>(objects: &'a Objects, device: &Properties) -> Option<&'a Properties> {
    let path = get::<OwnedObjectPath>(device, "Ip4Config")?;
    objects.get(&path)?.get(ADDRESSES)
}

/// The first address, with the bits of its network.
fn address(addresses: &Properties) -> Option<String> {
    let all = get::<Vec<Properties>>(addresses, "AddressData")?;
    let first = all.first()?;
    let (address, bits) = (
        get::<String>(first, "address")?,
        get::<u32>(first, "prefix")?,
    );
    Some(format!("{address}/{bits}"))
}

fn cables(objects: &Objects) -> Vec<Cable> {
    let devices = objects.values().filter_map(|all| all.get(DEVICE));
    let mut cables: Vec<Cable> = devices
        .filter(|device| get::<u32>(device, "DeviceType") == Some(ETHERNET))
        .filter_map(|device| {
            let address = addresses(objects, device).and_then(address);
            let address = address.and_then(|address| Some(address.split_once('/')?.0.to_string()));
            Some(Cable {
                card: get(device, "Interface")?,
                connected: get::<u32>(device, "State") == Some(100),
                address,
            })
        })
        .collect();
    cables.sort_by(|a, b| a.card.cmp(&b.card));
    cables
}

/// The cable or the Wi-Fi that carries the computer to the internet, and where its settings are.
fn in_use(objects: &Objects) -> Option<(OwnedObjectPath, Current)> {
    let mut all: Vec<&Properties> = active(objects)
        .filter(|one| get::<u32>(one, "State") == Some(ACTIVATED))
        .filter(|one| matches!(get::<String>(one, "Type").as_deref(), Some(CABLE | WIFI)))
        .collect();
    all.sort_by_cached_key(|one| {
        let main = get::<bool>(one, "Default").unwrap_or_default();
        (!main, get::<String>(one, "Id"))
    });
    let one = all.first()?;
    let devices = get::<Vec<OwnedObjectPath>>(one, "Devices")?;
    let device = device(objects, devices.first()?)?;
    let addresses = addresses(objects, device);
    let servers = addresses.and_then(|all| get::<Vec<Properties>>(all, "NameserverData"));
    let servers = servers.unwrap_or_default();
    let servers = servers.iter().filter_map(|server| get(server, "address"));
    let current = Current {
        id: get(one, "Uuid")?,
        name: get(one, "Id")?,
        card: get(device, "Interface")?,
        address: addresses.and_then(address).unwrap_or_default(),
        gateway: addresses
            .and_then(|all| get(all, "Gateway"))
            .unwrap_or_default(),
        servers: servers.collect(),
        ..Current::default()
    };
    Some((get(one, "Connection")?, current))
}

fn set(current: &mut Current, settings: &Settings) {
    let value = |group: &str, name: &str| -> Option<OwnedVariant> {
        settings.get(group)?.get(name)?.try_clone().ok()
    };
    let text = |group, name| value(group, name).and_then(|value| String::try_from(value).ok());
    let switch = |group, name| value(group, name).and_then(|value| bool::try_from(value).ok());
    // What has its usual value is not there.
    current.automatic = switch("connection", "autoconnect").unwrap_or(true);
    let metered = value("connection", "metered").and_then(|value| i32::try_from(value).ok());
    current.metered = metered == Some(1);
    current.fixed = text("ipv4", "method").as_deref() == Some("manual");
    current.own_servers = switch("ipv4", "ignore-auto-dns").unwrap_or_default();
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use std::collections::HashMap;

    use pretty_assertions::assert_eq;
    use zbus::{ObjectPath, Variant};

    use super::*;

    fn properties(values: Vec<(&str, Variant<'static>)>) -> Properties {
        let values = values.into_iter().map(|(name, value)| {
            let value = value.try_into_owned().expect("a value");
            (name.to_string(), value)
        });
        values.collect()
    }

    fn path(path: &'static str) -> ObjectPath<'static> {
        ObjectPath::try_from(path).expect("a path")
    }

    fn object(
        at: &'static str,
        interface: &str,
        values: Vec<(&str, Variant<'static>)>,
    ) -> (OwnedObjectPath, HashMap<String, Properties>) {
        let all = HashMap::from([(interface.to_string(), properties(values))]);
        (path(at).into(), all)
    }

    fn objects() -> Objects {
        let first = HashMap::from([
            ("address", Variant::from("192.168.1.34")),
            ("prefix", Variant::from(24_u32)),
        ]);
        Objects::from([
            object(
                "/cable",
                DEVICE,
                vec![
                    ("DeviceType", ETHERNET.into()),
                    ("Interface", "enp3s0".into()),
                    ("State", 100_u32.into()),
                    ("Ip4Config", path("/ip").into()),
                ],
            ),
            object(
                "/ip",
                ADDRESSES,
                vec![
                    ("AddressData", vec![first].into()),
                    ("Gateway", "192.168.1.1".into()),
                ],
            ),
            object(
                "/active/1",
                ACTIVE,
                vec![
                    ("Uuid", "one".into()),
                    ("Id", "Home".into()),
                    ("Type", CABLE.into()),
                    ("State", ACTIVATED.into()),
                    ("Default", true.into()),
                    ("Devices", vec![path("/cable")].into()),
                    ("Connection", path("/saved/1").into()),
                ],
            ),
            object(
                "/active/2",
                ACTIVE,
                vec![
                    ("Uuid", "two".into()),
                    ("Type", "wireguard".into()),
                    ("State", 1_u32.into()),
                ],
            ),
        ])
    }

    #[test]
    fn the_connection_in_use_has_its_addresses() {
        let objects = objects();
        let (path, mut current) = in_use(&objects).expect("a connection");
        assert_eq!((path.as_str(), current.name.as_str()), ("/saved/1", "Home"));
        assert_eq!(current.address, "192.168.1.34/24");
        assert_eq!(current.gateway, "192.168.1.1");
        set(&mut current, &Settings::new());
        assert!(current.automatic && !current.fixed && !current.metered);
        let settings = Settings::from([
            (
                "connection".to_string(),
                properties(vec![
                    ("autoconnect", false.into()),
                    ("metered", 1_i32.into()),
                ]),
            ),
            (
                "ipv4".to_string(),
                properties(vec![("method", "manual".into())]),
            ),
        ]);
        set(&mut current, &settings);
        assert!(!current.automatic && current.fixed && current.metered);
        let cables = cables(&objects);
        assert_eq!(cables[0].address.as_deref(), Some("192.168.1.34"));
    }

    #[test]
    fn a_private_network_says_how_it_is() {
        let of = |kind: &'static str| {
            let values = vec![
                ("type", kind.into()),
                ("uuid", "two".into()),
                ("id", "Work".into()),
            ];
            vpn(&Settings::from([(
                "connection".to_string(),
                properties(values),
            )]))
        };
        assert_eq!(of(WIFI), None);
        let (id, name) = of("wireguard").expect("a private network");
        let vpn = with_state(&objects(), id, name);
        assert!(vpn.busy && !vpn.on);
        let other = with_state(&objects(), "three".to_string(), "Other".to_string());
        assert!(!other.busy && !other.on);
    }

    #[test]
    fn a_change_says_everything_that_it_needs() {
        let join = |change| {
            let words = words(&change);
            let words = words.iter().map(|(name, value)| format!("{name}={value}"));
            words.collect::<Vec<_>>().join(" ")
        };
        let servers = ["1.1.1.1", "::1", "8.8.8.8"];
        let servers = servers.iter().filter_map(|one| one.parse().ok()).collect();
        assert_eq!(
            join(Change::Servers(servers)),
            "ipv4.dns=1.1.1.1,8.8.8.8 ipv4.ignore-auto-dns=yes ipv6.dns=::1 ipv6.ignore-auto-dns=yes"
        );
        assert_eq!(
            join(Change::Address(None)),
            "ipv4.method=auto ipv4.gateway= ipv4.addresses="
        );
        assert_eq!(join(Change::Metered(false)), "connection.metered=unknown");
    }

    #[test]
    fn the_id_is_read_from_what_was_said() {
        let said = "Connection 'a (b)' (0f1e2d3c-1111-2222-3333-444455556666) added.\n";
        assert_eq!(id_in(said), Some("0f1e2d3c-1111-2222-3333-444455556666"));
        assert_eq!(id_in("Nothing (here)"), None);
        assert_eq!(kind(Path::new("/a/work.conf")), Some("wireguard"));
        assert_eq!(kind(Path::new("/a/work.txt")), None);
    }
}
