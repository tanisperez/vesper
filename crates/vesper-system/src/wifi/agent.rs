//! The agent that NetworkManager asks for the password of a network.
//!
//! It asks first the agent of the program that wanted the connection, so in a session of KDE too the panel of
//! Vesper asks for the networks chosen in it, and Plasma for all the others.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_channel::Sender;
use futures_util::StreamExt as _;
use vesper_core::wifi::Ask;
use zbus::message::Header;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant};

use super::SERVICE;
use crate::bus::{Bus, Object, Properties, get};

const PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
const MANAGER: Object<'_> = Object {
    service: SERVICE,
    path: "/org/freedesktop/NetworkManager/AgentManager",
    interface: "org.freedesktop.NetworkManager.AgentManager",
};
/// One for each session of a user.
const NAME: &str = "codes.tanis.vesper";
const SECURITY: &str = "802-11-wireless-security";
/// What NetworkManager says when it asks.
const MAY_ASK: u32 = 0x1;
const WAS_WRONG: u32 = 0x2;
/// The password is kept by an agent, not by NetworkManager.
const OF_AN_AGENT: u32 = 0x1;

type Settings = HashMap<String, Properties>;

/// The password of a network. It never goes to the log.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(pub String);

impl fmt::Debug for Password {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "Password")
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent")]
enum Refusal {
    #[zbus(error)]
    Bus(zbus::Error),
    /// NetworkManager then asks the next agent.
    NoSecrets(String),
    UserCanceled(String),
    AgentCanceled(String),
}

struct Pending {
    connection: OwnedObjectPath,
    ask: Ask,
    /// `None` when the user does not want.
    answer: Sender<Option<Password>>,
}

#[derive(Default)]
struct Keys {
    /// The network that the user chose last.
    wanted: Vec<u8>,
    /// The password that the user gave with it.
    given: Option<Password>,
    /// How many passwords were given for it.
    tried: u32,
    pending: Option<Pending>,
}

/// The questions, for the object of the bus and for the requests.
#[derive(Clone)]
pub struct Agent {
    keys: Arc<Mutex<Keys>>,
    changed: Sender<()>,
}

impl Agent {
    /// `changed` gets a message each time that it asks something or stops asking.
    pub fn new(changed: Sender<()>) -> Self {
        Self {
            keys: Arc::default(),
            changed,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Keys> {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self) {
        let _ = self.changed.try_send(());
    }

    /// The user chose that network, maybe with its password: it may only ask for that one.
    pub fn want(&self, ssid: &[u8], given: Option<Password>) {
        *self.lock() = Keys {
            wanted: ssid.to_vec(),
            given,
            ..Keys::default()
        };
        self.tell();
    }

    /// What it asks now.
    pub fn asks(&self) -> Option<Ask> {
        self.lock()
            .pending
            .as_ref()
            .map(|pending| pending.ask.clone())
    }

    /// Gives the password, or `None` to give up. It says whether something was asked.
    pub fn answer(&self, password: Option<Password>) -> bool {
        let mut keys = self.lock();
        keys.tried += u32::from(password.is_some());
        let pending = keys.pending.take();
        drop(keys);
        self.tell();
        pending.is_some_and(|pending| pending.answer.try_send(password).is_ok())
    }

    /// Offers the agent on that bus, again each time NetworkManager starts. It only ends with the bus.
    pub async fn serve(&self, bus: &Bus) -> zbus::Result<()> {
        let server = Server(self.clone());
        bus.connection().object_server().at(PATH, server).await?;
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.DBus")
            .member("NameOwnerChanged")
            .add_arg(SERVICE)
            .build()?;
        let mut owners = MessageStream::for_match_rule(rule, bus.connection(), None).await?;
        loop {
            if let Err(error) = bus.call(MANAGER, "Register", &(NAME)).await {
                log::debug!("NetworkManager does not take the agent: {error}");
            }
            loop {
                let Some(change) = owners.next().await else {
                    return Ok(());
                };
                let (_, _, new) = change?.body().deserialize::<(String, String, String)>()?;
                if !new.is_empty() {
                    break;
                }
            }
        }
    }
}

struct Server(Agent);

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    async fn get_secrets(
        &self,
        settings: Settings,
        path: OwnedObjectPath,
        setting: String,
        _hints: Vec<String>,
        flags: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<Settings, Refusal> {
        only_the_manager(&header, connection).await?;
        let none = |why: &str| Err(Refusal::NoSecrets(why.to_string()));
        if setting != SECURITY {
            return none("only the password of a Wi-Fi");
        }
        if !askable(&settings, flags) {
            return none("another agent has it");
        }
        let (sender, answer) = async_channel::bounded(1);
        {
            let mut keys = self.0.lock();
            let ssid = settings
                .get("802-11-wireless")
                .and_then(|wireless| get::<Vec<u8>>(wireless, "ssid"));
            let Some(ssid) = ssid.filter(|ssid| *ssid == keys.wanted) else {
                return none("it was not chosen here");
            };
            if let Some(given) = keys.given.take() {
                keys.tried += 1;
                return secrets(&settings, given);
            }
            let wrong = if flags & WAS_WRONG != 0 {
                keys.tried
            } else {
                0
            };
            keys.pending = Some(Pending {
                connection: path,
                ask: Ask { ssid, wrong },
                answer: sender,
            });
        }
        self.0.tell();
        match answer.recv().await {
            Ok(Some(password)) => secrets(&settings, password),
            Ok(None) => Err(Refusal::UserCanceled("the user gave up".to_string())),
            Err(_) => Err(Refusal::AgentCanceled("not asked any more".to_string())),
        }
    }

    async fn cancel_get_secrets(
        &self,
        path: OwnedObjectPath,
        _setting: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        only_the_manager(&header, connection).await?;
        let mut keys = self.0.lock();
        keys.pending.take_if(|pending| pending.connection == path);
        drop(keys);
        self.0.tell();
        Ok(())
    }

    /// NetworkManager keeps the passwords that are given here.
    fn save_secrets(&self, _settings: Settings, _path: OwnedObjectPath) {}

    fn delete_secrets(&self, _settings: Settings, _path: OwnedObjectPath) {}
}

/// Any program could ask the user for a password with this object.
async fn only_the_manager(header: &Header<'_>, connection: &Connection) -> Result<(), Refusal> {
    let owner = zbus::fdo::DBusProxy::new(connection).await?;
    let name = SERVICE.try_into()?;
    let owner = owner.get_name_owner(name).await;
    let sender = header.sender().map(|sender| sender.as_str());
    match owner {
        Ok(owner) if sender == Some(owner.as_str()) => Ok(()),
        _ => Err(Refusal::NoSecrets("only for NetworkManager".to_string())),
    }
}

/// Whether the user may be asked. The passwords that another agent keeps, as the wallet of KDE, are only asked
/// for when they were wrong.
fn askable(settings: &Settings, flags: u32) -> bool {
    let kept = settings
        .get(SECURITY)
        .and_then(|security| get::<u32>(security, "psk-flags"));
    let kept = kept.unwrap_or_default() & OF_AN_AGENT != 0;
    flags & WAS_WRONG != 0 || (flags & MAY_ASK != 0 && !kept)
}

fn secrets(settings: &Settings, password: Password) -> Result<Settings, Refusal> {
    let security = settings.get(SECURITY);
    let kind = security.and_then(|security| get::<String>(security, "key-mgmt"));
    let name = match kind.as_deref() {
        // WEP.
        Some("none" | "ieee8021x") => "wep-key0",
        _ => "psk",
    };
    let password: OwnedVariant = Variant::from(password.0).try_into_owned()?;
    let security = Properties::from([(name.to_string(), password)]);
    Ok(Settings::from([(SECURITY.to_string(), security)]))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn settings(values: Vec<(&str, Variant<'static>)>) -> Settings {
        let owned = |value: Variant<'static>| value.try_into_owned().expect("a value");
        let security = values
            .into_iter()
            .map(|(name, value)| (name.to_string(), owned(value)));
        Settings::from([(SECURITY.to_string(), security.collect())])
    }

    #[test]
    fn the_password_of_another_agent_is_only_asked_when_it_is_wrong() {
        let own = settings(vec![("psk-flags", 0_u32.into())]);
        let kept = settings(vec![("psk-flags", 1_u32.into())]);
        assert!(!askable(&own, 0), "nobody is there to answer");
        assert!(askable(&own, MAY_ASK) && askable(&Settings::new(), MAY_ASK));
        assert!(!askable(&kept, MAY_ASK));
        assert!(askable(&kept, MAY_ASK | WAS_WRONG));
    }

    #[test]
    fn the_password_goes_where_its_network_wants_it() {
        let given = |kind: &'static str| {
            let settings = settings(vec![("key-mgmt", kind.into())]);
            let secrets = secrets(&settings, Password("secret".to_string())).expect("secrets");
            let names = secrets.values().flat_map(HashMap::keys).cloned();
            names.collect::<Vec<_>>()
        };
        assert_eq!(given("wpa-psk"), ["psk"]);
        assert_eq!(given("sae"), ["psk"]);
        assert_eq!(given("none"), ["wep-key0"]);
    }

    #[test]
    fn a_password_is_never_written() {
        let password = Password("secret".to_string());
        assert_eq!(format!("{password:?}"), "Password");
    }

    #[test]
    fn an_answer_ends_the_question() {
        let (changed, changes) = async_channel::unbounded();
        let agent = Agent::new(changed);
        agent.want(b"home", None);
        assert!(!agent.answer(None), "nothing was asked");
        let (sender, answer) = async_channel::bounded(1);
        let ask = Ask {
            ssid: b"home".to_vec(),
            wrong: 0,
        };
        agent.lock().pending = Some(Pending {
            connection: OwnedObjectPath::try_from("/1").expect("a path"),
            ask: ask.clone(),
            answer: sender,
        });
        assert_eq!(agent.asks(), Some(ask));
        assert!(agent.answer(Some(Password("secret".to_string()))));
        assert_eq!(agent.asks(), None);
        assert_eq!(agent.lock().tried, 1);
        assert!(answer.try_recv().is_ok_and(|password| password.is_some()));
        assert!(changes.len() >= 2);
        agent.want(b"other", None);
        assert_eq!(agent.lock().tried, 0);
    }
}
