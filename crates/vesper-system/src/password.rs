//! Checks the password of the user, with PAM, for the lock.

use std::ffi::{CStr, CString};
use std::path::Path;
use std::process::Command;

use pam_client2::{Context, ConversationHandler, ErrorCode, Flag};
use vesper_core::entry::Refused;

/// The rules of PAM for it: the own ones when they are installed, or the ones of the console.
const RULES: [&str; 2] = ["vesper", "login"];
const FOLDERS: [&str; 2] = ["/etc/pam.d", "/usr/lib/pam.d"];

/// Waits until the computer answers, which takes some seconds when it is wrong. The password is never logged.
pub fn check(login: &str, password: &str) -> Result<(), Refused> {
    let password = CString::new(password).map_err(|_| Refused::Password(None))?;
    let installed = |rules: &&str| {
        let mut folders = FOLDERS.iter();
        folders.any(|folder| Path::new(folder).join(rules).is_file())
    };
    let rules = RULES.into_iter().find(installed).unwrap_or(RULES[1]);
    let answers = Answers {
        password: Some(password),
        said: Vec::new(),
    };
    let failed = |error: pam_client2::Error| Refused::Failed(error.to_string());
    let mut context = Context::new(rules, Some(login), answers).map_err(failed)?;
    let checked = context
        .authenticate(Flag::NONE)
        .and_then(|()| context.acct_mgmt(Flag::NONE));
    let Err(error) = checked else {
        // Only refreshes the tickets of the networks that have them.
        if let Err(error) = context.reinitialize_credentials(Flag::NONE) {
            log::debug!("the credentials stay as they were: {error}");
        }
        return Ok(());
    };
    log::info!("not unlocked: {error}");
    let said = context.conversation().said.join("\n");
    Err(match error.code() {
        ErrorCode::AUTH_ERR | ErrorCode::MAXTRIES | ErrorCode::PERM_DENIED => {
            Refused::Password((!said.is_empty()).then_some(said))
        }
        _ if !said.is_empty() => Refused::Failed(said),
        _ => Refused::Failed(error.to_string()),
    })
}

/// Whether the user of this session enters without a password. Asking PAM with an empty one is not a way to know it:
/// it would count as a wrong one.
pub fn is_missing() -> bool {
    let status = Command::new("passwd").arg("--status").output();
    match status {
        Ok(status) => says_missing(&String::from_utf8_lossy(&status.stdout)),
        Err(error) => {
            log::debug!("whether there is a password is not known: {error}");
            false
        }
    }
}

/// From a line like `ana NP 2027-01-01 0 99999 7 -1`.
fn says_missing(status: &str) -> bool {
    status.split_whitespace().nth(1) == Some("NP")
}

/// What PAM is answered.
struct Answers {
    /// Only once: a second question is for something else.
    password: Option<CString>,
    said: Vec<String>,
}

impl Answers {
    fn say(&mut self, text: &CStr) {
        let text = text.to_string_lossy().trim().to_string();
        if !text.is_empty() {
            self.said.push(text);
        }
    }
}

impl ConversationHandler for Answers {
    fn prompt_echo_on(&mut self, _: &CStr) -> Result<CString, ErrorCode> {
        Err(ErrorCode::CONV_ERR)
    }

    fn prompt_echo_off(&mut self, _: &CStr) -> Result<CString, ErrorCode> {
        self.password.take().ok_or(ErrorCode::CONV_ERR)
    }

    fn text_info(&mut self, text: &CStr) {
        self.say(text);
    }

    fn error_msg(&mut self, text: &CStr) {
        self.say(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_user_without_a_password_is_told_so() {
        assert!(says_missing("ana NP 2027-01-01 0 99999 7 -1\n"));
        for status in ["ana P 2027-01-01 0", "ana L 2027-01-01", "NP", ""] {
            assert!(!says_missing(status), "{status:?}");
        }
    }
}
