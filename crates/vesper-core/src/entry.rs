//! Who may enter: the users of the computer, what they enter to, and why they are turned away.

use std::path::PathBuf;

/// Somebody who can log in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    /// The one that the computer knows.
    pub login: String,
    /// The one that they wrote, or else the same.
    pub name: String,
    /// The file of its picture.
    pub picture: Option<PathBuf>,
}

/// The first and the last number of the people. The others are of the computer itself.
const PEOPLE: std::ops::RangeInclusive<u32> = 1000..=59_999;

/// The people of `/etc/passwd`, in the order of the file.
pub fn users(passwd: &str) -> Vec<User> {
    passwd.lines().filter_map(user).collect()
}

fn user(line: &str) -> Option<User> {
    let parts: Vec<&str> = line.split(':').collect();
    let [login, _, number, _, about, _, shell] = parts.as_slice() else {
        return None;
    };
    let person = number.parse().is_ok_and(|number| PEOPLE.contains(&number));
    let enters = !matches!(shell.rsplit('/').next(), Some("nologin" | "false"));
    // After the name, separated by commas, there may be a phone or an address.
    let name = about.split(',').next().unwrap_or_default().trim();
    (person && enters).then(|| User {
        login: (*login).to_string(),
        name: if name.is_empty() { *login } else { name }.to_string(),
        picture: None,
    })
}

/// A desktop to enter to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The name of its file without `.desktop`.
    pub id: String,
    pub name: String,
    pub about: Option<String>,
    pub command: Vec<String>,
    /// What it calls itself, as `KDE` or `sway:wlroots`.
    pub desktops: String,
}

/// Why somebody could not enter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The password is another. With what the computer says of it, as how long the account is closed.
    Password(Option<String>),
    /// It needs a password, and nothing was typed.
    Missing,
    /// Something does not work, whatever the password is.
    Failed(String),
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn only_people_enter() {
        let passwd = "root:x:0:0::/root:/bin/bash\n\
            ana:x:1000:1000:Ana Pérez,12,,:/home/ana:/bin/zsh\n\
            sddm:x:960:960::/var/lib/sddm:/usr/bin/nologin\n\
            backup:x:1001:1001::/srv:/usr/bin/nologin\n\
            leo:x:1002:1002::/home/leo:/bin/bash\n\
            nobody:x:65534:65534:Nobody:/:/usr/bin/nologin\n\
            broken\n";
        let names: Vec<_> = users(passwd)
            .into_iter()
            .map(|user| (user.login, user.name))
            .collect();
        let expected = [("ana", "Ana Pérez"), ("leo", "leo")]
            .map(|(login, name)| (login.to_string(), name.to_string()));
        assert_eq!(names, expected);
    }
}
