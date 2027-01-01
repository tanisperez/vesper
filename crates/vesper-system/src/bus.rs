//! The buses: the one of the system, where the services of the computer tell what changes, and the one of the
//! session.

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use futures_util::StreamExt as _;
use futures_util::future::{BoxFuture, Either, select};
use futures_util::stream::select_all;
use zbus::proxy::MethodFlags;
use zbus::{
    Connection, DynamicType, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant,
    Variant,
};

/// What a service with many objects has to tell them.
const MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
/// The signals that wait while the state is read. With the default of the library, a burst would stop the
/// connection and the answers would never come.
const QUEUE: NonZeroUsize = NonZeroUsize::MIN.saturating_add(4095);
/// One change comes as several signals: they are read together.
const SETTLE: Duration = Duration::from_millis(40);

/// The properties of an object.
pub type Properties = HashMap<String, OwnedVariant>;

/// The objects of a service, with the properties of each of their interfaces.
pub type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

/// The property with that name, `None` when it is missing or of another type.
pub fn get<T: TryFrom<OwnedVariant>>(properties: &Properties, name: &str) -> Option<T> {
    properties.get(name)?.try_clone().ok()?.try_into().ok()
}

/// An object of a service.
#[derive(Debug, Clone, Copy)]
pub struct Object<'a> {
    pub service: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
}

/// A connection to one of the buses.
#[derive(Clone)]
pub struct Bus(Connection);

impl Bus {
    pub async fn system() -> zbus::Result<Self> {
        Connection::system().await.map(Self)
    }

    pub async fn session() -> zbus::Result<Self> {
        Connection::session().await.map(Self)
    }

    pub fn connection(&self) -> &Connection {
        &self.0
    }

    /// Whether that name of the bus is of this connection.
    pub async fn owns(&self, name: &str) -> bool {
        let bus = Object {
            service: "org.freedesktop.DBus",
            path: "/org/freedesktop/DBus",
            interface: "org.freedesktop.DBus",
        };
        let answer = self.call(bus, "GetNameOwner", &(name)).await;
        let owner = answer.and_then(|answer| answer.body().deserialize::<String>());
        let own = self.0.unique_name().map(|name| name.to_string());
        owner.is_ok_and(|owner| Some(owner) == own)
    }

    pub async fn call<B>(&self, object: Object<'_>, method: &str, body: &B) -> zbus::Result<Message>
    where
        B: serde::Serialize + DynamicType + Sync,
    {
        let Object {
            service,
            path,
            interface,
        } = object;
        self.0
            .call_method(Some(service), path, Some(interface), method, body)
            .await
    }

    /// The same for what the administrator may have to allow, whose password is asked for. It waits for the user.
    /// For the services that have nothing in `body` to say so.
    pub async fn call_allowed<B>(
        &self,
        object: Object<'_>,
        method: &str,
        body: &B,
    ) -> zbus::Result<()>
    where
        B: serde::Serialize + DynamicType + Sync,
    {
        let Object {
            service,
            path,
            interface,
        } = object;
        let proxy = zbus::Proxy::new(&self.0, service, path, interface).await?;
        let flags = MethodFlags::ALLOW_INTERACTIVE_AUTH;
        let answer = proxy.call_with_flags::<_, _, ()>(method, flags, body).await;
        answer.map(drop)
    }

    /// Empty when the service does not run or has no such object.
    pub async fn properties(&self, object: Object<'_>) -> Properties {
        let all = Object {
            interface: "org.freedesktop.DBus.Properties",
            ..object
        };
        let answer = self.call(all, "GetAll", &(object.interface)).await;
        match answer.and_then(|answer| answer.body().deserialize::<Properties>()) {
            Ok(properties) => properties,
            Err(error) => {
                log::debug!("no {} at {}: {error}", object.interface, object.path);
                Properties::new()
            }
        }
    }

    pub async fn set(
        &self,
        object: Object<'_>,
        name: &str,
        value: Variant<'_>,
    ) -> zbus::Result<()> {
        let set = Object {
            interface: "org.freedesktop.DBus.Properties",
            ..object
        };
        let body = (object.interface, name, value);
        self.call(set, "Set", &body).await.map(drop)
    }

    /// All the objects of a service, from its manager at `path`. Empty when it does not run.
    pub async fn objects(&self, service: &str, path: &str) -> Objects {
        let manager = Object {
            service,
            path,
            interface: MANAGER,
        };
        let answer = self.call(manager, "GetManagedObjects", &()).await;
        match answer.and_then(|answer| answer.body().deserialize::<Objects>()) {
            Ok(objects) => objects,
            Err(error) => {
                log::debug!("no objects of {service}: {error}");
                Objects::new()
            }
        }
    }

    /// Sends the state that `read` gives, now and after the signals of `rules` or a nudge, only when it is
    /// another. It ends when nobody receives it.
    pub async fn follow<T: Clone + PartialEq>(
        &self,
        rules: &[zbus::Result<MatchRule<'static>>],
        nudges: Option<Receiver<()>>,
        states: &Sender<T>,
        read: impl Fn(Bus) -> BoxFuture<'static, T>,
    ) -> zbus::Result<()> {
        let mut signals = Vec::new();
        for rule in rules {
            let signal = MessageStream::for_match_rule(rule.clone()?, &self.0, Some(QUEUE)).await?;
            signals.push(signal.map(|signal| signal.map(drop)).boxed());
        }
        signals.extend(nudges.map(|nudges| nudges.map(Ok).boxed()));
        let mut signals = select_all(signals);
        let mut last = None;
        loop {
            let state = read(self.clone()).await;
            if last.as_ref() != Some(&state) {
                if states.send(state.clone()).await.is_err() {
                    return Ok(());
                }
                last = Some(state);
            }
            match signals.next().await {
                Some(signal) => signal?,
                None => return Ok(()),
            }
            async_io::Timer::after(SETTLE).await;
            while let Some(Some(signal)) = futures_util::FutureExt::now_or_never(signals.next()) {
                signal?;
            }
        }
    }
}

/// The signals that say that a property changed, in `path` and what is under it.
pub fn changes(path: &'static str) -> zbus::Result<MatchRule<'static>> {
    MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .path_namespace(path)
        .build()
}

/// The signals that say that an object came or went, from the manager at `path`.
pub fn objects(path: &'static str) -> zbus::Result<MatchRule<'static>> {
    MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(MANAGER)
        .path(path)
        .build()
}

/// Does in another thread what waits for a program or a disk, without stopping the service.
pub async fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (done, answer) = async_channel::bounded(1);
    std::thread::spawn(move || done.try_send(work()));
    answer.recv().await.ok()
}

/// Runs both halves of a service: `follow`, which says whether nobody listens any more, and `answer`.
pub async fn until_one_ends(follow: impl Future<Output = bool>, answer: impl Future<Output = ()>) {
    let (follow, answer) = (std::pin::pin!(follow), std::pin::pin!(answer));
    let both = select(follow, answer).await;
    // Without the signals, the requests still work.
    if let Either::Left((false, answer)) = both {
        answer.await;
    }
}

/// The next requests, without the ones that a later one `replaces`: a slider asks faster than the computer
/// answers. `None` when there will be no more.
pub async fn next_requests<R>(
    requests: &Receiver<R>,
    replaces: impl Fn(&R, &R) -> bool,
) -> Option<Vec<R>> {
    let mut next = vec![requests.recv().await.ok()?];
    while let Ok(request) = requests.try_recv() {
        if next.last().is_some_and(|last| replaces(&request, last)) {
            next.pop();
        }
        next.push(request);
    }
    Some(next)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn only_the_last_of_the_same_requests_counts() {
        let (sender, receiver) = async_channel::unbounded();
        for request in [("volume", 1), ("volume", 2), ("mute", 1), ("volume", 3)] {
            sender.try_send(request).expect("a request");
        }
        let next = || async_io::block_on(next_requests(&receiver, |new, old| new.0 == old.0));
        assert_eq!(
            next(),
            Some(vec![("volume", 2), ("mute", 1), ("volume", 3)])
        );
        sender.close();
        assert_eq!(next(), None);
    }

    #[test]
    fn a_property_of_another_type_is_missing() {
        let value = Variant::from(7_u32).try_into_owned().expect("a value");
        let properties = Properties::from([("State".to_string(), value)]);
        assert_eq!(get::<u32>(&properties, "State"), Some(7));
        assert_eq!(get::<String>(&properties, "State"), None);
        assert_eq!(get::<u32>(&properties, "Other"), None);
    }
}
