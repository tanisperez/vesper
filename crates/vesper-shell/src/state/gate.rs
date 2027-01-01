//! What the lock and the login know, without how they look.

use rust_i18n::t;
use vesper_core::entry::{Refused, Session, User};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Lock,
    Login,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Only the time and the notices.
    Resting,
    Asking,
    /// The computer looks at the password.
    Checking,
}

#[derive(Debug)]
pub struct Gate {
    pub kind: Kind,
    pub step: Step,
    /// The ones that may enter. The lock has only its user.
    pub users: Vec<User>,
    pub user: usize,
    /// Empty in the lock.
    pub sessions: Vec<Session>,
    pub session: usize,
    pub refused: Option<Refused>,
    /// Nothing typed may be enough. With a password it would count as a wrong one, and the login asks first.
    open: bool,
}

impl Gate {
    /// `open` is for a user without a password.
    pub fn lock(user: User, open: bool) -> Self {
        Self {
            open,
            kind: Kind::Lock,
            step: Step::Resting,
            users: vec![user],
            user: 0,
            sessions: Vec::new(),
            session: 0,
            refused: None,
        }
    }

    /// With the last user and the last session when they are still there. The first time it is Vesper.
    pub fn login(
        users: Vec<User>,
        sessions: Vec<Session>,
        (user, session): (Option<String>, Option<String>),
    ) -> Self {
        let place = |id: &str| sessions.iter().position(|session| session.id == id);
        let session = session.as_deref().and_then(place);
        Self {
            open: true,
            kind: Kind::Login,
            step: Step::Asking,
            user: users
                .iter()
                .position(|known| Some(&known.login) == user.as_ref())
                .unwrap_or_default(),
            session: session.or_else(|| place("vesper")).unwrap_or_default(),
            users,
            sessions,
            refused: None,
        }
    }

    /// Asks for the password.
    pub fn wake(&mut self) -> bool {
        let rested = self.step == Step::Resting;
        if rested {
            self.step = Step::Asking;
        }
        rested
    }

    /// Only the lock does.
    pub fn rest(&mut self) -> bool {
        let rests = self.kind == Kind::Lock && self.step == Step::Asking;
        if rests {
            self.step = Step::Resting;
            self.refused = None;
        }
        rests
    }

    /// Whether the password can be looked at now.
    pub fn check(&mut self, password: &str) -> bool {
        let login = self.kind == Kind::Login;
        let entered = !login || !self.sessions.is_empty();
        let typed = self.open || !password.is_empty();
        let ready = self.step == Step::Asking && typed && !self.users.is_empty() && entered;
        if ready {
            self.step = Step::Checking;
            self.refused = None;
        }
        ready
    }

    pub fn refuse(&mut self, why: Refused) {
        self.step = Step::Asking;
        self.refused = Some(why);
    }

    pub fn choose_user(&mut self, user: usize) -> bool {
        let chosen = self.step == Step::Asking && user < self.users.len() && user != self.user;
        if chosen {
            self.user = user;
            self.refused = None;
        }
        chosen
    }

    /// What is said under the password.
    pub fn problem(&self, locale: &str) -> Option<String> {
        if self.kind == Kind::Login && self.sessions.is_empty() {
            return Some(t!("gate.no_sessions", locale = locale).into_owned());
        }
        Some(match self.refused.as_ref()? {
            Refused::Missing => return None,
            Refused::Password(None) => t!("gate.wrong", locale = locale).into_owned(),
            // What the computer says is worth more, as how long the user has to wait.
            Refused::Password(Some(why)) => why.replace('\n', " "),
            Refused::Failed(why) => t!("gate.failed", locale = locale, why = why).into_owned(),
        })
    }
}

/// `ES`, for the layouts `es,us`. Only the first one is known here.
pub fn keyboard(layouts: &str) -> Option<String> {
    let first = layouts.split(',').next()?.trim();
    (!first.is_empty()).then(|| first.to_uppercase())
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn user(login: &str) -> User {
        User {
            login: login.to_string(),
            name: login.to_string(),
            picture: None,
        }
    }

    fn session(id: &str) -> Session {
        Session {
            id: id.to_string(),
            name: id.to_string(),
            about: None,
            command: vec![id.to_string()],
            desktops: String::new(),
        }
    }

    #[test]
    fn the_lock_asks_when_somebody_comes() {
        let mut gate = Gate::lock(user("ana"), false);
        assert!(!gate.check("early"), "nobody asked yet");
        assert!(gate.wake());
        assert!(!gate.wake());
        assert!(!gate.check(""));
        assert!(gate.check("secret"));
        assert!(!gate.check("secret"), "only one at a time");
        assert!(!gate.rest(), "it waits for the answer");
        gate.refuse(Refused::Password(None));
        assert_eq!(gate.problem("es").as_deref(), Some("Contraseña incorrecta"));
        assert!(gate.rest());
        assert_eq!(gate.problem("es"), None);
    }

    #[test]
    fn a_user_without_a_password_types_nothing() {
        let mut gate = Gate::lock(user("ana"), true);
        assert!(!gate.check(""), "nobody is there");
        gate.wake();
        assert!(gate.check(""));
    }

    #[test]
    fn the_login_remembers_who_entered() {
        let login = |user: Option<&str>, session: Option<&str>| {
            let last = (user.map(str::to_string), session.map(str::to_string));
            let sessions = ["plasma", "sway", "vesper"].map(self::session).to_vec();
            Gate::login(["ana", "leo"].map(self::user).to_vec(), sessions, last)
        };
        let place = |gate: Gate| (gate.user, gate.session);
        assert_eq!(place(login(None, None)), (0, 2));
        assert_eq!(place(login(Some("leo"), Some("sway"))), (1, 1));
        assert_eq!(place(login(Some("gone"), Some("gone"))), (0, 2));
        let mut gate = login(None, None);
        assert!(!gate.rest(), "there is nothing under it");
        assert!(gate.choose_user(1));
        assert!(!gate.choose_user(2));
        assert!(gate.check(""), "leo may have no password");
        gate.refuse(Refused::Missing);
        assert_eq!(gate.problem("es"), None);
    }

    #[test]
    fn what_the_computer_says_is_shown() {
        let mut gate = Gate::lock(user("ana"), false);
        gate.refuse(Refused::Password(Some(
            "Closed.\n(10 minutes left)".to_string(),
        )));
        assert_eq!(
            gate.problem("en").as_deref(),
            Some("Closed. (10 minutes left)")
        );
        let empty = Gate::login(vec![user("ana")], Vec::new(), (None, None));
        assert!(empty.problem("en").is_some());
        assert_eq!(keyboard("es,us").as_deref(), Some("ES"));
        assert_eq!(keyboard(""), None);
    }
}
