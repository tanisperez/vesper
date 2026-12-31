//! The session of the user: their name, and what logind does with the session and the computer.

use std::{env, fs};

use crate::bus::{Bus, Object};

const SERVICE: &str = "org.freedesktop.login1";
const MANAGER: Object = Object {
    service: SERVICE,
    path: "/org/freedesktop/login1",
    interface: "org.freedesktop.login1.Manager",
};
const SESSION: Object = Object {
    service: SERVICE,
    path: "/org/freedesktop/login1/session/auto",
    interface: "org.freedesktop.login1.Session",
};

/// What can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Lock,
    Suspend,
    Restart,
    TurnOff,
}

/// Does it. An application that is saving something may stop it.
pub async fn ask(request: Request) {
    log::info!("session: {request:?}");
    let done = async {
        let bus = Bus::system().await?;
        // It may ask the user, when somebody else is using the computer.
        let interactive = &(true);
        match request {
            // The program that draws the lock listens to this.
            Request::Lock => bus.call(SESSION, "Lock", &()).await,
            Request::Suspend => bus.call(MANAGER, "Suspend", interactive).await,
            Request::Restart => bus.call(MANAGER, "Reboot", interactive).await,
            Request::TurnOff => bus.call(MANAGER, "PowerOff", interactive).await,
        }
    };
    if let Err(error) = done.await {
        log::warn!("the session could not do it: {error}");
    }
}

/// The name of the user, as they wrote it when there is one.
pub fn user_name() -> String {
    let login = env::var("USER").unwrap_or_default();
    let users = fs::read_to_string("/etc/passwd").unwrap_or_default();
    full_name(&users, &login).unwrap_or(login)
}

fn full_name(users: &str, login: &str) -> Option<String> {
    let user = users
        .lines()
        .find(|line| line.split(':').next() == Some(login))?;
    // After it, separated by commas, there may be a phone or an address.
    let name = user.split(':').nth(4)?.split(',').next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_name_is_the_one_that_the_user_wrote() {
        let users =
            "root:x:0:0::/root:/bin/sh\nana:x:1000:1000:Ana Pérez,12,,:/home/ana:/bin/zsh\n";
        assert_eq!(full_name(users, "ana").as_deref(), Some("Ana Pérez"));
        assert_eq!(full_name(users, "root"), None);
        assert_eq!(full_name(users, "an"), None);
    }
}
