//! The login: it asks greetd to open the session of a user. Its messages are a length and some JSON.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::{env, fs};

use serde::{Deserialize, Serialize};
use vesper_core::entry::{Refused, Session, User};

use crate::account;
use crate::applications::{command, main_group, unescape};

const SESSIONS: [&str; 2] = [
    "/usr/local/share/wayland-sessions",
    "/usr/share/wayland-sessions",
];
/// Who entered last, and to what. Its folder is of the user of the login.
const LAST: &str = "/var/lib/vesper/last";
/// More than this is not a message.
const MOST: usize = 1 << 20;

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request<'a> {
    CreateSession { username: &'a str },
    PostAuthMessageResponse { response: Option<&'a str> },
    StartSession { cmd: &'a [String], env: Vec<String> },
    CancelSession,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Answer {
    Success,
    Error {
        error_type: String,
        description: String,
    },
    AuthMessage {
        auth_message_type: String,
        auth_message: String,
    },
}

/// A question for a password that nobody typed yet, and who it is for. To give it up would count as a wrong
/// password, and after some of them the computer closes the account.
static ASKED: Mutex<Option<(UnixStream, String)>> = Mutex::new(None);

/// Opens it. The session starts when the login ends.
pub fn enter(user: &User, password: &str, session: &Session) -> Result<(), Refused> {
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut socket, waits) = match asked.take() {
        Some((socket, login)) if login == user.login => (socket, true),
        Some((mut socket, _)) => {
            let _ = ask(&mut socket, &Request::CancelSession);
            (socket, false)
        }
        None => (connect()?, false),
    };
    let entered = talk(&mut socket, user, password, session, waits);
    match &entered {
        Ok(()) => remember(user, session),
        Err(Refused::Missing) => *asked = Some((socket, user.login.clone())),
        Err(why) => {
            log::info!("nobody entered: {why:?}");
            // The next try starts from nothing.
            let _ = ask(&mut socket, &Request::CancelSession);
        }
    }
    entered
}

fn connect() -> Result<UnixStream, Refused> {
    let socket = env::var_os("GREETD_SOCK")
        .ok_or_else(|| Refused::Failed("greetd is not there".to_string()))?;
    UnixStream::connect(socket).map_err(|error| Refused::Failed(error.to_string()))
}

/// `waits` is whether greetd already asked for the password.
fn talk(
    socket: &mut (impl Read + Write),
    user: &User,
    password: &str,
    session: &Session,
    waits: bool,
) -> Result<(), Refused> {
    let failed = |error: io::Error| Refused::Failed(error.to_string());
    if waits && password.is_empty() {
        return Err(Refused::Missing);
    }
    let mut password = Some(password);
    let mut said = Vec::new();
    let first = match waits {
        true => Request::PostAuthMessageResponse {
            response: password.take(),
        },
        false => Request::CreateSession {
            username: &user.login,
        },
    };
    let mut answer = ask(socket, &first).map_err(failed)?;
    loop {
        let response = match answer {
            Answer::Success => break,
            Answer::Error {
                error_type,
                description,
            } => {
                return Err(match error_type.as_str() {
                    "auth_error" => Refused::Password((!said.is_empty()).then(|| said.join("\n"))),
                    _ => Refused::Failed(description),
                });
            }
            Answer::AuthMessage {
                auth_message_type,
                auth_message,
            } => match auth_message_type.as_str() {
                "info" | "error" => {
                    said.push(auth_message.trim().to_string());
                    None
                }
                // A second question is for something else, as a code.
                _ => match password.take() {
                    Some("") => return Err(Refused::Missing),
                    Some(password) => Some(password),
                    None => return Err(Refused::Failed(auth_message)),
                },
            },
        };
        answer = ask(socket, &Request::PostAuthMessageResponse { response }).map_err(failed)?;
    }
    let start = Request::StartSession {
        cmd: &session.command,
        env: environment(session),
    };
    match ask(socket, &start).map_err(failed)? {
        Answer::Success => Ok(()),
        Answer::Error { description, .. } => Err(Refused::Failed(description)),
        Answer::AuthMessage { auth_message, .. } => Err(Refused::Failed(auth_message)),
    }
}

fn environment(session: &Session) -> Vec<String> {
    let mut environment = vec![
        "XDG_SESSION_TYPE=wayland".to_string(),
        format!("XDG_SESSION_DESKTOP={}", session.id),
    ];
    if !session.desktops.is_empty() {
        environment.push(format!("XDG_CURRENT_DESKTOP={}", session.desktops));
    }
    environment
}

fn ask(socket: &mut (impl Read + Write), request: &Request) -> io::Result<Answer> {
    let text = serde_json::to_vec(request)?;
    let length = u32::try_from(text.len()).map_err(io::Error::other)?;
    socket.write_all(&[&length.to_ne_bytes(), text.as_slice()].concat())?;
    let mut length = [0; 4];
    socket.read_exact(&mut length)?;
    let length = u32::from_ne_bytes(length) as usize;
    if length > MOST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut text = vec![0; length];
    socket.read_exact(&mut text)?;
    Ok(serde_json::from_slice(&text)?)
}

/// The people of the computer.
pub fn users() -> Vec<User> {
    let users = fs::read_to_string("/etc/passwd").unwrap_or_default();
    let users = vesper_core::entry::users(&users).into_iter();
    users
        .map(|user| User {
            picture: account::picture(&user.login),
            ..user
        })
        .collect()
}

/// The desktops of the computer, by name.
pub fn sessions(language: &str) -> Vec<Session> {
    sessions_in(&SESSIONS.map(PathBuf::from), language)
}

fn sessions_in(folders: &[PathBuf], language: &str) -> Vec<Session> {
    let mut found: Vec<Session> = Vec::new();
    let files = folders
        .iter()
        .filter_map(|folder| fs::read_dir(folder).ok());
    for file in files.flatten().flatten() {
        let path = file.path();
        let session = fs::read_to_string(&path)
            .ok()
            .and_then(|text| session(&path, &text, language));
        if let Some(session) = session
            && !found.iter().any(|other| other.id == session.id)
        {
            found.push(session);
        }
    }
    found.sort_by_key(|session| session.name.to_lowercase());
    found
}

fn session(path: &Path, text: &str, language: &str) -> Option<Session> {
    if path.extension()? != "desktop" {
        return None;
    }
    let entry = main_group(text);
    let is = |key: &str| entry.get(key) == Some(&"true");
    if is("Hidden") || is("NoDisplay") {
        return None;
    }
    let text = |key: &str| {
        let own = entry.get(format!("{key}[{language}]").as_str());
        let text = own.or_else(|| entry.get(key))?;
        Some(unescape(text))
    };
    let name = text("Name")?;
    let command = command(&unescape(entry.get("Exec")?), &name, path);
    if command.is_empty() {
        return None;
    }
    let desktops = entry.get("DesktopNames").copied().unwrap_or_default();
    Some(Session {
        id: path.file_stem()?.to_string_lossy().into_owned(),
        about: text("Comment").filter(|about| !about.is_empty()),
        command,
        desktops: desktops.trim_matches(';').replace(';', ":"),
        name,
    })
}

/// The last user and the last session.
pub fn last() -> (Option<String>, Option<String>) {
    let text = fs::read_to_string(LAST).unwrap_or_default();
    let mut lines = text.lines().map(str::to_string);
    (lines.next(), lines.next())
}

fn remember(user: &User, session: &Session) {
    if let Err(error) = fs::write(LAST, format!("{}\n{}\n", user.login, session.id)) {
        log::warn!("the next login will not know who entered: {error}");
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    /// A greetd that answers what it was told to.
    struct Fake {
        answers: io::Cursor<Vec<u8>>,
        asked: Vec<u8>,
    }

    impl Fake {
        fn new(answers: &[&str]) -> Self {
            let mut wire = Vec::new();
            for answer in answers {
                wire.extend((answer.len() as u32).to_ne_bytes());
                wire.extend(answer.as_bytes());
            }
            Self {
                answers: io::Cursor::new(wire),
                asked: Vec::new(),
            }
        }

        fn asked(&self) -> Vec<String> {
            let mut rest = self.asked.as_slice();
            let mut all = Vec::new();
            while let Some((length, more)) = rest.split_first_chunk::<4>() {
                let (text, more) = more.split_at(u32::from_ne_bytes(*length) as usize);
                all.push(String::from_utf8_lossy(text).into_owned());
                rest = more;
            }
            all
        }
    }

    impl Read for Fake {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            self.answers.read(into)
        }
    }

    impl Write for Fake {
        fn write(&mut self, from: &[u8]) -> io::Result<usize> {
            self.asked.write(from)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn enter(answers: &[&str]) -> (Result<(), Refused>, Vec<String>) {
        enter_with("secret", false, answers)
    }

    fn enter_with(
        password: &str,
        waits: bool,
        answers: &[&str],
    ) -> (Result<(), Refused>, Vec<String>) {
        let user = User {
            login: "ana".to_string(),
            name: "Ana".to_string(),
            picture: None,
        };
        let session = Session {
            id: "vesper".to_string(),
            name: "Vesper".to_string(),
            about: None,
            command: vec!["vesper".to_string()],
            desktops: "Vesper".to_string(),
        };
        let mut greetd = Fake::new(answers);
        let entered = talk(&mut greetd, &user, password, &session, waits);
        (entered, greetd.asked())
    }

    const SECRET: &str =
        r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#;
    const SUCCESS: &str = r#"{"type":"success"}"#;
    const WRONG: &str =
        r#"{"type":"error","error_type":"auth_error","description":"pam_authenticate: AUTH_ERR"}"#;

    #[test]
    fn the_right_password_opens_the_session() {
        let (entered, asked) = enter(&[SECRET, SUCCESS, SUCCESS]);
        assert_eq!(entered, Ok(()));
        assert_eq!(
            asked,
            [
                r#"{"type":"create_session","username":"ana"}"#,
                r#"{"type":"post_auth_message_response","response":"secret"}"#,
                r#"{"type":"start_session","cmd":["vesper"],"env":["XDG_SESSION_TYPE=wayland","XDG_SESSION_DESKTOP=vesper","XDG_CURRENT_DESKTOP=Vesper"]}"#,
            ]
        );
    }

    #[test]
    fn a_wrong_one_says_why() {
        let closed = r#"{"type":"auth_message","auth_message_type":"error","auth_message":"The account is locked.\n"}"#;
        assert_eq!(enter(&[SECRET, WRONG]).0, Err(Refused::Password(None)));
        let (entered, asked) = enter(&[closed, SECRET, WRONG]);
        let why = Some("The account is locked.".to_string());
        assert_eq!(entered, Err(Refused::Password(why)));
        assert_eq!(
            asked[1],
            r#"{"type":"post_auth_message_response","response":null}"#
        );
    }

    #[test]
    fn the_password_is_never_the_answer_to_a_second_question() {
        let (entered, asked) = enter(&[SECRET, SECRET]);
        assert_eq!(entered, Err(Refused::Failed("Password: ".to_string())));
        assert_eq!(asked.len(), 2);
    }

    #[test]
    fn nothing_typed_is_enough_only_without_a_password() {
        assert_eq!(enter_with("", false, &[SUCCESS, SUCCESS]).0, Ok(()));
        let (entered, asked) = enter_with("", false, &[SECRET]);
        assert_eq!(entered, Err(Refused::Missing));
        assert_eq!(asked.len(), 1, "no try is spent");
        assert_eq!(enter_with("", true, &[]).0, Err(Refused::Missing));
        let (entered, asked) = enter_with("secret", true, &[SUCCESS, SUCCESS]);
        assert_eq!(entered, Ok(()));
        assert_eq!(
            asked[0],
            r#"{"type":"post_auth_message_response","response":"secret"}"#
        );
    }

    #[test]
    fn the_sessions_come_from_their_files() {
        let folder = tempfile::tempdir().expect("a folder");
        let write = |name: &str, text: &str| {
            fs::write(folder.path().join(name), text).expect("a file");
        };
        write(
            "plasma.desktop",
            "[Desktop Entry]\nName=Plasma (Wayland)\nComment=Plasma by KDE\nComment[es]=Plasma, de KDE\n\
             Exec=/usr/lib/plasma-dbus-run-session-if-needed /usr/bin/startplasma-wayland\nDesktopNames=KDE\n",
        );
        write(
            "gone.desktop",
            "[Desktop Entry]\nName=Gone\nExec=gone\nHidden=true\n",
        );
        write(
            "a.desktop",
            "[Desktop Entry]\nName=Zeta\nExec=a\nDesktopNames=sway;wlroots;\n",
        );
        write("readme.txt", "[Desktop Entry]\nName=No\nExec=no\n");
        let found = sessions_in(&[folder.path().to_path_buf()], "es");
        let names: Vec<_> = found
            .iter()
            .map(|session| (session.id.as_str(), session.desktops.as_str()))
            .collect();
        assert_eq!(names, [("plasma", "KDE"), ("a", "sway:wlroots")]);
        assert_eq!(found[0].about.as_deref(), Some("Plasma, de KDE"));
        assert_eq!(found[0].command.len(), 2);
    }
}
