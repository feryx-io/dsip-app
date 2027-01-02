//! Blocking (M§14.3): whom one app blocks reaches it no more, by a call, a request or a message, while it lets anyone
//! call; the rest of a group they share goes on. A block the app did not get to carry out is carried out at its start.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::time::Duration;

use dsip_app::{App, Blocked, CallState, Change, Command, Config, Direction, MessagingConfig, Response, State, BLOCKED_FILE};
use dsip_mailbox::{MailboxConfig, MailboxServer};
use dsip_testkit::Network;

async fn mailbox(dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str) -> (String, String) {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tcp.local_addr().unwrap().port();
    let mut cfg = MailboxConfig::new(dir.join(name), format!("https://127.0.0.1:{port}/blobs"));
    cfg.serve_any = Some(4);
    cfg.hints_nodes = vec![hints.to_string()];
    cfg.ca = Some(dir.join("cert.pem"));
    let server = MailboxServer::open(cfg).unwrap();
    server.spawn_tasks();
    let did = server.did().to_string();
    let acceptor = tls.clone();
    tokio::spawn(async move { server.serve_tls(tcp, acceptor).await });
    (did, format!("wss://127.0.0.1:{port}/dsip"))
}

async fn app(net: &Network, dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str) -> App {
    let mut cfg = Config::new(net.identity(name), net.url());
    cfg.dialer = Some(net.dialer());
    cfg.audio = None;
    cfg.messaging = Some(MessagingConfig {
        mailbox: mailbox(dir, &format!("mailbox-{name}"), tls, hints).await,
        hints_nodes: vec![hints.into()],
        ca: Some(dir.join("cert.pem")),
        state_dir: dir.join(format!("{name}-messaging")),
        fetch_did_web: false,
        read_receipts: false,
    });
    App::start(cfg).await.expect("the app starts")
}

async fn until(app: &App, what: &str, want: impl Fn(&State) -> bool) {
    tokio::time::timeout(Duration::from_secs(30), async {
        while !want(&app.state()) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}: {:#?}", app.state().messaging));
}

/// `from` introduces itself to `to`, which accepts; the grant reaches `from`.
async fn granted(from: &App, to: &App) {
    let to_did = to.state().me.identity;
    let mut changes = from.subscribe();
    assert_eq!(from.command(Command::Introduce { to: to_did.clone(), purpose: "hello".into(), name: None }).await, Response::Ok);
    let me = from.state().me.identity;
    until(to, "the request", |s| s.messaging.requests.iter().any(|r| r.from == me)).await;
    let id = to.state().messaging.requests.iter().find(|r| r.from == me).unwrap().id.clone();
    assert_eq!(to.command(Command::AcceptRequest { id }).await, Response::Ok);
    tokio::time::timeout(Duration::from_secs(20), async {
        while !matches!(changes.recv().await, Ok(Change::Granted { by }) if by == to_did) {}
    })
    .await
    .expect("the grant");
}

/// Each of `apps` once its hint (with its mailbox) is on the hints node and verifies there: an introduction finds the
/// other's mailbox through it. A fixed wait raced the publishing (seen in CI).
async fn hints_published(hints: &str, apps: &[&App]) {
    let client = dsip_transport::hints::HintsClient::new(vec![hints.to_string()], None).expect("a hints client");
    for app in apps {
        let did = app.state().me.identity;
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let now = dsip_transport::now_s();
                if client.lookup(&did, &dsip_core::did::StaticResolver::default(), now).await.is_some() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{did}'s hint never reached the hints node"));
    }
}

/// Wait for a text in `gid` on `app`'s change stream.
async fn hears(rx: &mut tokio::sync::broadcast::Receiver<Change>, who: &str, gid: &str, text: &str) {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Ok(Change::Message { message }) = rx.recv().await {
                if message.conversation == gid && message.text.as_deref() == Some(text) {
                    return;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{who} never heard {text:?}"));
}

struct Net {
    net: Network,
    dir: PathBuf,
    tls: tokio_rustls::TlsAcceptor,
    hints: String,
}

impl Net {
    async fn new(name: &str) -> Net {
        let dir = std::env::temp_dir().join(format!("dsip-app-block-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
        let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
        Net { net: Network::new(), dir, tls, hints: dsip_testkit::hints_node().await }
    }

    /// Apps bound to their mailboxes, found by their hints. They let anyone call.
    async fn apps<const N: usize>(&self, names: [&str; N]) -> [App; N] {
        let mut apps = vec![];
        for name in names {
            apps.push(app(&self.net, &self.dir, name, &self.tls, &self.hints).await);
        }
        for (a, name) in apps.iter().zip(names) {
            until(a, &format!("{name} bound to the mailbox"), |s| s.messaging.connected).await;
        }
        hints_published(&self.hints, &apps.iter().collect::<Vec<_>>()).await;
        apps.try_into().unwrap_or_else(|_| unreachable!())
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn did(app: &App) -> String {
    app.state().me.identity
}

/// Both have the other's grant: `b` accepted `a`, whose app accepted it back.
async fn contacts(a: &App, b: &App) {
    granted(a, b).await;
    let a_did = did(a);
    until(b, "the grant back", |s| s.messaging.introduced.iter().any(|i| i.to == a_did && i.accepted)).await;
}

async fn say(from: &App, to: &str, text: &str) -> String {
    match from.command(Command::Message { to: to.into(), text: text.into() }).await {
        Response::Conversation { conversation } => conversation,
        other => panic!("not sent: {other:?}"),
    }
}

/// [`say`] to someone unblocked: the conversation left is closed a moment after they are alone in it.
async fn say_again(from: &App, to: &str, text: &str) -> String {
    for _ in 0..100 {
        match from.command(Command::Message { to: to.into(), text: text.into() }).await {
            Response::Conversation { conversation } => return conversation,
            Response::Error { message } if message.contains("not closed yet") => tokio::time::sleep(Duration::from_millis(100)).await,
            other => panic!("not sent: {other:?}"),
        }
    }
    panic!("the conversation left does not close")
}

async fn block(app: &App, who: &str) {
    assert_eq!(app.command(Command::Block { identity: who.into(), name: Some("Alice".into()) }).await, Response::Ok);
}

async fn thread(app: &App, conversation: &str) -> Vec<String> {
    let Response::Thread { messages } = app.command(Command::Thread { conversation: conversation.into() }).await else { panic!("no thread") };
    messages.into_iter().filter_map(|m| m.text).collect()
}

/// Call `to`, and how that ended, without anything done there.
async fn call_ends(from: &App, to: &str) -> String {
    let Response::Call { call } = from.command(Command::Call { to: to.into(), video: false }).await else { panic!("not a call") };
    let reason = |s: &State| match &s.calls[&call].state {
        CallState::Ended { reason } => Some(reason.clone()),
        _ => None,
    };
    until(from, "the call ends", |s| reason(s).is_some()).await;
    reason(&from.state()).unwrap()
}

/// Whether the presence of `who` is shown.
fn sees(s: &State, who: &str) -> bool {
    s.presence.following.iter().any(|p| p.identity == who && p.state.as_deref() == Some("available"))
}

/// Whether `from` is offered to leave `to` a voicemail after a call they declined.
async fn voicemail_offered(from: &App, to: &str) -> bool {
    match from.command(Command::VoicemailOffer { to: to.into(), reason: "user.declined".into() }).await {
        Response::Voicemail { offer, .. } => offer,
        other => panic!("no answer: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_contact_reaches_nobody_until_unblocked_and_accepted_again() {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "off".into())).with_test_writer().try_init();
    let n = Net::new("contact").await;
    let [alice, bob, carol] = n.apps(["Alice", "Bob", "Carol"]).await;
    let (a, b) = (did(&alice), did(&bob));
    contacts(&alice, &bob).await;
    let conversation = say(&alice, &b, "hello").await;
    until(&bob, "her message", |s| s.messaging.conversations.iter().any(|c| c.group == conversation && c.unread == 1)).await;

    assert!(voicemail_offered(&alice, &b).await, "he takes voicemail from her");

    // a call of hers rings here as he blocks her: it ends
    let Response::Call { call } = alice.command(Command::Call { to: b.clone(), video: false }).await else { panic!("not a call") };
    until(&bob, "it rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    block(&bob, &a).await;
    until(&alice, "her call ends", |s| s.calls[&call].state.ended()).await;
    until(&bob, "it stopped ringing", |s| s.calls.values().all(|c| c.state.ended())).await;

    let s = bob.state();
    assert_eq!(s.blocked.iter().map(|x| (x.identity.as_str(), x.name.as_deref())).collect::<Vec<_>>(), [(a.as_str(), Some("Alice"))]);
    assert!(!s.presence.sharing.contains(&a), "nothing is shared with her");
    assert!(!s.presence.following.iter().any(|p| p.identity == a), "she is not followed");
    until(&bob, "the conversation is left", |s| s.messaging.conversations.is_empty() && s.blocked[0].conversations == [conversation.clone()]).await;
    until(&alice, "she is alone in it", |s| s.messaging.conversations.iter().all(|c| c.members == [a.clone()])).await;

    // he lets anyone call, and she is told no more than that he declined
    let mut changes = bob.subscribe();
    let known = bob.state().history.len();
    let before = bob.state().calls.len();
    assert_eq!(call_ends(&alice, &b).await, "user.declined");
    assert_eq!((bob.state().history.len(), bob.state().calls.len()), (known, before), "not a call here, nor in the history");

    assert!(!voicemail_offered(&alice, &b).await, "she records nothing that could not be sent");

    // what she sends now, and her new request, are not shown: Carol's, sent after, is
    assert!(matches!(alice.command(Command::Message { to: b.clone(), text: "why?".into() }).await, Response::Error { .. }), "he left it");
    assert_eq!(alice.command(Command::Introduce { to: b.clone(), purpose: "again".into(), name: None }).await, Response::Ok);
    assert_eq!(carol.command(Command::Introduce { to: b.clone(), purpose: "hi".into(), name: None }).await, Response::Ok);
    let c = did(&carol);
    until(&bob, "Carol's request", |s| s.messaging.requests.iter().any(|r| r.from == c)).await;
    while let Ok(change) = changes.try_recv() {
        match change {
            Change::Message { message } => panic!("shown: {message:?}"),
            Change::Requests { requests } => assert!(requests.iter().all(|r| r.from != a), "shown: {requests:?}"),
            Change::CallAdded { call } => panic!("shown: {call:?}"),
            _ => {}
        }
    }

    // nothing of his goes to her by mistake
    for cmd in [
        Command::Call { to: a.clone(), video: false },
        Command::Message { to: a.clone(), text: "x".into() },
        Command::ShareAgain { identity: a.clone() },
        Command::CreateGroup { members: vec![c.clone(), a.clone()] },
    ] {
        assert!(matches!(bob.command(cmd.clone()).await, Response::Error { .. }), "{cmd:?}");
    }

    // the old messages stay until he deletes them
    assert_eq!(thread(&bob, &conversation).await, ["hello"]);
    assert_eq!(bob.command(Command::DeleteConversation { conversation: conversation.clone() }).await, Response::Ok);
    assert!(thread(&bob, &conversation).await.is_empty() && bob.state().blocked[0].conversations.is_empty());

    // unblocked, she may ask again, and is a contact once he accepts
    assert_eq!(bob.command(Command::Unblock { identity: a.clone() }).await, Response::Ok);
    assert!(bob.state().blocked.is_empty());
    assert!(!bob.state().presence.sharing.contains(&a), "nothing is given back by it");
    assert!(bob.state().messaging.requests.iter().all(|r| r.from != a), "what she asked meanwhile is gone");
    // her own grant to him still stands, so her app says nothing anew: her introduction shows it
    assert_eq!(alice.command(Command::Introduce { to: b.clone(), purpose: "sorry".into(), name: None }).await, Response::Ok);
    until(&bob, "her request", |s| s.messaging.requests.iter().any(|r| r.from == a)).await;
    let id = bob.state().messaging.requests.iter().find(|r| r.from == a).unwrap().id.clone();
    assert_eq!(bob.command(Command::AcceptRequest { id }).await, Response::Ok);
    until(&alice, "accepted again", |s| s.messaging.introduced.iter().any(|i| i.to == b && i.accepted)).await;
    until(&bob, "her presence", |s| sees(s, &a)).await;
    until(&alice, "his presence", |s| sees(s, &b)).await;
    let again = say(&alice, &b, "thank you").await;
    assert_eq!(again, conversation, "she adds him back to the conversation he left");
    until(&bob, "her message", |s| s.messaging.conversations.iter().any(|c| c.group == again && c.unread == 1)).await;
    for x in [alice, bob, carol] {
        x.stop().await;
    }
}

/// Unblocked and shared with again, all is as before he blocked her, and nobody introduces themselves.
#[tokio::test(flavor = "multi_thread")]
async fn unblocked_and_shared_with_again_they_are_contacts_as_before() {
    let n = Net::new("again").await;
    let [alice, bob] = n.apps(["Alice", "Bob"]).await;
    let (a, b) = (did(&alice), did(&bob));
    contacts(&alice, &bob).await;
    let conversation = say(&alice, &b, "hello").await;
    until(&bob, "her message", |s| s.messaging.conversations.iter().any(|c| c.group == conversation)).await;
    until(&alice, "his presence", |s| sees(s, &b)).await;
    block(&bob, &a).await;
    until(&alice, "she is alone in it", |s| s.messaging.conversations.iter().all(|c| c.members == [a.clone()])).await;
    until(&alice, "his presence is gone", |s| !sees(s, &b)).await;

    assert_eq!(bob.command(Command::Unblock { identity: a.clone() }).await, Response::Ok);
    assert!(bob.state().presence.again.contains(&a), "the screen offers it");
    assert_eq!(bob.command(Command::ShareAgain { identity: a.clone() }).await, Response::Ok);
    until(&alice, "his presence again", |s| sees(s, &b)).await;
    until(&bob, "her presence again", |s| sees(s, &a)).await;
    let mut his = bob.subscribe();
    let now = say(&alice, &b, "thank you").await;
    hears(&mut his, "Bob", &now, "thank you").await;
    assert!(bob.state().messaging.requests.is_empty(), "nobody asked");
    for x in [alice, bob] {
        x.stop().await;
    }
}

/// Unblocking gives nothing back, but he may write to her: she can answer there, and what she sends him from her
/// contacts goes there too, not to the conversation he left.
#[tokio::test(flavor = "multi_thread")]
async fn unblocked_and_written_to_first_they_can_answer_and_no_more() {
    let n = Net::new("first").await;
    let [alice, bob] = n.apps(["Alice", "Bob"]).await;
    let (a, b) = (did(&alice), did(&bob));
    contacts(&alice, &bob).await;
    let left = say(&alice, &b, "hello").await;
    until(&bob, "her message", |s| s.messaging.conversations.iter().any(|c| c.group == left)).await;
    block(&bob, &a).await;
    until(&alice, "she is alone in it", |s| s.messaging.conversations.iter().all(|c| c.members == [a.clone()])).await;
    assert_eq!(bob.command(Command::Unblock { identity: a.clone() }).await, Response::Ok);
    assert!(matches!(alice.command(Command::Message { to: b.clone(), text: "me first".into() }).await, Response::Error { .. }), "nothing is given back by it");

    let mut hers = alice.subscribe();
    let now = say_again(&bob, &a, "sorry").await;
    hears(&mut hers, "Alice", &now, "sorry").await;
    assert_ne!(now, left, "another conversation");
    let mut his = bob.subscribe();
    assert_eq!(say(&alice, &b, "fine").await, now, "to him, not to the conversation he left");
    hears(&mut his, "Bob", &now, "fine").await;
    assert!(voicemail_offered(&alice, &b).await, "nor only a message: a voicemail goes there too");
    assert_eq!(say(&alice, &left, "there").await, now, "the one he left names him too");
    hears(&mut his, "Bob", &now, "there").await;
    assert!(!bob.state().presence.sharing.contains(&a), "she may answer, and no more");
    for x in [alice, bob] {
        x.stop().await;
    }
}

/// However often he blocked her and wrote again, each has one chat with the other, with all that was said in it: read,
/// written to and deleted as one.
#[tokio::test(flavor = "multi_thread")]
async fn one_chat_with_everything_said_however_often_blocked() {
    let n = Net::new("onechat").await;
    let [alice, bob] = n.apps(["Alice", "Bob"]).await;
    let (a, b) = (did(&alice), did(&bob));
    contacts(&alice, &bob).await;
    let first = say(&alice, &b, "one").await;
    until(&bob, "her message", |s| s.messaging.conversations.iter().any(|c| c.group == first && c.unread == 1)).await;
    let only = |s: &State| {
        assert!(s.messaging.conversations.len() < 2, "one chat: {:?}", s.messaging.conversations);
        s.messaging.conversations.first().cloned()
    };
    let mut groups = vec![first.clone()];
    // more often than its app leaves keys to be added with at once: each new conversation reaches her
    for text in ["two", "three", "four", "five"] {
        block(&bob, &a).await;
        until(&bob, "it is not listed while she is blocked", |s| only(s).is_none() && !s.blocked[0].conversations.is_empty()).await;
        until(&alice, "she is told that nothing can be sent", |s| only(s).is_some_and(|c| c.closed && c.members == [a.clone()])).await;
        assert_eq!(bob.command(Command::Unblock { identity: a.clone() }).await, Response::Ok);
        until(&bob, "what was said is listed again", |s| only(s).is_some_and(|c| c.peer.as_ref() == Some(&a) && !c.closed)).await;
        // from the chat as it is listed
        let listed = only(&bob.state()).unwrap().group;
        let mut hers = alice.subscribe();
        let now = say_again(&bob, &listed, text).await;
        hears(&mut hers, "Alice", &now, text).await;
        until(&alice, "it is open again", |s| only(s).is_some_and(|c| c.group == now && !c.closed && c.members.len() == 2)).await;
        assert_eq!(only(&bob.state()).unwrap().group, now);
        groups.push(now);
    }
    // any of them names all of it
    for group in &groups {
        assert_eq!(thread(&alice, group).await, ["one", "two", "three", "four", "five"]);
        assert_eq!(thread(&bob, group).await, ["one", "two", "three", "four", "five"]);
    }
    let now = groups.last().unwrap().clone();
    let Response::Thread { messages } = bob.command(Command::Thread { conversation: first.clone() }).await else { panic!("no thread") };
    assert!(messages.iter().all(|m| m.conversation == now), "every message is where the chat is listed");
    assert_eq!(only(&alice.state()).unwrap().unread, 4);
    assert_eq!(alice.command(Command::Read { conversation: now.clone(), through: None }).await, Response::Ok);
    until(&alice, "all is read", |s| only(s).is_some_and(|c| c.unread == 0)).await;

    // an old message, then everything
    let old = messages[0].id.clone();
    assert_eq!(bob.command(Command::DeleteMessage { conversation: now.clone(), id: old }).await, Response::Ok);
    assert_eq!(thread(&bob, &now).await, ["two", "three", "four", "five"]);
    for (app, peer) in [(&alice, &b), (&bob, &a)] {
        assert_eq!(app.command(Command::DeleteConversation { conversation: now.clone() }).await, Response::Ok);
        until(app, "nothing is listed", |s| only(s).is_none()).await;
        for group in &groups {
            assert!(thread(app, group).await.is_empty());
        }
        assert_eq!(say(app, peer, "anew").await, now, "the same conversation");
        assert_eq!(thread(app, &now).await.last().unwrap(), "anew");
        until(app, "listed again", |s| only(s).is_some()).await;
    }
    for x in [alice, bob] {
        x.stop().await;
    }
}

/// Unblocked and not written to since, what was said before is listed, and can be deleted.
#[tokio::test(flavor = "multi_thread")]
async fn unblocked_what_was_said_before_can_be_deleted() {
    let n = Net::new("before").await;
    let [alice, bob] = n.apps(["Alice", "Bob"]).await;
    let (a, b) = (did(&alice), did(&bob));
    contacts(&alice, &bob).await;
    let group = say(&alice, &b, "hello").await;
    until(&bob, "her message", |s| s.messaging.conversations.iter().any(|c| c.group == group && c.unread == 1)).await;
    block(&bob, &a).await;
    until(&bob, "it is left", |s| s.blocked[0].conversations == [group.clone()]).await;
    assert_eq!(bob.command(Command::Unblock { identity: a }).await, Response::Ok);
    until(&bob, "it is listed", |s| s.messaging.conversations.iter().any(|c| c.group == group)).await;
    assert_eq!(bob.command(Command::DeleteConversation { conversation: group.clone() }).await, Response::Ok);
    until(&bob, "nothing is listed", |s| s.messaging.conversations.is_empty()).await;
    assert!(thread(&bob, &group).await.is_empty());
    for x in [alice, bob] {
        x.stop().await;
    }
}

/// Blocked again, after an unblocking and however they came to talk again, she is offered no voicemail: each of the
/// conversations he left counts, not only the first.
#[tokio::test(flavor = "multi_thread")]
async fn blocked_again_they_are_offered_no_voicemail() {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "off".into())).with_test_writer().try_init();
    let n = Net::new("twice").await;
    let [alice, bob] = n.apps(["Alice", "Bob"]).await;
    let (a, b) = (did(&alice), did(&bob));
    contacts(&alice, &bob).await;
    let first = say(&alice, &b, "hello").await;
    until(&bob, "her message", |s| s.messaging.conversations.iter().any(|c| c.group == first)).await;
    let alone = |s: &State| s.messaging.conversations.iter().all(|c| c.members == [a.clone()]);

    // he blocks her, unblocks her and writes first: another conversation
    block(&bob, &a).await;
    until(&alice, "she is alone in it", alone).await;
    assert_eq!(bob.command(Command::Unblock { identity: a.clone() }).await, Response::Ok);
    let mut hers = alice.subscribe();
    let second = say_again(&bob, &a, "sorry").await;
    hears(&mut hers, "Alice", &second, "sorry").await;
    assert_ne!(first, second);
    block(&bob, &a).await;
    until(&alice, "she is alone in both", alone).await;
    assert!(!voicemail_offered(&alice, &b).await, "blocked again after he wrote first");

    // the same, and he accepts her anew before he blocks her
    assert_eq!(bob.command(Command::Unblock { identity: a.clone() }).await, Response::Ok);
    let mut hers = alice.subscribe();
    let third = say_again(&bob, &a, "once more").await;
    hears(&mut hers, "Alice", &third, "once more").await;
    assert_eq!(bob.command(Command::ShareAgain { identity: a.clone() }).await, Response::Ok);
    until(&alice, "his presence again", |s| sees(s, &b)).await;
    assert!(voicemail_offered(&alice, &b).await, "he takes voicemail from her again");
    block(&bob, &a).await;
    until(&alice, "she is alone in all", alone).await;
    assert!(!voicemail_offered(&alice, &b).await, "blocked again after he accepted her anew");
    for to in [b.clone(), first, second, third] {
        match alice.command(Command::Message { to: to.clone(), text: "x".into() }).await {
            Response::Error { message } => assert!(message.contains("introduce yourself"), "{to}: {message}"),
            other => panic!("sent to nobody: {other:?}"),
        }
    }
    for x in [alice, bob] {
        x.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn in_a_group_the_blocked_one_s_messages_count_for_nothing_and_the_others_do() {
    let n = Net::new("group").await;
    let [alice, bob, carol] = n.apps(["Alice", "Bob", "Carol"]).await;
    let (a, b, c) = (did(&alice), did(&bob), did(&carol));
    contacts(&carol, &alice).await;
    contacts(&carol, &bob).await;
    let Response::Conversation { conversation: gid } = carol.command(Command::CreateGroup { members: vec![a.clone(), b.clone()] }).await else {
        panic!("no group")
    };
    for x in [&alice, &bob] {
        until(x, "the group", |s| s.messaging.conversations.iter().any(|g| g.group == gid && g.members.len() == 3)).await;
    }
    block(&bob, &a).await;
    let mut changes = bob.subscribe();
    say(&alice, &gid, "from Alice").await;
    // it is there for the screen to say so
    tokio::time::timeout(Duration::from_secs(30), async {
        while !matches!(changes.recv().await, Ok(Change::Message { message }) if message.from == a) {}
    })
    .await
    .expect("her message in the group");
    assert_eq!(bob.state().messaging.conversations[0].unread, 0, "it is no news");
    assert_eq!(bob.state().messaging.conversations[0].last_at, None, "nor does it bring the group up");
    say(&carol, &gid, "from Carol").await;
    until(&bob, "Carol's counts", |s| s.messaging.conversations.iter().any(|g| g.group == gid && g.unread == 1 && g.members.len() == 3)).await;
    assert!(bob.state().messaging.conversations[0].members.contains(&c), "he is still in it");
    for x in [alice, bob, carol] {
        x.stop().await;
    }
}

/// The app was stopped, or had no network, right after the list was written: the rest is done at the next start.
#[tokio::test(flavor = "multi_thread")]
async fn a_block_cut_short_is_carried_out_at_the_next_start_and_kept() {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "off".into())).with_test_writer().try_init();
    let n = Net::new("restart").await;
    let [alice] = n.apps(["Alice"]).await;
    // Bob's identity and mailbox are the same at each start
    let id_dir = n.net.identity("Bob").dir;
    let bobs = mailbox(&n.dir, "mailbox-Bob", &n.tls, &n.hints).await;
    let start = || {
        let mut cfg = Config::new(dsip_phone::Identity::load(&id_dir).unwrap(), n.net.url());
        cfg.dialer = Some(n.net.dialer());
        cfg.audio = None;
        cfg.messaging = Some(MessagingConfig {
            mailbox: bobs.clone(),
            hints_nodes: vec![n.hints.clone()],
            ca: Some(n.dir.join("cert.pem")),
            state_dir: n.dir.join("Bob-messaging"),
            fetch_did_web: false,
            read_receipts: false,
        });
        App::start(cfg)
    };
    let bob = start().await.unwrap();
    until(&bob, "Bob bound", |s| s.messaging.connected).await;
    hints_published(&n.hints, &[&bob]).await;
    let (a, b) = (did(&alice), did(&bob));
    contacts(&alice, &bob).await;
    let conversation = say(&alice, &b, "hello").await;
    until(&bob, "her message", |s| s.messaging.conversations.iter().any(|c| c.group == conversation)).await;
    bob.stop().await;
    // the messenger stopped may still hold a connection: one begun beside it can wait 30 s for its first answer
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let list = [Blocked { identity: a.clone(), name: None, since: 1, conversations: vec![] }];
    std::fs::write(id_dir.join(BLOCKED_FILE), serde_json::to_vec(&list).unwrap()).unwrap();
    let bob = start().await.unwrap();
    until(&bob, "left, and nothing shared", |s| {
        s.messaging.connected && s.messaging.conversations.is_empty() && s.blocked[0].conversations == [conversation.clone()] && !s.presence.sharing.contains(&a)
    })
    .await;
    until(&alice, "she is alone in it", |s| s.messaging.conversations.iter().all(|c| c.members == [a.clone()])).await;
    assert_eq!(call_ends(&alice, &b).await, "user.declined");
    assert!(!bob.state().history.iter().any(|c| c.direction == Direction::Incoming));
    bob.stop().await;
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let bob = start().await.unwrap();
    assert_eq!(bob.state().blocked[0].identity, a, "kept");

    // unblocked and asked again, he writes first: she hears it, though she still has the one he left
    until(&bob, "Bob bound", |s| s.messaging.connected).await;
    assert_eq!(bob.command(Command::Unblock { identity: a.clone() }).await, Response::Ok);
    assert_eq!(alice.command(Command::Introduce { to: b.clone(), purpose: "again".into(), name: None }).await, Response::Ok);
    until(&bob, "her request", |s| s.messaging.requests.iter().any(|r| r.from == a)).await;
    let id = bob.state().messaging.requests[0].id.clone();
    assert_eq!(bob.command(Command::AcceptRequest { id }).await, Response::Ok);
    let mut hers = alice.subscribe();
    let now = say(&bob, &a, "hello again").await;
    hears(&mut hers, "Alice", &now, "hello again").await;
    bob.stop().await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    alice.stop().await;
}
