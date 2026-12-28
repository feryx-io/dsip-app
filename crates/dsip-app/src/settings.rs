//! How to run the app, as data: what `dsip-app run`'s flags say, and what the desktop app keeps in its settings file
//! and hands its bridge as JSON. One [`Settings::config`] turns either into the [`Config`] the app starts with.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Config, Error, HostKind, MessagingConfig};

/// How to run the app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The identity directory (`dsip-app init`, [`init_identity`]).
    pub identity: PathBuf,
    /// The relay (`wss://host:8443/dsip`).
    pub relay: String,
    /// A PEM certificate to trust for the relay, mailbox and hints nodes, besides the platform's roots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca: Option<PathBuf>,
    /// `system` (the microphone and speaker), `tone` (a test tone), `none` (calls without sound). Default: `system`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,
    /// The microphone to use (an [`AudioDevice::id`](crate::AudioDevice)); without it, the system's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_input: Option<String>,
    /// The speaker to use; without it, the system's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_output: Option<String>,
    /// Whether a call ringing here rings on the speaker. Without it: on for a desktop, off for a phone, whose system
    /// rings ([`Config::ring`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring: Option<bool>,
    /// Whether a call from anyone rings. Without it, or `false`: only the identities this one accepted, or that
    /// accepted it, ring here; any other caller is refused with `policy.first-contact-required` and introduces itself
    /// first ([`Config::first_contact`]).
    ///
    /// Spec: §19.4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calls_from_anyone: Option<bool>,
    /// Tell others when the user has read their messages (a `read` receipt). Off by default: how far a conversation is
    /// read then goes to this identity's own devices alone.
    ///
    /// Spec: M§10.5.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_receipts: bool,
    /// STUN servers for the calls' media.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stun: Vec<String>,
    /// The identity's mailbox, for messages; without it, calls only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailbox: Option<Mailbox>,
    /// Hints nodes (`https://host:port`): where this device publishes its hint and finds others'.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hints_nodes: Vec<String>,
    /// Where the messaging state lives. Default: `<identity>/messaging`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub messaging_state: Option<PathBuf>,
    /// Do not fetch `did:web` documents to find those identities' mailboxes. They are fetched otherwise, as a call does
    /// to find their relay: without that, nobody whose name is a domain can be messaged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_fetch_did_web: bool,
    /// The publisher's push gateway (a `did:web`, W§2), for waking this device while it sleeps (A5d): a phone's app
    /// sets it; without it, never woken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_gateway: Option<String>,
    /// The domain these servers were found at ([`crate::servers`]): `feryx.io`. None: typed in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

/// A mailbox: where it is and who it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mailbox {
    /// `wss://host:9443/dsip`.
    pub uri: String,
    /// Its DID (its `service.did`).
    pub did: String,
}

impl Settings {
    /// The [`Config`] these settings describe, the identity loaded from its directory.
    pub fn config(&self) -> Result<Config, Error> {
        let bad = |what: String| Error::Settings(what);
        let id = crate::keys::load_identity(&self.identity)?;
        let mut cfg = Config::new(id, &self.relay);
        cfg.tls = dsip_transport::tls::client_config(self.ca.as_deref())?;
        cfg.audio = match self.audio.as_deref().unwrap_or("system") {
            "system" => Some(HostKind::System),
            "tone" => Some(HostKind::Tone),
            "none" => None,
            other => return Err(bad(format!("audio {other}: system, tone or none"))),
        };
        cfg.audio_devices = (self.audio_input.clone(), self.audio_output.clone());
        if let Some(ring) = self.ring {
            cfg.ring = ring;
        }
        cfg.first_contact = !self.calls_from_anyone.unwrap_or(false);
        cfg.stun = self.stun.clone();
        let pem = match &self.ca {
            Some(p) => Some(std::fs::read(p).map_err(|e| bad(format!("{}: {e}", p.display())))?),
            None => None,
        };
        // the relay's own TURN credentials: a relay with none answers 404, and calls go on STUN only
        cfg.turn = dsip_transport::turn::TurnClient::for_relay(&self.relay, pem.as_deref())?;
        if !self.hints_nodes.is_empty() {
            cfg.hints = Some(dsip_transport::hints::HintsClient::new(self.hints_nodes.clone(), pem.as_deref())?);
        }
        if let Some(g) = &self.push_gateway {
            let mut w = crate::WakeConfig::new(g);
            // a gateway under the settings' own CA (a test's, a private deployment's) is trusted as the relay is
            if let Some(p) = &self.ca {
                let pem = std::fs::read(p).map_err(|e| bad(format!("{}: {e}", p.display())))?;
                let docs = dsip_transport::resolver::DidWebResolver::new().with_ca(&pem)?;
                w.client = Some(dsip_transport::wake::WakeClient::new(std::sync::Arc::new(docs)).with_ca(&pem).map_err(|e| bad(e.to_string()))?);
            }
            cfg.wake = Some(w);
        }
        if let Some(m) = &self.mailbox {
            cfg.messaging = Some(MessagingConfig {
                mailbox: (m.did.clone(), m.uri.clone()),
                hints_nodes: self.hints_nodes.clone(),
                ca: self.ca.clone(),
                state_dir: self.messaging_state.clone().unwrap_or_else(|| self.identity.join("messaging")),
                fetch_did_web: !self.no_fetch_did_web,
                read_receipts: self.read_receipts,
            });
        }
        Ok(cfg)
    }
}

/// Make an identity in `dir`: an identity key, a device key and the delegation between them (a `did:dsip`), the keys
/// moved into the platform's store when this process uses one ([`crate::keys`]); a store that refuses them leaves them
/// in files its owner alone reads. Returns its DID.
pub fn init_identity(dir: &std::path::Path, display_name: &str) -> Result<String, Error> {
    crate::keys::make_identity(dir, display_name, None)
}
