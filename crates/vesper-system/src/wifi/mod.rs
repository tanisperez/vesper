//! The Wi-Fi, from NetworkManager.

mod agent;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_channel::{Receiver, Sender};
use futures_util::FutureExt as _;
use futures_util::future::{Either, select};
use vesper_core::wifi::{Band, Link, Network, Security, Signal, Wifi, sorted};
use zbus::{ObjectPath, OwnedObjectPath, OwnedVariant, Variant};

use agent::Agent;
pub use agent::Password;

use crate::bus::{self, Bus, Object, Objects, get};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const OBJECTS: &str = "/org/freedesktop";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const SAVED: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const MANAGER: Object = Object {
    service: SERVICE,
    path: ROOT,
    interface: SERVICE,
};
/// The kind of device that is a Wi-Fi card.
const WIFI: u32 = 2;

/// What can be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Enable(bool),
    /// Looks again for the networks around.
    Scan,
    /// The network with that name. The state asks for its password when none is given nor saved, or when it is
    /// not right.
    Connect(Vec<u8>, Option<Password>),
    /// One that does not say its name. Without a password it is an open one.
    Hidden(Vec<u8>, Option<Password>),
    /// What the state asks for.
    Give(Password),
    /// Gives up the network whose password is asked for.
    Cancel,
}

/// Tells the state each time it changes and does what is asked, until one of both ends.
pub async fn run(requests: Receiver<Request>, states: Sender<Wifi>) {
    let bus = match Bus::system().await {
        Ok(bus) => bus,
        Err(error) => return log::warn!("no system bus for the Wi-Fi: {error}"),
    };
    let (changed, changes) = async_channel::unbounded();
    let agent = Agent::new(changed);
    let (own, asking) = (bus.clone(), agent.clone());
    let saved = Arc::new(Mutex::new(Saved::new()));
    let follow = async move {
        let rules = [bus::changes(ROOT), bus::objects(OBJECTS)];
        let read = |bus: Bus| {
            let (agent, saved) = (asking.clone(), saved.clone());
            let read = async move {
                let objects = bus.objects(SERVICE, OBJECTS).await;
                let known = std::mem::take(&mut *lock(&saved));
                let known = read_saved(&bus, &objects, known).await;
                let mut wifi = state(&objects, &known);
                *lock(&saved) = known;
                wifi.asks = agent.asks().filter(|_| wifi.enabled);
                wifi
            };
            read.boxed()
        };
        if let Err(error) = own.follow(&rules, Some(changes), &states, read).await {
            log::warn!("the Wi-Fi is not followed: {error}");
        }
        states.is_closed()
    };
    let (served, serving) = (bus.clone(), agent.clone());
    let answer = async move {
        // The connection made for the last network, which goes away if its password is never given.
        let mut made = None;
        let replaces = |new: &Request, old: &Request| {
            std::mem::discriminant(new) == std::mem::discriminant(old)
        };
        while let Some(next) = bus::next_requests(&requests, replaces).await {
            for request in next {
                match answer(&bus, &agent, &mut made, request.clone()).await {
                    Ok(()) => {}
                    // It refuses to look twice in a few seconds.
                    Err(error) if request == Request::Scan => log::debug!("no scan: {error}"),
                    Err(error) => log::warn!("could not change the Wi-Fi: {error}"),
                }
            }
        }
    };
    let serve = async move {
        if let Err(error) = serving.serve(&served).await {
            log::warn!("no passwords for the Wi-Fi: {error}");
        }
    };
    let answer = async move {
        let (answer, serve) = (std::pin::pin!(answer), std::pin::pin!(serve));
        if let Either::Right(((), answer)) = select(answer, serve).await {
            answer.await;
        }
    };
    bus::until_one_ends(follow, answer).await;
}

async fn answer(
    bus: &Bus,
    agent: &Agent,
    made: &mut Option<OwnedObjectPath>,
    request: Request,
) -> zbus::Result<()> {
    let ssid = match request {
        Request::Enable(enable) => {
            let enable = Variant::from(enable);
            return bus.set(MANAGER, "WirelessEnabled", enable).await;
        }
        Request::Give(password) => {
            agent.answer(Some(password));
            return Ok(());
        }
        Request::Cancel => {
            let made = made.take().filter(|_| agent.answer(None));
            let Some(made) = made else {
                return Ok(());
            };
            let made = Object {
                service: SERVICE,
                path: made.as_str(),
                interface: SAVED,
            };
            return bus.call(made, "Delete", &()).await.map(drop);
        }
        Request::Hidden(ssid, password) => return hidden(bus, agent, ssid, password).await,
        Request::Scan => None,
        Request::Connect(ssid, password) => Some((ssid, password)),
    };
    let objects = bus.objects(SERVICE, OBJECTS).await;
    let Some(card) = card(&objects) else {
        return Ok(());
    };
    let nothing = HashMap::<String, OwnedVariant>::new();
    let Some((ssid, password)) = ssid else {
        let card = Object {
            service: SERVICE,
            path: card.as_str(),
            interface: WIRELESS,
        };
        return bus.call(card, "RequestScan", &(nothing)).await.map(drop);
    };
    *made = None;
    agent.want(&ssid, password);
    let any = ObjectPath::try_from("/")?;
    let saved = read_saved(bus, &objects, Saved::new()).await;
    let saved = saved.into_iter().find(|(_, name)| *name == ssid);
    if let Some((saved, _)) = saved {
        let body = (saved, card, any);
        return bus
            .call(MANAGER, "ActivateConnection", &body)
            .await
            .map(drop);
    }
    let Some(point) = best(&objects, card, &ssid) else {
        return Ok(());
    };
    // The rest of the settings are the ones that the access point needs.
    let settings = HashMap::<String, HashMap<String, OwnedVariant>>::new();
    let body = (settings, card, point);
    let answer = bus.call(MANAGER, "AddAndActivateConnection", &body).await?;
    let (connection, _) = answer
        .body()
        .deserialize::<(OwnedObjectPath, OwnedObjectPath)>()?;
    *made = Some(connection);
    Ok(())
}

/// Enters a network that is not in the list. It is not kept when nobody answers.
async fn hidden(
    bus: &Bus,
    agent: &Agent,
    ssid: Vec<u8>,
    password: Option<Password>,
) -> zbus::Result<()> {
    let objects = bus.objects(SERVICE, OBJECTS).await;
    let Some(card) = card(&objects) else {
        return Ok(());
    };
    let mut settings = HashMap::from([(
        "802-11-wireless",
        HashMap::from([
            ("ssid", Variant::from(ssid.clone())),
            ("hidden", true.into()),
        ]),
    )]);
    if password.is_some() {
        let security = HashMap::from([("key-mgmt", Variant::from("wpa-psk"))]);
        settings.insert("802-11-wireless-security", security);
    }
    agent.want(&ssid, password);
    let body = (settings, card, ObjectPath::try_from("/")?);
    let answer = bus.call(MANAGER, "AddAndActivateConnection", &body).await?;
    let (saved, active) = answer
        .body()
        .deserialize::<(OwnedObjectPath, OwnedObjectPath)>()?;
    let bus = bus.clone();
    // It takes long, and its password may be asked for meanwhile.
    std::thread::spawn(move || {
        if let Err(error) = async_io::block_on(keep(&bus, &saved, &active)) {
            log::warn!("could not forget the hidden network: {error}");
        }
    });
    Ok(())
}

/// Waits for the connection to be on, and deletes it when it ends before.
async fn keep(bus: &Bus, saved: &OwnedObjectPath, active: &OwnedObjectPath) -> zbus::Result<()> {
    const ACTIVATING: u32 = 1;
    const ACTIVATED: u32 = 2;
    let active = Object {
        service: SERVICE,
        path: active.as_str(),
        interface: ACTIVE,
    };
    loop {
        async_io::Timer::after(std::time::Duration::from_secs(1)).await;
        match get::<u32>(&bus.properties(active).await, "State") {
            Some(ACTIVATED) => return Ok(()),
            Some(ACTIVATING) => {}
            _ => break,
        }
    }
    let saved = Object {
        service: SERVICE,
        path: saved.as_str(),
        interface: SAVED,
    };
    bus.call(saved, "Delete", &()).await.map(drop)
}

fn card(objects: &Objects) -> Option<&OwnedObjectPath> {
    let is_card = |interfaces: &&HashMap<String, bus::Properties>| {
        let device = interfaces.get(DEVICE);
        device.and_then(|device| get(device, "DeviceType")) == Some(WIFI)
    };
    let cards = objects
        .iter()
        .filter(|(_, interfaces)| is_card(interfaces))
        .map(|(path, _)| path);
    // With several, always the same.
    cards.min_by_key(|path| path.as_str())
}

/// The points around, of the card.
fn points(objects: &Objects, card: &OwnedObjectPath) -> Vec<(OwnedObjectPath, bus::Properties)> {
    let wireless = objects.get(card).and_then(|card| card.get(WIRELESS));
    let paths = wireless.and_then(|card| get::<Vec<OwnedObjectPath>>(card, "AccessPoints"));
    let points = paths.unwrap_or_default().into_iter().filter_map(|path| {
        let mut point = bus::Properties::new();
        for (name, value) in objects.get(&path)?.get(POINT)? {
            point.insert(name.clone(), value.try_clone().ok()?);
        }
        Some((path, point))
    });
    points.collect()
}

fn best(objects: &Objects, card: &OwnedObjectPath, ssid: &[u8]) -> Option<OwnedObjectPath> {
    let named = points(objects, card)
        .into_iter()
        .filter(|(_, point)| get::<Vec<u8>>(point, "Ssid").as_deref() == Some(ssid));
    named
        .max_by_key(|(_, point)| get::<u8>(point, "Strength"))
        .map(|(path, _)| path)
}

/// The connections that the card can use now, with the names of their networks.
type Saved = HashMap<OwnedObjectPath, Vec<u8>>;

fn lock(saved: &Mutex<Saved>) -> MutexGuard<'_, Saved> {
    saved.lock().unwrap_or_else(PoisonError::into_inner)
}

/// It only asks for the ones that are not `known`: the signals of the networks change all the time.
async fn read_saved(bus: &Bus, objects: &Objects, mut known: Saved) -> Saved {
    let device = card(objects).and_then(|card| objects.get(card)?.get(DEVICE));
    let paths =
        device.and_then(|device| get::<Vec<OwnedObjectPath>>(device, "AvailableConnections"));
    let mut saved = Saved::new();
    for path in paths.unwrap_or_default() {
        if let Some(name) = known.remove(&path) {
            saved.insert(path, name);
            continue;
        }
        let connection = Object {
            service: SERVICE,
            path: path.as_str(),
            interface: SAVED,
        };
        let Ok(answer) = bus.call(connection, "GetSettings", &()).await else {
            continue;
        };
        let settings = answer
            .body()
            .deserialize::<HashMap<String, bus::Properties>>();
        let name = settings.ok().and_then(|settings| {
            let wireless = settings.get("802-11-wireless")?;
            get::<Vec<u8>>(wireless, "ssid")
        });
        if let Some(name) = name {
            saved.insert(path, name);
        }
    }
    saved
}

fn state(objects: &Objects, saved: &Saved) -> Wifi {
    let none = bus::Properties::new();
    let manager = objects.iter().find(|(path, _)| path.as_str() == ROOT);
    let manager = manager.and_then(|(_, manager)| manager.get(SERVICE));
    let manager = manager.unwrap_or(&none);
    let Some(card) = card(objects) else {
        return Wifi::default();
    };
    let link = |name: &str| objects.get(card)?.get(name);
    let device = link(DEVICE).unwrap_or(&none);
    let link = match get::<u32>(device, "State").unwrap_or_default() {
        100 => Link::Connected,
        40..=90 => Link::Connecting,
        _ => Link::None,
    };
    // The point that it goes to, which the card does not say until it arrives.
    let active = get::<OwnedObjectPath>(device, "ActiveConnection").and_then(|active| {
        get::<OwnedObjectPath>(objects.get(&active)?.get(ACTIVE)?, "SpecificObject")
    });
    let used = objects
        .get(card)
        .and_then(|card| get::<OwnedObjectPath>(card.get(WIRELESS)?, "ActiveAccessPoint"))
        .filter(|point| point.as_str() != "/")
        .or(active);
    let networks = points(objects, card)
        .into_iter()
        .filter_map(|(path, point)| {
            let own = if used.as_ref() == Some(&path) {
                link
            } else {
                Link::None
            };
            let mut network = network(&point, own)?;
            network.saved = saved.values().any(|name| *name == network.ssid);
            Some(network)
        });
    let enabled = get(manager, "WirelessEnabled").unwrap_or_default();
    Wifi {
        present: true,
        enabled,
        blocked: get(manager, "WirelessHardwareEnabled") == Some(false),
        networks: match enabled {
            true => sorted(networks.collect()),
            false => Vec::new(),
        },
        asks: None,
    }
}

fn network(point: &bus::Properties, link: Link) -> Option<Network> {
    /// It is WEP when it says nothing else.
    const PRIVACY: u32 = 0x1;
    /// The ways to know who enters. The other ones cipher without a password.
    const SHARED: u32 = 0x100;
    const SAE: u32 = 0x400;
    const ACCOUNT: u32 = 0x200 | 0x2000;
    let flags = |name| get::<u32>(point, name).unwrap_or_default();
    let ways = flags("WpaFlags") | flags("RsnFlags");
    let security = match ways {
        _ if ways & SHARED != 0 => Security::Password(8),
        _ if ways & SAE != 0 => Security::Password(1),
        _ if ways & ACCOUNT != 0 => Security::Account,
        0 if flags("Flags") & PRIVACY != 0 => Security::Password(5),
        _ => Security::Open,
    };
    Some(Network {
        ssid: get(point, "Ssid")?,
        signal: Signal::of(get(point, "Strength")?),
        band: Band::of(flags("Frequency")),
        security,
        saved: false,
        link,
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn properties(values: Vec<(&str, Variant<'static>)>) -> bus::Properties {
        let owned = |value: Variant<'static>| value.try_into_owned().expect("a value");
        let values = values.into_iter();
        values
            .map(|(name, value)| (name.to_string(), owned(value)))
            .collect()
    }

    fn path(path: &'static str) -> ObjectPath<'static> {
        ObjectPath::try_from(path).expect("a path")
    }

    fn objects(device_state: u32, enabled: bool) -> Objects {
        let point = |ssid: &str, strength: u8, frequency: u32, rsn: u32| {
            let values = vec![
                ("Ssid", Variant::from(ssid.as_bytes().to_vec())),
                ("Strength", strength.into()),
                ("Frequency", frequency.into()),
                ("RsnFlags", rsn.into()),
            ];
            HashMap::from([(POINT.to_string(), properties(values))])
        };
        let card = HashMap::from([
            (
                DEVICE.to_string(),
                properties(vec![
                    ("DeviceType", WIFI.into()),
                    ("State", device_state.into()),
                    ("ActiveConnection", path("/active").into()),
                ]),
            ),
            (
                WIRELESS.to_string(),
                properties(vec![
                    ("ActiveAccessPoint", path("/").into()),
                    (
                        "AccessPoints",
                        vec![path("/a"), path("/b"), path("/gone")].into(),
                    ),
                ]),
            ),
        ]);
        let active = properties(vec![("SpecificObject", path("/b").into())]);
        let manager = properties(vec![("WirelessEnabled", enabled.into())]);
        Objects::from([
            (
                path(ROOT).into(),
                HashMap::from([(SERVICE.to_string(), manager)]),
            ),
            (path("/card").into(), card),
            (
                path("/active").into(),
                HashMap::from([(ACTIVE.to_string(), active)]),
            ),
            (path("/a").into(), point("cafe", 90, 2412, 0)),
            (path("/b").into(), point("home", 60, 5180, 0x100)),
        ])
    }

    #[test]
    fn the_network_on_its_way_is_the_current_one() {
        let saved = Saved::from([(path("/s").into(), b"home".to_vec())]);
        let wifi = state(&objects(50, true), &saved);
        let current = wifi.current().expect("a network");
        assert_eq!(
            (current.name().as_str(), current.link),
            ("home", Link::Connecting)
        );
        assert_eq!(
            (current.band, current.security),
            (Band::Ghz5, Security::Password(8))
        );
        assert_eq!(wifi.networks.len(), 2);
        assert!(current.saved);
        let other = &wifi.networks[1];
        assert!(other.security == Security::Open && !other.saved);
        assert!(state(&objects(30, true), &Saved::new()).current().is_none());
    }

    #[test]
    fn without_a_card_or_turned_off_there_are_no_networks() {
        assert_eq!(state(&Objects::new(), &Saved::new()), Wifi::default());
        let off = state(&objects(20, false), &Saved::new());
        assert!(off.present && !off.enabled && off.networks.is_empty());
    }

    #[test]
    fn a_ciphered_network_may_have_no_password() {
        let security = |flags: u32, rsn: u32| {
            let point = properties(vec![
                ("Ssid", Variant::from(b"x".to_vec())),
                ("Strength", 50_u8.into()),
                ("Flags", flags.into()),
                ("RsnFlags", rsn.into()),
            ]);
            network(&point, Link::None).expect("a network").security
        };
        assert_eq!(security(1, 0), Security::Password(5), "WEP");
        assert_eq!(security(1, 0x100 | 0x400), Security::Password(8), "WPA2");
        assert_eq!(security(1, 0x400), Security::Password(1), "WPA3");
        assert_eq!(security(1, 0x200), Security::Account);
        assert_eq!(security(1, 0x800), Security::Open, "enhanced open");
        assert_eq!(security(0, 0), Security::Open);
    }
}
