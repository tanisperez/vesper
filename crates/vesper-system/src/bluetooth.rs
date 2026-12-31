//! The Bluetooth, from BlueZ.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use async_channel::{Receiver, Sender};
use futures_util::future::{Either, select};
use futures_util::stream::FuturesUnordered;
use futures_util::{FutureExt as _, StreamExt as _};
use vesper_core::bluetooth::{Bluetooth, Device, Kind};
use zbus::Variant;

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
    let (own, known) = (bus.clone(), busy.clone());
    let follow = async move {
        let rules = [bus::changes(ROOT), bus::objects("/")];
        let read = |bus: Bus| {
            let busy = known.clone();
            async move {
                let objects = bus.objects(SERVICE, "/").await;
                state(&objects, |id| busy.change(|busy| busy.contains(id)))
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
            let (bus, busy, nudge) = (bus.clone(), busy.clone(), nudge.clone());
            running.push(async move {
                let device = match &next {
                    Request::Enable(_) => None,
                    Request::Connect(id) | Request::Disconnect(id) => Some(id.clone()),
                };
                if let Some(id) = &device
                    && !busy.change(|busy| busy.insert(id.clone()))
                {
                    return;
                }
                let _ = nudge.try_send(());
                if let Err(error) = answer(&bus, &next).await {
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

async fn answer(bus: &Bus, request: &Request) -> zbus::Result<()> {
    let device = |path| Object {
        service: SERVICE,
        path,
        interface: DEVICE,
    };
    match request {
        Request::Enable(enable) => {
            let objects = bus.objects(SERVICE, "/").await;
            let Some((path, _)) = adapter(&objects) else {
                return Ok(());
            };
            let adapter = Object {
                service: SERVICE,
                path,
                interface: ADAPTER,
            };
            bus.set(adapter, "Powered", Variant::from(*enable)).await
        }
        Request::Connect(id) => bus.call(device(id), "Connect", &()).await.map(drop),
        Request::Disconnect(id) => bus.call(device(id), "Disconnect", &()).await.map(drop),
    }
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
    let mut devices: Vec<Device> = objects
        .iter()
        .filter(|(path, _)| enabled && path.as_str().starts_with(&format!("{adapter}/")))
        .filter_map(|(path, interfaces)| {
            let device = interfaces.get(DEVICE)?;
            let battery = interfaces.get(BATTERY);
            get::<bool>(device, "Paired")?.then(|| Device {
                id: path.to_string(),
                // It has the address when the device says no name.
                name: get(device, "Alias").unwrap_or_default(),
                kind: kind(&get::<String>(device, "Icon").unwrap_or_default()),
                connected: get(device, "Connected").unwrap_or_default(),
                busy: busy(path.as_str()),
                battery: battery.and_then(|battery| get(battery, "Percentage")),
            })
        })
        .collect();
    devices.sort_by_cached_key(|device| (device.name.to_lowercase(), device.id.clone()));
    Bluetooth {
        present: true,
        enabled,
        devices,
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

    use pretty_assertions::assert_eq;
    use zbus::ObjectPath;

    use super::*;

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
                vec![(ADAPTER, vec![("Powered", powered.into())])],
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
                vec![(DEVICE, device("Neighbour", false))],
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
        assert_eq!(bluetooth.devices[0].kind, Kind::Mouse);
    }

    #[test]
    fn turned_off_it_has_no_devices() {
        let off = state(&objects(false), |_| false);
        assert!(off.present && !off.enabled && off.devices.is_empty());
        assert_eq!(state(&Objects::new(), |_| false), Bluetooth::default());
    }
}
