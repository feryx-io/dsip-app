//! Presence between two apps, each with its own mailbox, found through hints: Alice introduces herself, Bob accepts,
//! and the grant his phone issued (calls, messages and presence) reaches Alice through her mailbox. Her app hands it to
//! her phone and follows Bob, so his relay admits her: she sees his relay's claim, then the state he picks, then the
//! next. Accepting introduces Bob to Alice in turn, which her app accepts by itself (she asked first): he follows her
//! too.
#![cfg(target_os = "linux")]

use std::path::Path;
use std::time::Duration;

use dsip_app::{App, Change, Command, Config, MessagingConfig, PresenceView, Response};
use dsip_mailbox::{MailboxConfig, MailboxServer};
use dsip_testkit::Network;

/// A mailbox enrolling identities that bind, on 127.0.0.1 under the shared test certificate.
async fn mailbox(dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str) -> (String, String) {
    mailbox_taking(dir, name, tls, hints, None).await
}

/// One that takes `intro_limit` introductions and grants an hour from a sender and for an inbox (§19.4), not its 5.
async fn mailbox_taking(dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str, intro_limit: Option<usize>) -> (String, String) {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tcp.local_addr().unwrap().port();
    let mut cfg = MailboxConfig::new(dir.join(name), format!("https://127.0.0.1:{port}/blobs"));
    cfg.serve_any = Some(4);
    if let Some(n) = intro_limit {
        cfg.intro_limit = n;
    }
    cfg.hints_nodes = vec![hints.to_string()];
    cfg.ca = Some(dir.join("cert.pem"));
    let server = MailboxServer::open(cfg).unwrap();
    server.spawn_tasks();
    let did = server.did().to_string();
    let acceptor = tls.clone();
    tokio::spawn(async move { server.serve_tls(tcp, acceptor).await });
    (did, format!("wss://127.0.0.1:{port}/dsip"))
}

async fn app(net: &Network, dir: &Path, name: &str, mailbox: (String, String), hints: &str) -> App {
    app_as(net, net.identity(name), dir, name, mailbox, hints).await
}

async fn app_as(net: &Network, identity: dsip_phone::Identity, dir: &Path, name: &str, mailbox: (String, String), hints: &str) -> App {
    app_with(net, identity, dir, name, mailbox, hints, false).await
}

/// With `first_contact`, as the app's settings have it: a caller this identity granted nothing is refused (§19.4).
async fn app_with(net: &Network, identity: dsip_phone::Identity, dir: &Path, name: &str, mailbox: (String, String), hints: &str, first_contact: bool) -> App {
    app_granting(net, identity, dir, name, mailbox, hints, first_contact, dsip_app::GrantPolicy::default()).await
}

/// With the grants it issues lasting and renewed as `grants` has it.
#[allow(clippy::too_many_arguments)]
async fn app_granting(net: &Network, identity: dsip_phone::Identity, dir: &Path, name: &str, mailbox: (String, String), hints: &str, first_contact: bool,
                      grants: dsip_app::GrantPolicy) -> App {
    let mut cfg = Config::new(identity, net.url());
    cfg.first_contact = first_contact;
    cfg.grants = grants;
    cfg.dialer = Some(net.dialer());
    cfg.audio = None;
    // the phone looks callees up where the messenger does, as the app's settings have it
    cfg.hints = Some(dsip_transport::hints::HintsClient::new(vec![hints.into()], None).unwrap());
    cfg.messaging = Some(MessagingConfig {
        mailbox,
        hints_nodes: vec![hints.into()],
        ca: Some(dir.join("cert.pem")),
        state_dir: dir.join(format!("{name}-messaging")),
        fetch_did_web: false,
        read_receipts: false,
    });
    App::start(cfg).await.expect("the app starts")
}

async fn until(app: &App, what: &str, want: impl Fn(&dsip_app::State) -> bool) {
    tokio::time::timeout(Duration::from_secs(20), async {
        while !want(&app.state()) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}: {:#?}", app.state().presence));
}

fn shown(app: &App, identity: &str) -> Option<PresenceView> {
    app.state().presence.following.into_iter().find(|p| p.identity == identity)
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

#[tokio::test(flavor = "multi_thread")]
async fn accepting_an_introduction_shares_presence_with_the_one_who_asked() {
    let dir = std::env::temp_dir().join(format!("dsip-app-presence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let alice = app(&net, &dir, "Alice", mailbox(&dir, "mailbox-a", &tls, &hints).await, &hints).await;
    let bob = app(&net, &dir, "Bob", mailbox(&dir, "mailbox-b", &tls, &hints).await, &hints).await;
    let (alice_did, bob_did) = (alice.state().me.identity, bob.state().me.identity);
    for (who, a) in [("Alice", &alice), ("Bob", &bob)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob]).await;

    let mut a_changes = alice.subscribe();
    assert_eq!(alice.command(Command::Introduce { to: bob_did.clone(), purpose: "hello".into(), name: None }).await, Response::Ok);
    until(&bob, "Bob sees the request", |s| !s.messaging.requests.is_empty()).await;
    let id = bob.state().messaging.requests[0].id.clone();
    assert_eq!(bob.command(Command::AcceptRequest { id }).await, Response::Ok);
    tokio::time::timeout(Duration::from_secs(20), async {
        while !matches!(a_changes.recv().await, Ok(Change::Granted { by }) if by == bob_did) {}
    })
    .await
    .expect("Alice's grant");

    // the grant shares presence: Alice follows Bob, and his relay says he is there (§9.3)
    until(&alice, "Bob's relay's claim", |_| shown(&alice, &bob_did).is_some_and(|p| p.source.as_deref() == Some("assertion"))).await;
    assert_eq!(shown(&alice, &bob_did).unwrap().state.as_deref(), Some("available"));

    // P§3: the state Bob picks, signed by his device
    assert_eq!(bob.command(Command::SetPresence { state: Some("busy".into()) }).await, Response::Ok);
    assert_eq!(bob.state().presence.mine.as_deref(), Some("busy"));
    until(&alice, "Bob busy", |_| shown(&alice, &bob_did).is_some_and(|p| p.state.as_deref() == Some("busy") && p.source.as_deref() == Some("record"))).await;
    // P§8: a change within the publish interval is held back, then sent
    assert_eq!(bob.command(Command::SetPresence { state: Some("dnd".into()) }).await, Response::Ok);
    until(&alice, "Bob dnd", |_| shown(&alice, &bob_did).is_some_and(|p| p.state.as_deref() == Some("dnd"))).await;

    // and the other way: Bob's app introduced him back, Alice's accepted it by itself, and he follows her (P§6)
    until(&bob, "Bob holds Alice's grant", |s| s.messaging.introduced.iter().any(|i| i.to == alice_did && i.accepted)).await;
    assert!(alice.state().messaging.requests.is_empty(), "accepted by itself, never left waiting");
    assert_eq!(alice.state().names.get(&bob_did).map(String::as_str), Some("Bob"), "Bob is Alice's contact, by his name");
    assert_eq!(alice.command(Command::SetPresence { state: Some("away".into()) }).await, Response::Ok);
    until(&bob, "Alice away", |_| shown(&bob, &alice_did).is_some_and(|p| p.state.as_deref() == Some("away"))).await;
    // no further round: each holds the other's grant, and neither introduces itself again
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(alice.state().messaging.requests.is_empty() && bob.state().messaging.requests.is_empty());
    assert_eq!(alice.state().messaging.introduced.len(), 1);
    assert_eq!(bob.state().messaging.introduced.len(), 1);

    assert!(matches!(bob.command(Command::SetPresence { state: Some("asleep".into()) }).await, Response::Error { .. }));
    assert_eq!(alice.command(Command::UnwatchPresence { identity: bob_did.clone() }).await, Response::Ok);
    assert!(shown(&alice, &bob_did).is_none());
    alice.stop().await;
    bob.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// Introduce `from` to `to`, accept it there, and wait for the grant to reach `from`.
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

#[tokio::test(flavor = "multi_thread")]
async fn revoking_a_grant_sends_the_others_new_keys_through_their_mailboxes() {
    let dir = std::env::temp_dir().join(format!("dsip-app-sealed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let alice = app(&net, &dir, "Alice", mailbox(&dir, "mailbox-a", &tls, &hints).await, &hints).await;
    let bob = app(&net, &dir, "Bob", mailbox(&dir, "mailbox-b", &tls, &hints).await, &hints).await;
    let carol = app(&net, &dir, "Carol", mailbox(&dir, "mailbox-c", &tls, &hints).await, &hints).await;
    let (bob_did, carol_did) = (bob.state().me.identity, carol.state().me.identity);
    for (who, a) in [("Alice", &alice), ("Bob", &bob), ("Carol", &carol)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob, &carol]).await;
    granted(&alice, &bob).await;
    granted(&carol, &bob).await;

    // P§12.3: Bob's record is sealed; the keys his grants carried open it for both
    assert_eq!(bob.command(Command::SetPresence { state: Some("busy".into()) }).await, Response::Ok);
    for (who, a) in [("Alice", &alice), ("Carol", &carol)] {
        until(a, &format!("{who} reads Bob busy"), |_| {
            shown(a, &bob_did).is_some_and(|p| p.state.as_deref() == Some("busy") && p.source.as_deref() == Some("record") && p.unreadable == 0)
        })
        .await;
    }

    // P§12.5: withdrawing Carol's grant rotates the keys; Alice's new grant is deposited at her mailbox
    // (a grant that follows the one she holds: she is told of no acceptance, so what shows it arrived is that she reads
    // what Bob seals next)
    let alice_did = alice.state().me.identity;
    until(&bob, "Bob shown as sharing with both", |s| s.presence.sharing.contains(&carol_did) && s.presence.sharing.contains(&alice_did)).await;
    assert_eq!(bob.command(Command::RevokeGrants { identity: carol_did.clone() }).await, Response::Revoked { count: 1 });
    // found on devices: the menu went on offering to stop sharing with someone nothing was shared with any more
    assert_eq!(bob.state().presence.sharing, vec![alice_did.clone()]);
    assert_eq!(bob.command(Command::SetPresence { state: Some("away".into()) }).await, Response::Ok);
    until(&alice, "Alice reads Bob away", |_| shown(&alice, &bob_did).is_some_and(|p| p.state.as_deref() == Some("away") && p.unreadable == 0)).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_ne!(shown(&carol, &bob_did).and_then(|p| p.state).as_deref(), Some("away"), "Carol no longer reads Bob");
    assert_eq!(bob.command(Command::RevokeGrants { identity: carol_did.clone() }).await, Response::Revoked { count: 0 });

    // §19.4 "Granting again after a revocation": Carol, who introduces nothing, is given a grant again; it follows
    // the one she still holds, and with it she reads what Bob seals now and is shown as shared with
    assert_eq!(bob.state().presence.again, vec![carol_did.clone()]);
    assert!(matches!(bob.command(Command::ShareAgain { identity: alice_did.clone() }).await, Response::Error { .. }), "Alice's grant is live");
    assert_eq!(bob.command(Command::ShareAgain { identity: carol_did.clone() }).await, Response::Ok);
    let now = bob.state().presence;
    assert!(now.sharing.contains(&carol_did) && now.sharing.contains(&alice_did), "shared with both again: {:?}", now.sharing);
    assert_eq!(now.again, Vec::<String>::new());
    until(&carol, "Carol reads Bob away, shared with again", |_| shown(&carol, &bob_did).is_some_and(|p| p.state.as_deref() == Some("away") && p.unreadable == 0)).await;
    assert!(matches!(bob.command(Command::ShareAgain { identity: carol_did }).await, Response::Error { .. }), "given again once");
    for a in [&alice, &bob, &carol] {
        a.stop().await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn following_resumes_when_the_app_starts_again() {
    let dir = std::env::temp_dir().join(format!("dsip-app-resume-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let alice_id = net.identity("Alice");
    let alice_dir = alice_id.dir.clone();
    let alice_mailbox = mailbox(&dir, "mailbox-a", &tls, &hints).await;
    let alice = app_as(&net, alice_id, &dir, "Alice", alice_mailbox.clone(), &hints).await;
    let bob = app(&net, &dir, "Bob", mailbox(&dir, "mailbox-b", &tls, &hints).await, &hints).await;
    let carol = app(&net, &dir, "Carol", mailbox(&dir, "mailbox-c", &tls, &hints).await, &hints).await;
    let (bob_did, carol_did) = (bob.state().me.identity, carol.state().me.identity);
    for (who, a) in [("Alice", &alice), ("Bob", &bob), ("Carol", &carol)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob, &carol]).await;
    granted(&alice, &bob).await;
    granted(&alice, &carol).await;
    assert_eq!(bob.command(Command::SetPresence { state: Some("busy".into()) }).await, Response::Ok);
    until(&alice, "Bob busy", |_| shown(&alice, &bob_did).is_some_and(|p| p.state.as_deref() == Some("busy"))).await;
    // unfollowed, Carol is not followed again
    assert_eq!(alice.command(Command::UnwatchPresence { identity: carol_did.clone() }).await, Response::Ok);
    alice.stop().await;

    // the same identity, started again: it follows Bob, with the grant its phone kept, and reads his sealed record
    let alice = app_as(&net, dsip_phone::Identity::load(&alice_dir).unwrap(), &dir, "Alice", alice_mailbox, &hints).await;
    until(&alice, "Bob busy, after the restart", |_| {
        shown(&alice, &bob_did).is_some_and(|p| p.state.as_deref() == Some("busy") && p.source.as_deref() == Some("record"))
    })
    .await;
    assert!(shown(&alice, &carol_did).is_none(), "{:?}", alice.state().presence);
    for a in [&alice, &bob, &carol] {
        a.stop().await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Found on devices: an identity given a delegated key agreement key (§7.3) by a newer app derived other presence keys
/// than the ones its contacts' grants carried (P§12.1), and was shown as sealed to others from then on. Now it rotates
/// as it starts and each contact is sent the keys in use through its mailbox (P§12.5).
#[tokio::test(flavor = "multi_thread")]
async fn a_contact_still_reads_presence_once_the_identity_has_a_key_agreement_key() {
    let dir = std::env::temp_dir().join(format!("dsip-app-secret-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let bob_id = net.identity("Bob");
    assert!(bob_id.key_agreement.is_none(), "as an identity made before the app kept one");
    let bob_dir = bob_id.dir.clone();
    let bob_mailbox = mailbox(&dir, "mailbox-b", &tls, &hints).await;
    let bob = app_as(&net, bob_id, &dir, "Bob", bob_mailbox.clone(), &hints).await;
    let alice = app(&net, &dir, "Alice", mailbox(&dir, "mailbox-a", &tls, &hints).await, &hints).await;
    let bob_did = bob.state().me.identity;
    for (who, a) in [("Alice", &alice), ("Bob", &bob)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob]).await;
    granted(&alice, &bob).await;
    let read = |state: &'static str| {
        let (alice, bob_did) = (&alice, bob_did.clone());
        move |_: &dsip_app::State| shown(alice, &bob_did).is_some_and(|p| p.state.as_deref() == Some(state) && p.source.as_deref() == Some("record"))
    };
    assert_eq!(bob.command(Command::SetPresence { state: Some("busy".into()) }).await, Response::Ok);
    until(&alice, "Bob busy", read("busy")).await;
    bob.stop().await;

    // the same identity, now with a delegated key agreement key: its presence keys come from another secret
    let mut bob_id = dsip_phone::Identity::load(&bob_dir).unwrap();
    let secret = bob_id.derived_key_agreement_secret(0).unwrap();
    bob_id.issue_key_agreement(secret, dsip_transport::now_s()).unwrap();
    let bob = app_as(&net, bob_id, &dir, "Bob", bob_mailbox, &hints).await;
    until(&bob, "Bob bound to the mailbox again", |s| s.messaging.connected).await;
    assert_eq!(bob.command(Command::SetPresence { state: Some("away".into()) }).await, Response::Ok);
    until(&alice, "Bob away, read with the keys that followed", read("away")).await;
    for a in [&alice, &bob] {
        a.stop().await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Found on devices: with presence automatic, a call showed neither side as on a call. Now each says `busy` while the
/// call is up, and `available` once it is over; a state the user chose is left as chosen.
#[tokio::test(flavor = "multi_thread")]
async fn on_automatic_a_call_shows_both_busy_until_it_ends() {
    let dir = std::env::temp_dir().join(format!("dsip-app-auto-busy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let alice = app(&net, &dir, "Alice", mailbox(&dir, "mailbox-a", &tls, &hints).await, &hints).await;
    let bob = app(&net, &dir, "Bob", mailbox(&dir, "mailbox-b", &tls, &hints).await, &hints).await;
    let (alice_did, bob_did) = (alice.state().me.identity, bob.state().me.identity);
    for (who, a) in [("Alice", &alice), ("Bob", &bob)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob]).await;
    granted(&alice, &bob).await;
    until(&bob, "Bob holds Alice's grant", |s| s.messaging.introduced.iter().any(|i| i.to == alice_did && i.accepted)).await;
    let is = |app: &App, who: &str, state: &str| shown(app, who).is_some_and(|p| p.state.as_deref() == Some(state));
    until(&alice, "Bob there", |_| is(&alice, &bob_did, "available")).await;
    until(&bob, "Alice there", |_| is(&bob, &alice_did, "available")).await;

    let call = |r: Response| match r {
        Response::Call { call } => call,
        other => panic!("not a call: {other:?}"),
    };
    call(alice.command(Command::Call { to: bob_did.clone(), video: false }).await);
    until(&bob, "Bob's call rings", |s| s.calls.values().any(|c| c.state == dsip_app::CallState::Ringing)).await;
    call(bob.command(Command::Answer { call: None }).await);
    until(&alice, "Bob on a call", |_| is(&alice, &bob_did, "busy")).await;
    until(&bob, "Alice on a call", |_| is(&bob, &alice_did, "busy")).await;
    assert_eq!((alice.state().presence.mine, bob.state().presence.mine), (None, None), "still automatic");

    // P§8: hung up within the publish interval, the end is still told
    call(alice.command(Command::Hangup { call: None }).await);
    until(&alice, "Bob off the call", |_| is(&alice, &bob_did, "available")).await;
    until(&bob, "Alice off the call", |_| is(&bob, &alice_did, "available")).await;

    // a state Bob chose stays through a call
    assert_eq!(bob.command(Command::SetPresence { state: Some("dnd".into()) }).await, Response::Ok);
    until(&alice, "Bob dnd", |_| is(&alice, &bob_did, "dnd")).await;
    call(alice.command(Command::Call { to: bob_did.clone(), video: false }).await);
    until(&bob, "Bob's call rings", |s| s.calls.values().any(|c| c.state == dsip_app::CallState::Ringing)).await;
    call(bob.command(Command::Answer { call: None }).await);
    until(&bob, "Alice on a call", |_| is(&bob, &alice_did, "busy")).await;
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert!(is(&alice, &bob_did, "dnd"), "Bob's own choice stands");

    // found on devices: back to automatic, the state chosen went on showing. On a call it is busy at once, and
    // available once the call is over
    assert_eq!(bob.command(Command::SetPresence { state: None }).await, Response::Ok);
    until(&alice, "Bob automatic again, on a call", |_| is(&alice, &bob_did, "busy")).await;
    call(alice.command(Command::Hangup { call: None }).await);
    until(&alice, "Bob automatic, off the call", |_| is(&alice, &bob_did, "available")).await;
    assert_eq!(bob.command(Command::SetPresence { state: Some("offline".into()) }).await, Response::Ok);
    until(&alice, "Bob invisible", |_| is(&alice, &bob_did, "offline")).await;
    assert_eq!(bob.command(Command::SetPresence { state: None }).await, Response::Ok);
    until(&alice, "Bob automatic again", |_| is(&alice, &bob_did, "available")).await;
    assert_eq!(bob.state().presence.mine, None);
    alice.stop().await;
    bob.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// P§13 (2.0, spec-gap 275): a phone woken for calls shows its user available while they have the app in front, and reachable once
/// it sleeps; what they chose is what it shows, asleep and started again too.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_sleeps_is_reachable_or_what_its_user_chose() {
    let dir = std::env::temp_dir().join(format!("dsip-app-reachable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let gw = dsip_testkit::PushGateway::start().await;
    let net = Network::waking(&gw);
    let alice = app(&net, &dir, "Alice", mailbox(&dir, "mailbox-a", &tls, &hints).await, &hints).await;
    let phone = |id| {
        let mut cfg = Config::new(id, net.url());
        cfg.dialer = Some(net.dialer());
        cfg.audio = None;
        cfg.wake = Some(dsip_app::WakeConfig { gateway: gw.did.clone(), client: Some(gw.client.clone()) });
        cfg
    };
    let mailbox_b = mailbox(&dir, "mailbox-b", &tls, &hints).await;
    let id = net.identity("Bob");
    let bob_dir = id.dir.clone();
    let with_mailbox = |mut cfg: Config| {
        cfg.hints = Some(dsip_transport::hints::HintsClient::new(vec![hints.clone()], None).unwrap());
        cfg.messaging = Some(MessagingConfig {
            mailbox: mailbox_b.clone(), hints_nodes: vec![hints.clone()], ca: Some(dir.join("cert.pem")), state_dir: dir.join("Bob-messaging"),
            fetch_did_web: false, read_receipts: false,
        });
        cfg
    };
    let bob = App::start(with_mailbox(phone(id))).await.unwrap();
    let bob_did = bob.state().me.identity;
    for (who, a) in [("Alice", &alice), ("Bob", &bob)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob]).await;
    granted(&alice, &bob).await;
    let is = |state: &str| shown(&alice, &bob_did).is_some_and(|p| p.state.as_deref() == Some(state));
    until(&alice, "Bob connected, and not yet woken by anyone", |_| is("available")).await;

    let token = Command::Push { provider: Some("fcm".into()), app: Some(dsip_testkit::push::APP.into()), token: Some("fcm-token-bob".into()), environment: None,
                                message_app: None, message_token: None };
    assert_eq!(bob.command(token).await, Response::Ok);
    until(&alice, "Bob's phone registered, and the app not in front", |_| is("reachable")).await;
    assert_eq!(bob.command(Command::InUse { on: true }).await, Response::Ok);
    until(&alice, "Bob in the app", |_| is("available")).await;
    assert_eq!(bob.command(Command::InUse { on: false }).await, Response::Ok);
    assert_eq!(bob.command(Command::SetPresence { state: Some("offline".into()) }).await, Response::Ok);
    until(&alice, "Bob invisible", |_| is("offline")).await;
    // visible again, and out of the app before the relay may be told (P§8: 5 s between two records): it is told all the same
    assert_eq!(bob.command(Command::InUse { on: true }).await, Response::Ok);
    assert_eq!(bob.command(Command::SetPresence { state: None }).await, Response::Ok);
    assert_eq!(bob.command(Command::InUse { on: false }).await, Response::Ok);
    until(&alice, "Bob visible again, the app not in front", |_| is("reachable")).await;
    assert_eq!(bob.command(Command::SetPresence { state: Some("offline".into()) }).await, Response::Ok);
    until(&alice, "Bob invisible again", |_| is("offline")).await;
    bob.stop().await;

    // a push starts it: still invisible, though he has said nothing since
    let bob = App::start(with_mailbox(phone(dsip_phone::Identity::load(&bob_dir).unwrap()))).await.unwrap();
    assert_eq!(bob.state().presence.mine.as_deref(), Some("offline"));
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(is("offline"), "{:?}", shown(&alice, &bob_did));
    assert_eq!(bob.command(Command::SetPresence { state: None }).await, Response::Ok);
    until(&alice, "Bob automatic again, the app not in front", |_| is("reachable")).await;
    alice.stop().await;
    bob.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// §19.4: a call from an identity this one granted nothing does not ring: it is refused with
/// `policy.first-contact-required`. Once one side accepts the other's introduction each rings the other, the one who
/// accepted too (the app introduces it back). An app that lets anyone call rings for a stranger.
#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_s_call_is_refused_until_one_accepts_the_other() {
    let dir = std::env::temp_dir().join(format!("dsip-app-strangers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let alice = app_with(&net, net.identity("Alice"), &dir, "Alice", mailbox(&dir, "mailbox-a", &tls, &hints).await, &hints, true).await;
    let bob = app_with(&net, net.identity("Bob"), &dir, "Bob", mailbox(&dir, "mailbox-b", &tls, &hints).await, &hints, true).await;
    // Carol lets anyone call
    let carol = app(&net, &dir, "Carol", mailbox(&dir, "mailbox-c", &tls, &hints).await, &hints).await;
    let (alice_did, bob_did, carol_did) = (alice.state().me.identity, bob.state().me.identity, carol.state().me.identity);
    for (who, a) in [("Alice", &alice), ("Bob", &bob), ("Carol", &carol)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob, &carol]).await;

    let call = |r: Response| match r {
        Response::Call { call } => call,
        other => panic!("not a call: {other:?}"),
    };
    let ended = |app: &App, id: u64| match app.state().calls.get(&id).map(|c| c.state.clone()) {
        Some(dsip_app::CallState::Ended { reason }) => Some(reason),
        _ => None,
    };
    let rings = |s: &dsip_app::State| s.calls.values().any(|c| c.state == dsip_app::CallState::Ringing);

    // strangers: refused each way, and nothing rings
    for (from, to, to_did) in [(&alice, &bob, &bob_did), (&bob, &alice, &alice_did)] {
        let c = call(from.command(Command::Call { to: to_did.clone(), video: false }).await);
        until(from, "the stranger's call ends", |_| ended(from, c).is_some()).await;
        assert_eq!(ended(from, c).as_deref(), Some("policy.first-contact-required"));
        let (calls, history) = (to.state().calls, to.state().history);
        assert!(!calls.values().any(|c| c.direction == dsip_app::Direction::Incoming), "a refused stranger is not shown: {calls:?}");
        assert!(!history.iter().any(|c| c.direction == dsip_app::Direction::Incoming), "nor kept in the history: {history:?}");
    }
    // one who lets anyone call rings for a stranger
    let c = call(alice.command(Command::Call { to: carol_did.clone(), video: false }).await);
    until(&carol, "Carol's call rings", rings).await;
    call(alice.command(Command::Hangup { call: Some(c) }).await);
    until(&carol, "Carol's call ends", |s| !rings(s)).await;

    // Alice introduces herself, Bob accepts: she rings him, and he rings her (his app introduced him back)
    granted(&alice, &bob).await;
    until(&bob, "Bob holds Alice's grant", |s| s.messaging.introduced.iter().any(|i| i.to == alice_did && i.accepted)).await;
    for (from, to, to_did) in [(&alice, &bob, &bob_did), (&bob, &alice, &alice_did)] {
        let c = call(from.command(Command::Call { to: to_did.clone(), video: false }).await);
        until(to, "the contact's call rings", rings).await;
        call(from.command(Command::Hangup { call: Some(c) }).await);
        until(to, "the contact's call ends", |s| !rings(s)).await;
    }

    // what admits is the grant: Bob takes back what he shared, and Alice is a stranger to him again
    assert!(matches!(bob.command(Command::RevokeGrants { identity: alice_did.clone() }).await, Response::Revoked { count } if count > 0));
    let c = call(alice.command(Command::Call { to: bob_did.clone(), video: false }).await);
    until(&alice, "the call after the revocation ends", |_| ended(&alice, c).is_some()).await;
    assert_eq!(ended(&alice, c).as_deref(), Some("policy.first-contact-required"));

    for a in [alice, bob, carol] {
        a.stop().await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// §19.4 "Renewing a grant" (spec-gap 213): the app renews the grants it issued before they end, and deposits the
/// renewals at their grantees' mailboxes, so an accepted contact stays one: past the first grant's end its call
/// still rings and its watch goes on, with nothing ended in between. A grant that is not renewed ends, and its
/// grantee is a stranger again.
#[tokio::test(flavor = "multi_thread")]
async fn grants_are_renewed_so_a_contact_stays_one() {
    // RUST_LOG=info shows each renewal and its deposit
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "off".into())).try_init();
    let dir = std::env::temp_dir().join(format!("dsip-app-renewal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    // grants of 14 s, renewed in their last 9, looked over every 2; Carol's are never renewed. A month in seconds
    // renews every few seconds, which a mailbox's limit on grants from one sender (5 an hour) would refuse: these
    // mailboxes take more. (Refused, a renewal waits and is tried again at the next look.)
    let renewing = dsip_app::GrantPolicy { valid_s: 14, renew_s: 9, check_s: 2 };
    let lapsing = dsip_app::GrantPolicy { valid_s: 14, renew_s: 0, check_s: 2 };
    let alice = app_granting(&net, net.identity("Alice"), &dir, "Alice", mailbox_taking(&dir, "mailbox-a", &tls, &hints, Some(1000)).await, &hints, true, renewing).await;
    let bob = app_granting(&net, net.identity("Bob"), &dir, "Bob", mailbox_taking(&dir, "mailbox-b", &tls, &hints, Some(1000)).await, &hints, true, renewing).await;
    let carol = app_granting(&net, net.identity("Carol"), &dir, "Carol", mailbox_taking(&dir, "mailbox-c", &tls, &hints, Some(1000)).await, &hints, true, lapsing).await;
    let (alice_did, bob_did, carol_did) = (alice.state().me.identity, bob.state().me.identity, carol.state().me.identity);
    for (who, a) in [("Alice", &alice), ("Bob", &bob), ("Carol", &carol)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob, &carol]).await;

    let started = std::time::Instant::now();
    granted(&alice, &bob).await;
    until(&bob, "Bob holds Alice's grant", |s| s.messaging.introduced.iter().any(|i| i.to == alice_did && i.accepted)).await;
    granted(&alice, &carol).await;
    until(&carol, "Carol holds Alice's grant", |s| s.messaging.introduced.iter().any(|i| i.to == alice_did && i.accepted)).await;
    let is = |app: &App, who: &str, state: &str| shown(app, who).is_some_and(|p| p.state.as_deref() == Some(state));
    until(&alice, "Bob there", |_| is(&alice, &bob_did, "available")).await;
    until(&bob, "Alice there", |_| is(&bob, &alice_did, "available")).await;

    // well past the end of every first grant (14 s)
    let mut a_changes = alice.subscribe();
    tokio::time::sleep(Duration::from_secs(20).saturating_sub(started.elapsed())).await;

    let call = |r: Response| match r {
        Response::Call { call } => call,
        other => panic!("not a call: {other:?}"),
    };
    let ended = |app: &App, id: u64| match app.state().calls.get(&id).map(|c| c.state.clone()) {
        Some(dsip_app::CallState::Ended { reason }) => Some(reason),
        _ => None,
    };
    let rings = |s: &dsip_app::State| s.calls.values().any(|c| c.state == dsip_app::CallState::Ringing);
    // each renewed the grant it gave the other: each still rings the other
    for (from, to, to_did) in [(&alice, &bob, &bob_did), (&bob, &alice, &alice_did)] {
        let c = call(from.command(Command::Call { to: to_did.clone(), video: false }).await);
        until(to, "the contact's call rings, past the first grant's end", rings).await;
        call(from.command(Command::Hangup { call: Some(c) }).await);
        until(to, "the contact's call ends", |s| !rings(s)).await;
    }
    // and each still follows the other: a state set now is seen
    assert_eq!(bob.command(Command::SetPresence { state: Some("dnd".into()) }).await, Response::Ok);
    until(&alice, "Bob dnd, past the first grant's end", |_| is(&alice, &bob_did, "dnd")).await;
    assert_eq!(alice.command(Command::SetPresence { state: Some("away".into()) }).await, Response::Ok);
    until(&bob, "Alice away, past the first grant's end", |_| is(&bob, &alice_did, "away")).await;
    // a renewal is no new acceptance: Alice was told of none after the first
    while let Ok(change) = a_changes.try_recv() {
        assert!(!matches!(change, Change::Granted { .. }), "a renewal announced as an acceptance: {change:?}");
    }

    // Carol renewed nothing: Alice is a stranger to her again; Alice renewed hers, so Carol still rings Alice
    let c = call(alice.command(Command::Call { to: carol_did.clone(), video: false }).await);
    until(&alice, "the call to Carol ends", |_| ended(&alice, c).is_some()).await;
    assert_eq!(ended(&alice, c).as_deref(), Some("policy.first-contact-required"));
    let c = call(carol.command(Command::Call { to: alice_did.clone(), video: false }).await);
    until(&alice, "Carol's call rings", rings).await;
    call(carol.command(Command::Hangup { call: Some(c) }).await);

    for a in [alice, bob, carol] {
        a.stop().await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}
