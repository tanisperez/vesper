//! The agent that BlueZ asks while a device is paired from here. The ones of other programs go to their agents.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_channel::Sender;
use vesper_core::bluetooth::Ask;
use zbus::message::Header;
use zbus::{Connection, ObjectPath};

use super::SERVICE;
use crate::bus::{Bus, Object};

const PATH: &str = "/codes/tanis/vesper/Pairing";
const MANAGER: Object<'_> = Object {
    service: SERVICE,
    path: "/org/bluez",
    interface: "org.bluez.AgentManager1",
};
/// It shows a code, and says yes or no.
const CAPABILITY: &str = "DisplayYesNo";
/// The code of the old headphones, which have no way to choose another one.
const OLD_CODE: &str = "0000";

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum Refusal {
    #[zbus(error)]
    Bus(zbus::Error),
    Rejected(String),
    Canceled(String),
}

#[derive(Default)]
struct Now {
    /// The device that the user is pairing.
    wanted: Option<String>,
    ask: Option<Ask>,
    answer: Option<Sender<bool>>,
}

#[derive(Clone)]
pub struct Agent {
    now: Arc<Mutex<Now>>,
    changed: Sender<()>,
}

impl Agent {
    /// `changed` gets a message each time that it asks something or stops asking.
    pub fn new(changed: Sender<()>) -> Self {
        Self {
            now: Arc::default(),
            changed,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn asks(&self) -> Option<Ask> {
        self.lock().ask.clone()
    }

    /// The user wants that device, or none any more.
    pub fn want(&self, device: Option<&str>) {
        *self.lock() = Now {
            wanted: device.map(str::to_string),
            ..Now::default()
        };
        let _ = self.changed.try_send(());
    }

    /// Whether the codes are the same.
    pub fn answer(&self, same: bool) {
        let mut now = self.lock();
        now.ask = None;
        let answer = now.answer.take();
        drop(now);
        if let Some(answer) = answer {
            let _ = answer.try_send(same);
        }
        let _ = self.changed.try_send(());
    }

    /// Offers it to BlueZ for what this connection pairs.
    pub async fn register(&self, bus: &Bus) -> zbus::Result<()> {
        let server = bus.connection().object_server();
        server.at(PATH, Server(self.clone())).await?;
        let path = ObjectPath::try_from(PATH)?;
        match bus
            .call(MANAGER, "RegisterAgent", &(path, CAPABILITY))
            .await
        {
            Err(zbus::Error::MethodError(name, _, _)) if name.ends_with(".AlreadyExists") => Ok(()),
            answer => answer.map(drop),
        }
    }

    fn show(&self, device: &ObjectPath<'_>, code: String) -> Result<(), Refusal> {
        let mut now = self.lock();
        if now.wanted.as_deref() != Some(device.as_str()) {
            return Err(Refusal::Rejected("it was not chosen here".to_string()));
        }
        now.ask = Some(Ask {
            device: device.to_string(),
            code,
            confirm: false,
        });
        drop(now);
        let _ = self.changed.try_send(());
        Ok(())
    }

    fn is_wanted(&self, device: &ObjectPath<'_>) -> Result<(), Refusal> {
        match self.lock().wanted.as_deref() == Some(device.as_str()) {
            true => Ok(()),
            false => Err(Refusal::Rejected("it was not chosen here".to_string())),
        }
    }
}

struct Server(Agent);

#[zbus::interface(name = "org.bluez.Agent1")]
impl Server {
    fn release(&self) {}

    async fn request_confirmation(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        only_bluez(&header, connection).await?;
        self.0.show(&device, code(passkey))?;
        let (sender, answer) = async_channel::bounded(1);
        {
            let mut now = self.0.lock();
            now.answer = Some(sender);
            if let Some(ask) = &mut now.ask {
                ask.confirm = true;
            }
        }
        let _ = self.0.changed.try_send(());
        match answer.recv().await {
            Ok(true) => Ok(()),
            Ok(false) => Err(Refusal::Rejected("the codes are not the same".to_string())),
            Err(_) => Err(Refusal::Canceled("not asked any more".to_string())),
        }
    }

    async fn display_passkey(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
        _entered: u16,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        only_bluez(&header, connection).await?;
        self.0.show(&device, code(passkey))
    }

    async fn display_pin_code(
        &self,
        device: ObjectPath<'_>,
        pincode: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        only_bluez(&header, connection).await?;
        self.0.show(&device, pincode)
    }

    async fn request_pin_code(
        &self,
        device: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<String, Refusal> {
        only_bluez(&header, connection).await?;
        self.0.is_wanted(&device)?;
        Ok(OLD_CODE.to_string())
    }

    /// It has no code at all, and the user already chose it.
    async fn request_authorization(
        &self,
        device: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        only_bluez(&header, connection).await?;
        self.0.is_wanted(&device)
    }

    async fn authorize_service(
        &self,
        device: ObjectPath<'_>,
        _service: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        only_bluez(&header, connection).await?;
        self.0.is_wanted(&device)
    }

    async fn cancel(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        only_bluez(&header, connection).await?;
        let mut now = self.0.lock();
        (now.ask, now.answer) = (None, None);
        drop(now);
        let _ = self.0.changed.try_send(());
        Ok(())
    }
}

/// Always six numbers, as the device shows it.
fn code(passkey: u32) -> String {
    format!("{passkey:06}")
}

/// Any program could show the user a code with this object.
async fn only_bluez(header: &Header<'_>, connection: &Connection) -> Result<(), Refusal> {
    let owner = zbus::fdo::DBusProxy::new(connection).await?;
    let owner = owner.get_name_owner(SERVICE.try_into()?).await;
    let sender = header.sender().map(|sender| sender.as_str());
    match owner {
        Ok(owner) if sender == Some(owner.as_str()) => Ok(()),
        _ => Err(Refusal::Rejected("only for BlueZ".to_string())),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn only_the_chosen_device_shows_its_code() {
        let (changed, _changes) = async_channel::unbounded();
        let agent = Agent::new(changed);
        let device = ObjectPath::try_from("/org/bluez/hci0/dev_1").expect("a path");
        assert!(agent.show(&device, code(42)).is_err());
        agent.want(Some(device.as_str()));
        assert!(agent.show(&device, code(42)).is_ok());
        assert_eq!(agent.asks().map(|ask| ask.code).as_deref(), Some("000042"));
        agent.answer(true);
        assert_eq!(agent.asks(), None);
    }
}
