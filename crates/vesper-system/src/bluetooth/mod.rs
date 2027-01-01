//! The Bluetooth, from BlueZ.

mod agent;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use async_channel::{Receiver, Sender};
use futures_util::future::{Either, select};
use futures_util::stream::FuturesUnordered;
use futures_util::{FutureExt as _, StreamExt as _};
use vesper_core::bluetooth::{Bluetooth, Device, Kind};
use zbus::{ObjectPath, Variant};

use agent::Agent;

use crate::bus::{self, Bus, Object, Objects, Properties, get};

const SERVICE: &str = "org.bluez";
const ROOT: &str = "/org/bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";

/// What can be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Enable(bool),
    /// A device, by its id.
    Connect(String),
    Disconnect(String),
    /// The others see the computer.
    Show(bool),
    /// Looks for the devices around.
    Look(bool),
    Pair(String),
    /// Whether the code that the state asks about is the one of the device.
    Confirm(bool),
    Forget(String),
}

impl Request {
    /// The device that it keeps busy.
    fn device(&self) -> Option<&String> {
        match self {
            Request::Connect(id)
            | Request::Disconnect(id)
            | Request::Pair(id)
            | Request::Forget(id) => Some(id),
            Request::Enable(_) | Request::Show(_) | Request::Look(_) | Request::Confirm(_) => None,
        }
    }
}

/// The devices that are connecting or disconnecting: BlueZ does not say it.
#[derive(Clone, Default)]
struct Busy(Arc<Mutex<BTreeSet<String>>>);

impl Busy {
    fn change(&self, change: impl FnOnce(&mut BTreeSet<String>) -> bool) -> bool {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Tells the state each time it changes and does what is asked, until one of both ends.
pub async fn run(requests: Receiver<Request>, states: Sender<Bluetooth>) {
    let bus = match Bus::system().await {
        Ok(bus) => bus,
        Err(error) => return log::warn!("no system bus for the Bluetooth: {error}"),
    };
    let busy = Busy::default();
    let (nudge, nudges) = async_channel::unbounded();
    let agent = Agent::new(nudge.clone());
    let (own, known, asking) = (bus.clone(), busy.clone(), agent.clone());
    let follow = async move {
        let rules = [bus::changes(ROOT), bus::objects("/")];
        let read = |bus: Bus| {
            let (busy, agent) = (known.clone(), asking.clone());
            async move {
                let objects = bus.objects(SERVICE, "/").await;
                let mut state = state(&objects, |id| busy.change(|busy| busy.contains(id)));
                state.asks = agent.asks();
                state
            }
            .boxed()
        };
        if let Err(error) = own.follow(&rules, Some(nudges), &states, read).await {
            log::warn!("the Bluetooth is not followed: {error}");
        }
        states.is_closed()
    };
    let answer = async move {
        // A device that is not around takes many seconds to fail, and the others do not wait for it.
        let mut running = FuturesUnordered::new();
        loop {
            let ended = async {
                if running.next().await.is_none() {
                    std::future::pending::<()>().await;
                }
            };
            let next = match select(std::pin::pin!(requests.recv()), std::pin::pin!(ended)).await {
                Either::Left((Ok(request), _)) => request,
                Either::Left((Err(_), _)) => return,
                Either::Right(_) => continue,
            };
            if let Request::Confirm(same) = next {
                agent.answer(same);
                continue;
            }
            let (bus, busy, nudge) = (bus.clone(), busy.clone(), nudge.clone());
            let agent = agent.clone();
            running.push(async move {
                let device = next.device().cloned();
                if let Some(id) = &device
                    && !busy.change(|busy| busy.insert(id.clone()))
                {
                    return;
                }
                let _ = nudge.try_send(());
                if let Err(error) = answer(&bus, &agent, &next).await {
                    log::warn!("could not change the Bluetooth: {error}");
                }
                if let Some(id) = &device {
                    busy.change(|busy| busy.remove(id));
                    let _ = nudge.try_send(());
                }
            });
        }
    };
    bus::until_one_ends(follow, answer).await;
}

async fn answer(bus: &Bus, agent: &Agent, request: &Request) -> zbus::Result<()> {
    let device = |path| Object {
        service: SERVICE,
        path,
        interface: DEVICE,
    };
    match request {
        Request::Enable(on) => set_adapter(bus, "Powered", *on).await,
        Request::Show(on) => set_adapter(bus, "Discoverable", *on).await,
        Request::Look(on) => {
            let objects = bus.objects(SERVICE, "/").await;
            let Some((path, _)) = adapter(&objects) else {
                return Ok(());
            };
            let method = match on {
                true => "StartDiscovery",
                false => "StopDiscovery",
            };
            bus.call(adapter_at(path), method, &()).await.map(drop)
        }
        Request::Pair(id) => {
            agent.register(bus).await?;
            agent.want(Some(id));
            let paired = bus.call(device(id), "Pair", &()).await;
            agent.want(None);
            paired?;
            // So it connects by itself from now on.
            bus.set(device(id), "Trusted", Variant::from(true)).await?;
            bus.call(device(id), "Connect", &()).await.map(drop)
        }
        Request::Forget(id) => {
            let Some((adapter, _)) = id.rsplit_once('/') else {
                return Ok(());
            };
            let path = ObjectPath::try_from(id.as_str())?;
            let adapter = adapter_at(adapter);
            bus.call(adapter, "RemoveDevice", &(path)).await.map(drop)
        }
        // It was answered before.
        Request::Confirm(_) => Ok(()),
        Request::Connect(id) => bus.call(device(id), "Connect", &()).await.map(drop),
        Request::Disconnect(id) => bus.call(device(id), "Disconnect", &()).await.map(drop),
    }
}

fn adapter_at(path: &str) -> Object<'_> {
    Object {
        service: SERVICE,
        path,
        interface: ADAPTER,
    }
}

async fn set_adapter(bus: &Bus, name: &str, on: bool) -> zbus::Result<()> {
    let objects = bus.objects(SERVICE, "/").await;
    let Some((path, _)) = adapter(&objects) else {
        return Ok(());
    };
    bus.set(adapter_at(path), name, Variant::from(on)).await
}

/// With several, always the same.
fn adapter(objects: &Objects) -> Option<(&str, &Properties)> {
    let adapters = objects
        .iter()
        .filter_map(|(path, interfaces)| Some((path.as_str(), interfaces.get(ADAPTER)?)));
    adapters.min_by_key(|(path, _)| *path)
}

fn state(objects: &Objects, busy: impl Fn(&str) -> bool) -> Bluetooth {
    let Some((adapter, properties)) = adapter(objects) else {
        return Bluetooth::default();
    };
    let enabled = get(properties, "Powered").unwrap_or_default();
    let all = objects
        .iter()
        .filter(|(path, _)| enabled && path.as_str().starts_with(&format!("{adapter}/")))
        .filter_map(|(path, interfaces)| {
            let device = interfaces.get(DEVICE)?;
            let battery = interfaces.get(BATTERY);
            let paired = get::<bool>(device, "Paired")?;
            // Without a name nobody knows which one it is.
            (paired || device.contains_key("Name")).then(|| {
                let own = Device {
                    id: path.to_string(),
                    // It has the address when the device says no name.
                    name: get(device, "Alias").unwrap_or_default(),
                    kind: kind(&get::<String>(device, "Icon").unwrap_or_default()),
                    connected: get(device, "Connected").unwrap_or_default(),
                    busy: busy(path.as_str()),
                    battery: battery.and_then(|battery| get(battery, "Percentage")),
                };
                (paired, own)
            })
        });
    let mut all: Vec<(bool, Device)> = all.collect();
    all.sort_by_cached_key(|(_, device)| (device.name.to_lowercase(), device.id.clone()));
    let (devices, near): (Vec<_>, Vec<_>) = all.into_iter().partition(|(paired, _)| *paired);
    let only = |all: Vec<(bool, Device)>| all.into_iter().map(|(_, device)| device).collect();
    let looking = get(properties, "Discovering").unwrap_or_default();
    Bluetooth {
        present: true,
        enabled,
        devices: only(devices),
        visible: enabled && get(properties, "Discoverable").unwrap_or_default(),
        looking,
        // The ones of an old search may be gone.
        near: if looking { only(near) } else { Vec::new() },
        asks: None,
    }
}

/// From the name of its icon.
fn kind(icon: &str) -> Kind {
    match icon {
        "audio-headset" | "audio-headphones" => Kind::Headphones,
        "audio-card" | "audio-speakers" => Kind::Speaker,
        "input-mouse" | "input-tablet" => Kind::Mouse,
        "input-keyboard" => Kind::Keyboard,
        "input-gaming" => Kind::Gamepad,
        "phone" => Kind::Phone,
        "computer" => Kind::Computer,
        _ => Kind::Other,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use pretty_assertions::assert_eq;

    fn object(
        path: &'static str,
        interfaces: Vec<(&str, Vec<(&str, Variant<'static>)>)>,
    ) -> (zbus::OwnedObjectPath, HashMap<String, Properties>) {
        let interfaces = interfaces.into_iter().map(|(name, values)| {
            let values = values
                .into_iter()
                .map(|(name, value)| (name.to_string(), value.try_into_owned().expect("a value")));
            (name.to_string(), values.collect())
        });
        let path = ObjectPath::try_from(path).expect("a path");
        (path.into(), interfaces.collect())
    }

    fn device(name: &'static str, paired: bool) -> Vec<(&'static str, Variant<'static>)> {
        vec![
            ("Alias", name.into()),
            ("Paired", paired.into()),
            ("Icon", "input-mouse".into()),
            ("Connected", true.into()),
        ]
    }

    fn objects(powered: bool) -> Objects {
        Objects::from([
            object(
                "/org/bluez/hci0",
                vec![(
                    ADAPTER,
                    vec![("Powered", powered.into()), ("Discovering", true.into())],
                )],
            ),
            object(
                "/org/bluez/hci0/dev_1",
                vec![(DEVICE, device("Mouse", true))],
            ),
            object(
                "/org/bluez/hci0/dev_2",
                vec![
                    (DEVICE, device("headset", true)),
                    (BATTERY, vec![("Percentage", 70_u8.into())]),
                ],
            ),
            object(
                "/org/bluez/hci0/dev_3",
                vec![(DEVICE, device("00-11-22", false))],
            ),
            object(
                "/org/bluez/hci0/dev_4",
                vec![(DEVICE, {
                    let mut named = device("Neighbour", false);
                    named.push(("Name", "Neighbour".into()));
                    named
                })],
            ),
        ])
    }

    #[test]
    fn only_the_paired_devices_are_there() {
        let bluetooth = state(&objects(true), |id| id.ends_with("dev_1"));
        let devices: Vec<_> = bluetooth
            .connected()
            .map(|device| (device.name.as_str(), device.battery, device.busy))
            .collect();
        assert_eq!(
            devices,
            [("headset", Some(70), false), ("Mouse", None, true)]
        );
        assert_eq!(bluetooth.devices[1].kind, Kind::Mouse);
        let near: Vec<_> = bluetooth.near.iter().map(|device| &device.name).collect();
        assert_eq!(near, ["Neighbour"]);
    }

    #[test]
    fn turned_off_it_has_no_devices() {
        let off = state(&objects(false), |_| false);
        assert!(off.present && !off.enabled && off.devices.is_empty());
        assert_eq!(state(&Objects::new(), |_| false), Bluetooth::default());
    }
}
