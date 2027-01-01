//! Blocking an identity on this device: its calls do not ring, its requests and messages are not shown, what was shared
//! with it is withdrawn, and the direct conversation with it is left.
//!
//! The list is written first ([`BLOCKED_FILE`]) and everything else follows from it, again at every start and at every
//! binding to the mailbox: a block made while the mailbox was out of reach, or cut short, is carried out then.
//!
//! Spec: M§14.3 (what a client does on blocking), M§5.7 (`dropped_contacts`, by [`dsip_messaging_device`]'s block list),
//! core §15 (`user.declined` may be said in place of `user.blocked`), core §19.2. Impl: the list is this device's own;
//! the identity's other devices are not told of it.

use serde::{Deserialize, Serialize};

use crate::{messaging, save_json, Action, App, Change, Command, Response};

/// The identities blocked, kept in the identity directory.
pub const BLOCKED_FILE: &str = "blocked.json";

/// What a command to a blocked identity is answered.
const UNBLOCK_FIRST: &str = "you blocked them: unblock them first";

/// An identity blocked on this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocked {
    /// Who.
    pub identity: String,
    /// The name it gave itself, where the user has not named it: a claim, not verified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// When it was blocked, unix seconds.
    pub since: i64,
    /// The direct conversations left on blocking it, by group id: their messages are kept here until they are deleted
    /// (`delete_conversation`) and are listed nowhere else while they are blocked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conversations: Vec<String>,
}

/// The list kept in `dir`.
pub(crate) fn load(dir: &std::path::Path) -> Vec<Blocked> {
    let Ok(bytes) = std::fs::read(dir.join(BLOCKED_FILE)) else { return vec![] };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        tracing::error!("{BLOCKED_FILE} cannot be read, nobody is blocked: {e}");
        vec![]
    })
}

/// The identities `cmd` would reach or follow.
fn reaches(cmd: &Command) -> Vec<&str> {
    match cmd {
        Command::Call { to, .. }
        | Command::CallInClear { to, .. }
        | Command::Introduce { to, .. }
        | Command::Message { to, .. }
        | Command::ShareContact { to, .. }
        | Command::SendFile { to, .. }
        | Command::SendAudio { to, .. }
        | Command::VoicemailOffer { to, .. } => vec![to],
        Command::WatchPresence { identity } | Command::ShareAgain { identity } | Command::AddMember { identity, .. } => vec![identity],
        Command::CreateGroup { members } => members.iter().map(String::as_str).collect(),
        _ => vec![],
    }
}

impl App {
    /// Whether `identity` is blocked here.
    pub(crate) fn blocks(&self, identity: &str) -> bool {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).blocked.iter().any(|b| b.identity == identity)
    }

    /// The identities blocked here.
    pub(crate) fn blocked(&self) -> std::collections::BTreeSet<String> {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).blocked.iter().map(|b| b.identity.clone()).collect()
    }

    fn set_blocked(&self, blocked: Vec<Blocked>) {
        save_json(&self.inner.identity_dir.join(BLOCKED_FILE), &blocked);
        self.publish(Change::Blocked { blocked });
    }

    /// Why `cmd` is not carried out: it would reach someone blocked, which would open again what the block closed.
    pub(crate) fn refuses(&self, cmd: &Command) -> Option<Response> {
        reaches(cmd).into_iter().any(|who| self.blocks(who)).then(|| Response::error(UNBLOCK_FIRST))
    }

    /// Block `identity`, which called itself `name`.
    ///
    /// Spec: M§14.3, core §19.4 (the grants), P§7 (presence ends with them).
    pub(crate) async fn block(&self, identity: String, name: Option<String>) -> Response {
        if !identity.starts_with("did:") {
            return Response::error("not an identity");
        }
        if identity == self.state().me.identity {
            return Response::error("this is your own identity");
        }
        if !self.blocks(&identity) {
            let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty() && crate::name_error(n).is_none());
            let mut blocked = self.state().blocked;
            blocked.push(Blocked { identity: identity.clone(), name, since: dsip_transport::now_s(), conversations: vec![] });
            self.set_blocked(blocked);
        }
        // a call with them ends, ringing or up
        let theirs: Vec<(u64, bool)> = self.state().calls.values().filter(|c| c.peer == identity && !c.state.ended())
            .map(|c| (c.id, c.direction == crate::Direction::Incoming && c.state == crate::CallState::Ringing)).collect();
        for (id, ringing) in theirs {
            self.act(Some(id), crate::Pick::Latest, if ringing { Action::Decline } else { Action::HangUp });
        }
        self.uphold_blocks().await;
        self.tell_blocks();
        Response::Ok
    }

    /// Unblock `identity`: they may ask again. What was withdrawn is not given back, and the conversation is not joined
    /// again; what was said in it is listed again, in the chat with them.
    pub(crate) fn unblock(&self, identity: &str) -> Response {
        let mut blocked = self.state().blocked;
        for group in blocked.iter().filter(|b| b.identity == identity).flat_map(|b| &b.conversations) {
            self.set_former(group, Some(identity));
        }
        let before = blocked.len();
        blocked.retain(|b| b.identity != identity);
        if blocked.len() == before {
            return Response::error("they are not blocked");
        }
        self.set_blocked(blocked);
        self.tell_blocks();
        Response::Ok
    }

    /// What is known of the blocked and shared with them here ends: their presence is not followed, their card is not
    /// shown, an introduction of ours is no standing yes to theirs, and every grant they still hold of ours is withdrawn,
    /// one accepted while they were being blocked too. Done again, it changes nothing.
    pub(crate) async fn uphold_blocks(&self) {
        let blocked = self.blocked();
        if blocked.is_empty() {
            return;
        }
        for identity in &blocked {
            if self.state().presence.following.iter().any(|p| p.identity == *identity) {
                self.inner.phone.unwatch(identity);
                self.publish(Change::Unfollowed { identity: identity.clone() });
                self.save_following();
            }
            self.drop_granted_card(identity);
            self.forget_introduced(identity);
        }
        for identity in self.inner.phone.granted().await.unwrap_or_default().iter().filter(|i| blocked.contains(*i)) {
            if let Err(e) = self.inner.phone.revoke_grants_to(identity).await {
                tracing::warn!("withdrawing what was shared with {identity}, who is blocked: {e}");
            }
        }
        self.show_sharing().await;
    }

    /// The messenger carries out the list as it is now.
    fn tell_blocks(&self) {
        if let Some(m) = self.inner.messaging.get() {
            let _ = m.send(messaging::Req::Blocks);
        }
    }

    /// The direct conversation `group` with `identity`, blocked, was left.
    pub(crate) fn left_blocked(&self, identity: &str, group: &str) {
        self.set_former(group, Some(identity));
        let mut blocked = self.state().blocked;
        if let Some(b) = blocked.iter_mut().find(|b| b.identity == identity && !b.conversations.iter().any(|g| g == group)) {
            b.conversations.push(group.to_string());
            self.set_blocked(blocked);
        }
    }

    /// Whether `group` was left on blocking someone, its messages still here.
    pub(crate) fn kept_blocked(&self, group: &str) -> bool {
        self.state().blocked.iter().any(|b| b.conversations.iter().any(|g| g == group))
    }

    /// The messages of `group`, left on blocking someone, are deleted.
    pub(crate) fn forgot_blocked(&self, group: &str) {
        let mut blocked = self.state().blocked;
        for b in &mut blocked {
            b.conversations.retain(|g| g != group);
        }
        self.set_blocked(blocked);
    }
}
