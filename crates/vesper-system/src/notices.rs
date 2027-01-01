//! The notifications of the applications: Vesper is the `org.freedesktop.Notifications` of its session.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use async_channel::{Receiver, Sender};
use chrono::Local;
use futures_util::FutureExt as _;
use vesper_core::notices::{Action, Manners, Notice, Notices, Stay};
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::object_server::SignalEmitter;
use zbus::{MatchRule, OwnedVariant, Variant};

use crate::bus::{self, Bus, Object, get};

pub(crate) const NAME: &str = "org.freedesktop.Notifications";
pub(crate) const PATH: &str = "/org/freedesktop/Notifications";
/// The file of a picture to show whole, in the notices of Vesper itself.
pub(crate) const PICTURE: &str = "x-vesper-picture";

/// Why a notice went away, in the numbers of the protocol.
const EXPIRED: u32 = 1;
const DISMISSED: u32 = 2;
const CLOSED: u32 = 3;

/// What can be asked. The numbers are the ids of the notices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Do not disturb.
    Silence(bool),
    /// How the user wants to hear of them.
    Manners(Manners),
    /// Whether a window has the whole screen.
    FullScreen(bool),
    Act(u32, String),
    /// Off the screen because its time ended.
    Hide(u32),
    Dismiss(u32),
    DismissAll,
    /// The user looked at all of them.
    See,
}

/// The notices, for the object of the bus and for the requests.
#[derive(Clone)]
struct Shared {
    notices: Arc<Mutex<Notices>>,
    changed: Sender<()>,
}

impl Shared {
    fn change<T>(&self, change: impl FnOnce(&mut Notices) -> T) -> T {
        let mut notices = self.notices.lock().unwrap_or_else(PoisonError::into_inner);
        let answer = change(&mut notices);
        drop(notices);
        let _ = self.changed.try_send(());
        answer
    }
}

/// A notice of Vesper itself. An urgent one stays until the user sees it.
pub async fn tell(title: &str, body: &str, urgent: bool) {
    let done = async {
        let bus = Bus::session().await?;
        let notices = Object {
            service: NAME,
            path: PATH,
            interface: NAME,
        };
        let hint = match urgent {
            true => ("urgency", Variant::from(2_u8)),
            false => ("transient", Variant::from(true)),
        };
        let hints = HashMap::from([hint]);
        let actions: [&str; 0] = [];
        let notice = (
            "Vesper",
            0_u32,
            "",
            title,
            body,
            actions.as_slice(),
            hints,
            -1_i32,
        );
        bus.call(notices, "Notify", &notice).await.map(drop)
    };
    let done: zbus::Result<()> = done.await;
    if let Err(error) = done {
        log::warn!("{title} is not told: {error}");
    }
}

struct Server(Shared);

#[zbus::interface(name = "org.freedesktop.Notifications", spawn = false)]
impl Server {
    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> u32 {
        let texts = (app_name, summary, body);
        let notice = notice(replaces_id, texts, &actions, &hints, expire_timeout);
        let (id, old) = self.0.change(|notices| notices.add(notice));
        for old in old {
            let _ = Self::notification_closed(&emitter, old, EXPIRED).await;
        }
        id
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        if self.0.change(|notices| notices.remove(id)) {
            let _ = Self::notification_closed(&emitter, id, CLOSED).await;
        }
    }

    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["actions", "body", "persistence"]
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("Vesper", "tanis.codes", env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

fn notice(
    id: u32,
    (application, title, body): (String, String, String),
    actions: &[String],
    hints: &HashMap<String, OwnedVariant>,
    timeout: i32,
) -> Notice {
    let flag = |name| get::<bool>(hints, name).unwrap_or_default();
    let urgent = get::<u8>(hints, "urgency") == Some(2);
    let (pairs, _) = actions.as_chunks::<2>();
    let action = |[key, name]: &[String; 2]| Action {
        key: key.clone(),
        name: name.clone(),
    };
    Notice {
        id,
        revision: 0,
        application: get::<String>(hints, "desktop-entry").unwrap_or(application),
        title,
        body,
        actions: pairs.iter().map(action).collect(),
        urgent,
        transient: flag("transient"),
        resident: flag("resident"),
        picture: get::<String>(hints, PICTURE).map(PathBuf::from),
        stay: Stay::of(timeout, urgent),
        at: Local::now(),
        on_screen: false,
        seen: false,
    }
}

/// Tells the notices each time they change and does what is asked, until one of both ends. It ends at once
/// when another program already has the notifications of the session, as Plasma in KDE.
pub async fn run(requests: Receiver<Request>, states: Sender<Notices>) {
    let (changed, changes) = async_channel::unbounded();
    let shared = Shared {
        notices: Arc::default(),
        changed,
    };
    let bus = match serve(Server(shared.clone())).await {
        Ok(Some(bus)) => bus,
        Ok(None) => return log::info!("another program has the notifications"),
        Err(error) => return log::warn!("no notifications: {error}"),
    };
    let (own, known) = (bus.clone(), shared.clone());
    let follow = async move {
        let lost = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.DBus")
            .member("NameLost")
            .build();
        let read = |bus: Bus| {
            let notices = known.notices.clone();
            async move {
                let present = bus.owns(NAME).await;
                let notices = notices.lock().unwrap_or_else(PoisonError::into_inner);
                let mut state = notices.clone();
                state.present = present;
                state
            }
            .boxed()
        };
        if let Err(error) = own.follow(&[lost], Some(changes), &states, read).await {
            log::warn!("the notifications are not followed: {error}");
        }
        states.is_closed()
    };
    let answer = async move {
        while let Some(next) = bus::next_requests(&requests, |new, old| new == old).await {
            for request in next {
                if let Err(error) = answer(&bus, &shared, request).await {
                    log::warn!("could not answer to a notification: {error}");
                }
            }
        }
    };
    bus::until_one_ends(follow, answer).await;
}

async fn serve(server: Server) -> zbus::Result<Option<Bus>> {
    let bus = Bus::session().await?;
    bus.connection().object_server().at(PATH, server).await?;
    // It lets another desktop take them, and does not wait for the ones of a running one.
    let flags = RequestNameFlags::ALLOW_REPLACEMENT | RequestNameFlags::DO_NOT_QUEUE;
    match bus.connection().request_name_with_flags(NAME, flags).await {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => Ok(Some(bus)),
        Ok(_) | Err(zbus::Error::NameTaken) => Ok(None),
        Err(error) => Err(error),
    }
}

async fn answer(bus: &Bus, shared: &Shared, request: Request) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(bus.connection(), PATH)?;
    let closed = |ids: Vec<u32>, reason| {
        let emitter = &emitter;
        async move {
            for id in ids {
                Server::notification_closed(emitter, id, reason).await?;
            }
            Ok(())
        }
    };
    match request {
        Request::Manners(manners) => shared.change(|notices| notices.manners = manners),
        Request::FullScreen(full) => shared.change(|notices| notices.full_screen = full),
        Request::Silence(silent) => shared.change(|notices| notices.silent = silent),
        Request::See => shared.change(Notices::see),
        Request::Hide(id) => {
            if shared.change(|notices| notices.hide(id)) {
                return closed(vec![id], EXPIRED).await;
            }
        }
        Request::Dismiss(id) => {
            if shared.change(|notices| notices.remove(id)) {
                return closed(vec![id], DISMISSED).await;
            }
        }
        Request::DismissAll => {
            let all = shared.change(|notices| std::mem::take(&mut notices.list));
            return closed(all.iter().map(|notice| notice.id).collect(), DISMISSED).await;
        }
        Request::Act(id, key) => {
            Server::action_invoked(&emitter, id, &key).await?;
            let stays = |notices: &mut Notices| {
                let mut list = notices.list.iter();
                list.any(|notice| notice.id == id && notice.resident)
            };
            if !shared.change(stays) && shared.change(|notices| notices.remove(id)) {
                return closed(vec![id], DISMISSED).await;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn a_notice_is_read_from_the_message() {
        let hints = HashMap::from([
            ("urgency".to_string(), OwnedVariant::from(2_u8)),
            ("transient".to_string(), OwnedVariant::from(true)),
            ("resident".to_string(), OwnedVariant::from(1_u32)),
        ]);
        let texts = ("app".to_string(), "Title".to_string(), String::new());
        let actions = ["a", "Open", "b"].map(str::to_string);
        let read = notice(7, texts, &actions, &hints, -1);
        assert_eq!((read.id, read.application.as_str()), (7, "app"));
        assert!(read.urgent && read.transient && !read.resident);
        assert_eq!(read.stay, Stay::Always);
        assert_eq!(read.actions.len(), 1, "a key without its name is left out");
    }
}
