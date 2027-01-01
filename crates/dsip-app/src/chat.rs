//! One chat per person: the direct conversations with an identity, shown as one.
//!
//! There may be several. Blocking someone leaves the conversation with them, and writing to them once unblocked makes
//! another; on their side the one left stays, with nobody else in it. What was said is still one exchange, so it is
//! listed once, under the group id of the conversation that what is written goes to, with every message in order.
//! Commands that name any of them mean all of it.
//!
//! Spec: M§7.2 (a direct conversation is named by the other identity in it), M§7.3 "Leaving", M§8.5 (the order within
//! one). Impl: the order between two is by when their messages were sent, each keeping its own.

use std::collections::{BTreeMap, BTreeSet};

use dsip_messaging_device::Conversation;
use dsip_messenger::Engine;
use dsip_mls::sqlite::SqliteProvider;
use serde_json::Value;

use crate::{save_json, App};

/// The direct conversations this identity left on blocking someone, by group id, with whom: their messages are kept here
/// and the engine lists them no more. In the identity directory.
pub const FORMER_FILE: &str = "former.json";

impl App {
    /// With whom the direct conversation `group`, left on blocking them, was.
    fn former_with(&self, group: &str) -> Option<String> {
        self.inner.former.lock().unwrap_or_else(|e| e.into_inner()).get(group).cloned()
    }

    /// Every conversation left on blocking someone, with whom.
    pub(crate) fn former(&self) -> BTreeMap<String, String> {
        self.inner.former.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The direct conversation `group` with `peer` was left (`Some`), or its messages are deleted (`None`).
    pub(crate) fn set_former(&self, group: &str, peer: Option<&str>) {
        let mut former = self.inner.former.lock().unwrap_or_else(|e| e.into_inner());
        let changed = match peer {
            Some(p) => former.insert(group.to_string(), p.to_string()).as_deref() != Some(p),
            None => former.remove(group).is_some(),
        };
        if changed {
            save_json(&self.inner.identity_dir.join(FORMER_FILE), &*former);
        }
    }
}

/// The other identity of the direct conversation `c`, when they left it. Made, it has both of them (epoch 1): one is
/// missing later only by leaving.
pub(crate) fn gone_from(c: &Conversation) -> Option<String> {
    c.peer.clone().filter(|p| c.kind == "direct" && c.epoch > 1 && !c.members.contains(p))
}

/// The direct conversation with `who` that what is written to them goes to: one they are in, or else the last made of
/// those they left.
pub(crate) fn direct_with<'a>(convs: &'a [Conversation], who: &str) -> Option<&'a Conversation> {
    let theirs = || convs.iter().filter(|c| c.kind == "direct" && c.peer.as_deref() == Some(who));
    theirs().find(|c| gone_from(c).is_none()).or_else(|| theirs().max_by(|a, b| a.conversation.cmp(&b.conversation)))
}

/// With whom the direct conversation `group` is, or was before it was left.
pub(crate) fn peer_of(app: &App, convs: &[Conversation], group: &str) -> Option<String> {
    match convs.iter().find(|c| c.group == group) {
        Some(c) => c.peer.clone().filter(|_| c.kind == "direct"),
        None => app.former_with(group),
    }
}

/// The conversations of the chat with `peer`, by group id.
pub(crate) fn parts_with(app: &App, convs: &[Conversation], peer: &str) -> BTreeSet<String> {
    let listed = convs.iter().filter(|c| c.kind == "direct" && c.peer.as_deref() == Some(peer)).map(|c| c.group.clone());
    listed.chain(app.former().into_iter().filter(|(_, p)| p == peer).map(|(g, _)| g)).collect()
}

/// The conversations of the chat that `group` is of: itself alone, for a group conversation.
pub(crate) fn parts(app: &App, convs: &[Conversation], group: &str) -> BTreeSet<String> {
    match peer_of(app, convs, group) {
        Some(peer) => parts_with(app, convs, &peer),
        None => [group.to_string()].into(),
    }
}

/// The group id the chat with `peer` is listed under.
pub(crate) fn listed_with(engine: &Engine<SqliteProvider>, app: &App, convs: &[Conversation], peer: &str) -> Option<String> {
    let last = |group: &String| engine.thread(group).iter().filter_map(|m| m["object"]["sent_at"].as_i64()).max();
    direct_with(convs, peer).map(|c| c.group.clone()).or_else(|| parts_with(app, convs, peer).into_iter().max_by_key(last))
}

/// The group id under which what is in `group` is shown.
pub(crate) fn listed_as(engine: &Engine<SqliteProvider>, app: &App, group: &str) -> String {
    let convs = engine.conversations(dsip_transport::now_s() as f64);
    peer_of(app, &convs, group).and_then(|p| listed_with(engine, app, &convs, &p)).unwrap_or_else(|| group.to_string())
}

/// The messages of `parts`, each with the group it is in, oldest first: each conversation's in its own order (M§8.5),
/// whatever its senders' clocks said.
pub(crate) fn thread(engine: &Engine<SqliteProvider>, parts: &BTreeSet<String>) -> Vec<(String, Value)> {
    let mut all: Vec<(i64, String, Value)> = vec![];
    for group in parts {
        let mut at = i64::MIN;
        for m in engine.thread(group) {
            at = at.max(m["object"]["sent_at"].as_i64().unwrap_or(at));
            all.push((at, group.clone(), m));
        }
    }
    all.sort_by_key(|(at, ..)| *at); // stable: a conversation's own order stands
    all.into_iter().map(|(_, group, m)| (group, m)).collect()
}
