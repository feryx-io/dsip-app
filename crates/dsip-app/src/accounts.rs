//! The identities an install runs at once, its accounts: what its settings file says of them, and the apps running,
//! one [`App`] each on the same [`Devices`].
//!
//! Spec: none (infrastructure). Impl: the settings file stays what it was for one identity, [`Settings`] at its top
//! level, which is the first account; what 0.12 does not know is beside it (`account`, `accounts`). An app from before
//! accounts then still starts from the file, as the first.

use serde::{Deserialize, Serialize};

use crate::{App, Config, Devices, Error, Settings};

/// How many accounts one install runs. Impl: each is two connections or more and its own uploads; five until what they
/// cost a phone's battery is measured.
pub const MAX: usize = 5;
/// The first account's id in a file that gives it none.
pub const FIRST: &str = "first";

/// What the user calls an account, and how it is shown. Never sent to anyone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    /// This install's name for the account: random, not the DID, and never on the wire.
    #[serde(default)]
    pub id: String,
    /// What the user calls it; empty: nothing yet.
    #[serde(default)]
    pub label: String,
    /// Its colour in the lists, an index into the app's own.
    #[serde(default)]
    pub colour: u8,
    /// Its calls and messages make no sound and no notification.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
}

/// One account: its label, and how its identity runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// What the user calls it.
    #[serde(flatten)]
    pub label: Label,
    /// Its identity and servers. The sound, STUN and push gateway are the install's ([`Install::settings`]).
    #[serde(flatten)]
    pub settings: Settings,
}

/// The settings file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Install {
    /// The first account's settings, and the install's own.
    #[serde(flatten)]
    pub first: Settings,
    /// The first account's label.
    #[serde(default)]
    pub account: Label,
    /// The accounts after the first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Account>,
}

impl Install {
    /// The settings file's text, any version's.
    pub fn parse(text: &str) -> Result<Install, Error> {
        let mut i: Install = serde_json::from_str(text).map_err(|e| Error::Settings(e.to_string()))?;
        if i.account.id.is_empty() {
            i.account.id = FIRST.into();
        }
        let all = i.labels();
        if all.len() > MAX {
            return Err(Error::Settings(format!("{} accounts: at most {MAX}", all.len())));
        }
        for (n, l) in all.iter().enumerate() {
            if l.id.is_empty() || all[..n].iter().any(|o| o.id == l.id) {
                return Err(Error::Settings(format!("account {}: its id is missing or another's", n + 1)));
            }
        }
        // two apps on one folder would write over each other's messages and keys
        let folders: Vec<_> = std::iter::once(&i.first).chain(i.accounts.iter().map(|a| &a.settings)).map(|s| &s.identity).collect();
        if folders.iter().enumerate().any(|(n, f)| folders[..n].contains(f)) {
            return Err(Error::Settings("two accounts have one identity folder".into()));
        }
        Ok(i)
    }

    fn labels(&self) -> Vec<&Label> {
        std::iter::once(&self.account).chain(self.accounts.iter().map(|a| &a.label)).collect()
    }

    /// Every account as it runs, the first one first: what is the install's own (sound, STUN, push) the same for each.
    pub fn each(&self) -> Vec<Account> {
        let first = Account { label: self.account.clone(), settings: self.first.clone() };
        let others = self.accounts.iter().map(|a| {
            let (s, i) = (a.settings.clone(), &self.first);
            let settings = Settings {
                audio: i.audio.clone(),
                audio_input: i.audio_input.clone(),
                audio_output: i.audio_output.clone(),
                ring: i.ring,
                stun: if s.stun.is_empty() { i.stun.clone() } else { s.stun.clone() },
                push_gateway: i.push_gateway.clone(),
                ..s
            };
            Account { label: a.label.clone(), settings }
        });
        std::iter::once(first).chain(others).collect()
    }
}

/// The accounts running, by id, in the order of the settings file.
#[derive(Clone)]
pub struct Accounts {
    devices: Devices,
    apps: Vec<(Label, App)>,
    failed: Vec<(Label, String)>,
}

impl Accounts {
    /// Start each of `accounts` on `devices`, all at once. One that does not start is in [`Accounts::failed`] and stops
    /// no other.
    pub async fn start(devices: Devices, accounts: Vec<(Label, Result<Config, Error>)>) -> Accounts {
        let starts: Vec<_> = accounts
            .into_iter()
            .map(|(label, cfg)| {
                let devices = devices.clone();
                let task = tokio::spawn(async move {
                    let mut cfg = cfg?;
                    cfg.devices = Some(devices);
                    App::start(cfg).await
                });
                (label, task)
            })
            .collect();
        let mut all = Accounts { devices, apps: vec![], failed: vec![] };
        for (label, task) in starts {
            match task.await.map_err(|e| e.to_string()).and_then(|r| r.map_err(|e| e.to_string())) {
                Ok(app) => all.apps.push((label, app)),
                Err(why) => {
                    tracing::warn!("account {}: did not start: {why}", label.id);
                    all.failed.push((label, why));
                }
            }
        }
        all
    }

    /// The app of account `id`.
    pub fn get(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|(l, _)| l.id == id).map(|(_, a)| a)
    }

    /// Every one running, with its label.
    pub fn running(&self) -> &[(Label, App)] {
        &self.apps
    }

    /// Those that did not start, and why.
    pub fn failed(&self) -> &[(Label, String)] {
        &self.failed
    }

    /// The sound and camera they share.
    pub fn devices(&self) -> &Devices {
        &self.devices
    }

    /// Stop them all, at once.
    pub async fn stop(&self) {
        let stops: Vec<_> = self.apps.iter().map(|(_, a)| a.clone()).map(|a| tokio::spawn(async move { a.stop().await })).collect();
        for s in stops {
            let _ = s.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r#"{"identity": "/home/a/identity", "relay": "wss://r.example:8443/dsip", "audio": "tone", "read_receipts": true,
                          "mailbox": {"uri": "wss://m.example:9443/dsip", "did": "did:dsip:m"}, "server": "example.com"}"#;

    #[test]
    fn a_file_from_before_accounts_is_one_account() {
        let i = Install::parse(OLD).unwrap();
        let each = i.each();
        assert_eq!((each.len(), each[0].label.id.as_str()), (1, FIRST));
        assert_eq!(each[0].settings, serde_json::from_str::<Settings>(OLD).unwrap());
    }

    #[test]
    fn an_app_from_before_accounts_reads_the_first_of_several() {
        let mut i = Install::parse(OLD).unwrap();
        i.account.label = "Personal".into();
        i.accounts.push(Account {
            label: Label { id: "b2".into(), label: "Work".into(), colour: 1, muted: false },
            settings: Settings { identity: "/home/a/work".into(), relay: "wss://w.example/dsip".into(), ..Default::default() },
        });
        let text = serde_json::to_string(&i).unwrap();
        assert_eq!(Install::parse(&text).unwrap(), i);
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), i.first, "what 0.12 reads is not the first account");
        // the sound is the install's; what one identity tells others is its own
        let work = &i.each()[1].settings;
        assert_eq!((work.audio.as_deref(), work.read_receipts, work.mailbox.is_none()), (Some("tone"), false, true));
    }

    #[test]
    fn accounts_that_would_mix_are_refused() {
        let with = |others: &str| Install::parse(&OLD.replacen('{', &format!("{{\"accounts\": [{others}],"), 1));
        let one = |id: &str, dir: &str| format!(r#"{{"id": "{id}", "identity": "{dir}", "relay": "wss://w"}}"#);
        assert!(with(&one("b", "/b")).is_ok());
        assert!(with(&one("b", "/home/a/identity")).is_err(), "one folder for two");
        assert!(with(&one(FIRST, "/b")).is_err(), "one id for two");
        assert!(with(&one("", "/b")).is_err(), "no id");
        let five: Vec<_> = (0..5).map(|n| one(&format!("x{n}"), &format!("/x{n}"))).collect();
        assert!(with(&five[..4].join(",")).is_ok());
        assert!(with(&five.join(",")).is_err(), "six accounts");
    }
}
