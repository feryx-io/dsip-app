//! Two apps, `did:key` identities each with its own mailbox, messaging by command alone: Alice introduces herself to
//! Bob, his app shows the request and he accepts it, her app is told of the grant, she messages him (the direct
//! conversation made on the way), he answers in it, and the thread holds both. No DID documents: each app publishes its
//! hint naming its mailbox on a hints node, and every mailbox is found through those.
#![cfg(target_os = "linux")]

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use dsip_app::{App, Change, Command, Config, MessagingConfig, Response};
use dsip_mailbox::{MailboxConfig, MailboxServer};
use dsip_testkit::Network;

/// A mailbox enrolling identities that bind, on 127.0.0.1 under the shared test certificate.
async fn mailbox(dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str) -> (String, String) {
    let (did, url, _) = mailbox_with(dir, name, tls, hints, false).await;
    (did, url)
}

/// [`mailbox`], reading the documents of `did:web` identities that bind there or are written to.
async fn mailbox_reading_documents(dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str) -> (String, String, MailboxServer) {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tcp.local_addr().unwrap().port();
    let mut cfg = MailboxConfig::new(dir.join(name), format!("https://127.0.0.1:{port}/blobs"));
    cfg.serve_any = Some(4);
    cfg.hints_nodes = vec![hints.to_string()];
    cfg.ca = Some(dir.join("cert.pem"));
    cfg.did_web = documents(dir);
    let server = MailboxServer::open(cfg).unwrap();
    server.spawn_tasks();
    let (did, acceptor, serving) = (server.did().to_string(), tls.clone(), server.clone());
    tokio::spawn(async move { serving.serve_tls(tcp, acceptor).await });
    (did, format!("wss://127.0.0.1:{port}/dsip"), server)
}

/// `did:web` documents, from hosts on this machine under the test certificate.
fn documents(dir: &Path) -> Option<std::sync::Arc<dsip_transport::resolver::WebDocuments>> {
    dsip_transport::resolver::web_documents(true, 60, Some(&dir.join("cert.pem")), dsip_transport::outbound::Addresses::Any).unwrap()
}

/// An HTTPS server on localhost that serves each document at its path. Its port.
async fn serve_documents(tls: &tokio_rustls::TlsAcceptor, docs: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, Value>>>) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tcp.local_addr().unwrap().port();
    let tls = tls.clone();
    tokio::spawn(async move {
        while let Ok((sock, _)) = tcp.accept().await {
            let (tls, docs) = (tls.clone(), docs.clone());
            tokio::spawn(async move {
                let Ok(mut s) = tls.accept(sock).await else { return };
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&buf[..n]).split(' ').nth(1).unwrap_or("").to_string();
                let doc = docs.lock().unwrap().get(&path).cloned();
                let (status, body) = doc.map_or(("404 Not Found", String::new()), |d| ("200 OK", d.to_string()));
                let _ = s.write_all(format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
                let _ = s.shutdown().await;
            });
        }
    });
    port
}

/// [`mailbox`], enrolling only by admission code when `admission` (M§4.1, spec-gap 185); the server issues them.
async fn mailbox_with(dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str, admission: bool) -> (String, String, MailboxServer) {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tcp.local_addr().unwrap().port();
    let mut cfg = MailboxConfig::new(dir.join(name), format!("https://127.0.0.1:{port}/blobs"));
    cfg.serve_any = Some(4);
    cfg.hints_nodes = vec![hints.to_string()];
    cfg.ca = Some(dir.join("cert.pem"));
    cfg.admission = admission;
    let server = MailboxServer::open(cfg).unwrap();
    server.spawn_tasks();
    let did = server.did().to_string();
    let (acceptor, serving) = (tls.clone(), server.clone());
    tokio::spawn(async move { serving.serve_tls(tcp, acceptor).await });
    (did, format!("wss://127.0.0.1:{port}/dsip"), server)
}

/// A mailbox that is a waker (W§4.4) with hints nodes: it keeps hint schedules (W§4.5).
async fn mailbox_keeping_schedules(dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str) -> (String, String) {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tcp.local_addr().unwrap().port();
    let mut cfg = MailboxConfig::new(dir.join(name), format!("https://127.0.0.1:{port}/blobs"));
    cfg.serve_any = Some(4);
    cfg.hints_nodes = vec![hints.to_string()];
    cfg.ca = Some(dir.join("cert.pem"));
    let client = dsip_transport::wake::WakeClient::new(std::sync::Arc::new(dsip_core::did::StaticResolver::default()));
    cfg.wake = Some(dsip_transport::waker::WakeConfig { client, gateways: None, store: Some(dir.join(name).join("wake-registrations.json")) });
    let server = MailboxServer::open(cfg).unwrap();
    server.spawn_tasks();
    let did = server.did().to_string();
    let acceptor = tls.clone();
    tokio::spawn(async move { server.serve_tls(tcp, acceptor).await });
    (did, format!("wss://127.0.0.1:{port}/dsip"))
}

async fn app(net: &Network, dir: &Path, name: &str, mailbox: (String, String), hints: &str) -> App {
    let mut cfg = Config::new(net.identity(name), net.url());
    cfg.dialer = Some(net.dialer());
    cfg.audio = None;
    cfg.messaging = Some(MessagingConfig {
        mailbox,
        hints_nodes: vec![hints.into()],
        ca: Some(dir.join("cert.pem")),
        state_dir: dir.join(format!("{name}-messaging")),
        fetch_did_web: false,
        read_receipts: name == "Bob", // he tells others what he has read; nobody else does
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
    .unwrap_or_else(|_| panic!("{what}: {:#?}", app.state().messaging));
}

/// The next change `pick` takes, among `rx`'s.
async fn next<T>(rx: &mut tokio::sync::broadcast::Receiver<Change>, what: &str, pick: impl Fn(&Change) -> Option<T>) -> T {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Ok(c) = rx.recv().await {
                if let Some(t) = pick(&c) {
                    return t;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what} never came"))
}

/// `mailbox` serves `did`: what is left for it is held from then on.
async fn served(mailbox: &MailboxServer, did: &str) {
    tokio::time::timeout(Duration::from_secs(20), async {
        while !mailbox.admin("enrolments", &[], false).await.to_string().contains(&format!("\"{did}\"")) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the mailbox never served {did}"));
}

/// Each of `apps` once its hint (with its mailbox) is on the hints node and verifies there: an introduction finds the
/// other's mailbox through it. A fixed wait raced the publishing (seen in CI).
async fn hints_published(hints: &str, apps: &[&App]) {
    let docs = &dsip_core::did::StaticResolver::default();
    let client = dsip_transport::hints::HintsClient::new(vec![hints.to_string()], None).expect("a hints client");
    for app in apps {
        let did = app.state().me.identity;
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let now = dsip_transport::now_s();
                if client.lookup(&did, docs, now).await.is_some() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{did}'s hint never reached the hints node"));
    }
}

/// How a PNG of 65,536 by 65,536 begins.
const WIDE: [u8; 24] = *b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\x01\0\0\0\x01\0\0";
/// How a JPEG begins, up to its frame header: 64 by 64.
const JPEG: [u8; 17] = [0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 17, 8, 0, 64, 0, 64];

/// Settings kept from DSIP 1.0 name the mailbox by its `did:key`, which no 2.0 mailbox has: the app takes the DID the
/// mailbox at that address proves, binds, and says which it is (the app's screen saves it). A mailbox named by a 2.0
/// DID that is not the one at its address is refused as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_mailbox_named_by_its_1_0_did_is_bound_by_the_did_it_has_now() {
    let dir = std::env::temp_dir().join(format!("dsip-app-messages-upgrade-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let (did, url) = mailbox(&dir, "mailbox-a", &tls, &hints).await;
    let (other, _) = mailbox(&dir, "mailbox-b", &tls, &hints).await;

    let alice = app(&net, &dir, "Alice", ("did:key:z6MkmDofjNWY2jwMsssxw3pkEUgHQqEQEX3ZPAm3eM7ghLKk".into(), url.clone()), &hints).await;
    until(&alice, "Alice bound to the mailbox", |s| s.messaging.connected).await;
    assert_eq!(alice.state().messaging.mailbox.as_deref(), Some(did.as_str()));
    hints_published(&hints, &[&alice]).await;

    // a 2.0 DID that is another mailbox's: not this one's, and not replaced
    let bob = app(&net, &dir, "Bob", (other.clone(), url), &hints).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!bob.state().messaging.connected);
    assert_eq!(bob.state().messaging.mailbox.as_deref(), Some(other.as_str()));
}

/// A setting that takes a restart (a server changed, strangers let through) stops the app and starts it at once from
/// the same folders: the start finds them free, whatever the one stopped was doing.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_stopped_starts_again_at_once() {
    let dir = std::env::temp_dir().join(format!("dsip-app-messages-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let mb = mailbox(&dir, "mailbox-a", &tls, &hints).await;
    let id_dir = net.identity("Alice").dir;
    let start = || {
        let id = dsip_phone::Identity::load(&id_dir).expect("the identity made");
        let mut cfg = Config::new(id, net.url());
        cfg.dialer = Some(net.dialer());
        cfg.audio = None;
        cfg.messaging = Some(MessagingConfig { mailbox: mb.clone(), hints_nodes: vec![hints.clone()], ca: Some(dir.join("cert.pem")),
                                               state_dir: dir.join("Alice-messaging"), fetch_did_web: false, read_receipts: false });
        App::start(cfg)
    };
    let mut alice = start().await.expect("the app starts");
    for round in 0..5 {
        if round % 2 == 0 {
            until(&alice, "Alice bound to the mailbox", |s| s.messaging.connected).await;
        }
        alice.stop().await;
        alice = start().await.unwrap_or_else(|e| panic!("start {round} after a stop: {e}"));
    }
    until(&alice, "Alice bound to the mailbox", |s| s.messaging.connected).await;
}

/// §7.2, M§4.2: Bob's name is a domain's (`did:web`). Alice finds his mailbox in the document
/// his domain serves, introduces herself, and they message each other. She is a `did:dsip`, found by her hint.
#[tokio::test(flavor = "multi_thread")]
async fn somebody_whose_name_is_a_domain_is_messaged_by_the_mailbox_in_its_document() {
    let dir = std::env::temp_dir().join(format!("dsip-app-messages-web-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::with(dsip_relay::RelayConfig { did_web: documents(&dir), ..Default::default() });
    let docs = std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
    let port = serve_documents(&tls, docs.clone()).await;
    let (box_a, box_b) = (mailbox_reading_documents(&dir, "mailbox-a", &tls, &hints).await, mailbox_reading_documents(&dir, "mailbox-b", &tls, &hints).await);
    let (box_a, box_b, bobs_mailbox) = ((box_a.0, box_a.1), (box_b.0, box_b.1), box_b.2);
    let (did_c, url_c, _) = mailbox_reading_documents(&dir, "mailbox-c", &tls, &hints).await;
    let box_c = (did_c, url_c);

    let bob_did = format!("did:web:localhost%3A{port}:users:bob");
    let bobs = net.identity("Bob").dir;
    let plan = dsip_app::web::prepare(&bobs, &bob_did, net.url(), Some((&box_b.0, &box_b.1))).unwrap();
    docs.lock().unwrap().insert("/users/bob/did.json".into(), plan.document.clone());
    dsip_app::web::move_to(&bobs, &plan).unwrap();
    let start = |id: dsip_phone::Identity, mailbox: (String, String), hints_nodes: Vec<String>, name: &str| {
        let mut cfg = Config::new(id, net.url());
        cfg.dialer = Some(net.dialer());
        cfg.audio = None;
        cfg.messaging = Some(MessagingConfig { mailbox, hints_nodes, ca: Some(dir.join("cert.pem")), state_dir: dir.join(format!("{name}-messaging")),
                                               fetch_did_web: true, read_receipts: false });
        App::start(cfg)
    };
    let alice = start(net.identity("Alice"), box_a, vec![hints.clone()], "Alice").await.expect("Alice's app starts");
    let bob = start(dsip_phone::Identity::load(&bobs).unwrap(), box_b, vec![hints.clone()], "Bob").await.expect("Bob's app starts");
    let alice_did = alice.state().me.identity;
    assert_eq!(bob.state().me.identity, bob_did);
    for (who, a) in [("Alice", &alice), ("Bob", &bob)] {
        until(a, &format!("{who} bound to the mailbox"), |s| s.messaging.connected).await;
    }
    // before his mailbox has him it takes an introduction and holds it for nobody
    served(&bobs_mailbox, &bob_did).await;
    let mut known = dsip_core::did::StaticResolver::default();
    known.insert(serde_json::from_value(plan.document.clone()).unwrap());
    hints_published(&hints, &[&alice]).await;
    let (mut a_changes, mut b_changes) = (alice.subscribe(), bob.subscribe());

    assert_eq!(alice.command(Command::Introduce { to: bob_did.clone(), purpose: "hello".into(), name: Some("Bob".into()) }).await, Response::Ok);
    until(&bob, "Bob sees the request", |s| s.messaging.requests.iter().any(|q| q.from == alice_did)).await;
    let id = bob.state().messaging.requests[0].id.clone();
    assert_eq!(bob.command(Command::AcceptRequest { id }).await, Response::Ok);
    next(&mut a_changes, "Bob's grant", |c| matches!(c, Change::Granted { by } if *by == bob_did).then_some(())).await;
    let r = alice.command(Command::Message { to: bob_did.clone(), text: "found you".into() }).await;
    assert!(matches!(r, Response::Conversation { .. }), "{r:?}");
    let text = |c: &Change| match c {
        Change::Message { message } if !message.mine => message.text.clone().map(|t| (message.from.clone(), t)),
        _ => None,
    };
    assert_eq!(next(&mut b_changes, "Bob gets the message", text).await, (alice_did.clone(), "found you".into()));
    let r = bob.command(Command::Message { to: alice_did, text: "hi Alice".into() }).await;
    assert!(matches!(r, Response::Conversation { .. }), "{r:?}");
    assert_eq!(next(&mut a_changes, "Alice gets the answer", text).await, (bob_did.clone(), "hi Alice".into()));

    // M§13.2: that he takes voicemail is said in his document, and he leaves no hint: his document says it all (§8.1)
    let r = alice.command(Command::VoicemailOffer { to: bob_did.clone(), reason: "user.declined".into() }).await;
    assert_eq!(r, Response::Voicemail { offer: true, max_duration_s: Some(180) });
    let nodes = dsip_transport::hints::HintsClient::new(vec![hints.clone()], None).unwrap();
    assert!(nodes.lookup(&bob_did, &known, dsip_transport::now_s()).await.is_none(), "a hint for an identity with a document");

    // Carol has never heard of Bob: Alice's group brings them together, and Carol's app reads his document by itself
    let carol = start(net.identity("Carol"), box_c, vec![hints.clone()], "Carol").await.expect("Carol's app starts");
    let carol_did = carol.state().me.identity;
    until(&carol, "Carol bound to the mailbox", |s| s.messaging.connected).await;
    hints_published(&hints, &[&carol]).await;
    let mut c_changes = carol.subscribe();
    assert_eq!(alice.command(Command::Introduce { to: carol_did.clone(), purpose: "hello".into(), name: Some("Carol".into()) }).await, Response::Ok);
    until(&carol, "Carol sees the request", |s| !s.messaging.requests.is_empty()).await;
    let id = carol.state().messaging.requests[0].id.clone();
    assert_eq!(carol.command(Command::AcceptRequest { id }).await, Response::Ok);
    next(&mut a_changes, "Carol's grant", |c| matches!(c, Change::Granted { by } if *by == carol_did).then_some(())).await;
    let r = alice.command(Command::CreateGroup { members: vec![bob_did.clone(), carol_did.clone()] }).await;
    let Response::Conversation { conversation } = r else { panic!("{r:?}") };
    for (who, a) in [("Bob", &bob), ("Carol", &carol)] {
        until(a, &format!("{who} is in the group"), |s| s.messaging.conversations.iter().any(|c| c.group == conversation)).await;
    }
    let r = bob.command(Command::Message { to: conversation, text: "hi all".into() }).await;
    assert!(matches!(r, Response::Conversation { .. } | Response::Ok), "{r:?}");
    assert_eq!(next(&mut c_changes, "Carol reads Bob", text).await, (bob_did, "hi all".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn introduced_granted_messaged_and_answered_through_mailboxes_found_by_hints() {
    let dir = std::env::temp_dir().join(format!("dsip-app-messages-{}", std::process::id()));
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
    let mut b_changes = bob.subscribe();

    // first contact: Alice asks, Bob's app shows it, he grants
    let r = alice.command(Command::Introduce { to: bob_did.clone(), purpose: "hello from Alice".into(), name: Some("Bob".into()) }).await;
    assert_eq!(r, Response::Ok);
    // her app lists it as sent, not yet accepted
    let sent = &alice.state().messaging.introduced;
    assert_eq!((sent.len(), sent[0].to.as_str(), sent[0].purpose.as_str(), sent[0].accepted), (1, bob_did.as_str(), "hello from Alice", false));
    until(&bob, "Bob sees the request", |s| s.messaging.requests.iter().any(|q| q.from == alice_did)).await;
    let request = bob.state().messaging.requests[0].clone();
    assert_eq!((request.name.as_deref(), request.purpose.as_deref()), (Some("Alice"), Some("hello from Alice")), "what she said, opened");
    assert_eq!(request.card, None, "her card stays with her: sharing is off until turned on (§19.4)");
    assert_eq!(bob.command(Command::AcceptRequest { id: request.id }).await, Response::Ok);
    assert!(bob.state().messaging.requests.is_empty(), "answered, the request is gone");
    assert_eq!(bob.state().names.get(&alice_did).map(String::as_str), Some("Alice"), "Bob has her as a contact, by the name she gave");
    let by = next(&mut a_changes, "Alice's grant", |c| match c {
        Change::Granted { by } => Some(by.clone()),
        _ => None,
    })
    .await;
    assert_eq!(by, bob_did);
    assert!(alice.state().messaging.introduced[0].accepted, "her introduction, accepted");
    assert!(alice.state().cards.is_empty() && bob.state().cards.is_empty(), "no card either way");
    assert_eq!(alice.state().names.get(&bob_did).map(String::as_str), Some("Bob"), "Alice has him as a contact, by the name she gave him");
    assert_eq!(alice.command(Command::ForgetIntroduction { to: bob_did.clone() }).await, Response::Ok);
    assert!(alice.state().messaging.introduced.is_empty());

    // Alice messages Bob: the direct conversation is made on the way
    let Response::Conversation { conversation } = alice.command(Command::Message { to: bob_did.clone(), text: "found you".into() }).await else {
        panic!("not sent")
    };
    let m = next(&mut b_changes, "Bob gets the message", |c| match c {
        Change::Message { message } if !message.mine => Some(message.clone()),
        _ => None,
    })
    .await;
    assert_eq!((m.from.as_str(), m.text.as_deref(), m.conversation.as_str()), (alice_did.as_str(), Some("found you"), conversation.as_str()));
    assert_eq!(m.status, None, "how far it got is the sender's to know");
    // M§9.2: Alice is told when Bob's device has it (his receipt, M§10.2), and her thread says so from then on
    next(&mut a_changes, "Alice's message, delivered", |c| match c {
        Change::MessageStatus { conversation: x, statuses } if *x == conversation && statuses.get(&m.id).map(String::as_str) == Some("delivered") => Some(()),
        _ => None,
    })
    .await;
    until(&bob, "Bob's conversation", |s| s.messaging.conversations.iter().any(|c| c.group == conversation && c.peer.as_deref() == Some(&alice_did))).await;
    // M§10.3: he reads it, and she is told, since he lets others know
    until(&bob, "unread", |s| s.messaging.conversations[0].unread == 1).await;
    assert_eq!(bob.command(Command::Read { conversation: conversation.clone(), through: None }).await, Response::Ok);
    assert_eq!(bob.state().messaging.conversations[0].unread, 0);
    let ago = dsip_transport::now_s() - bob.state().messaging.conversations[0].last_at.expect("it has a message");
    assert!((0..60).contains(&ago), "the latest message is from {ago} s ago");
    next(&mut a_changes, "Alice's message, read", |c| match c {
        Change::MessageStatus { conversation: x, statuses } if *x == conversation && statuses.get(&m.id).map(String::as_str) == Some("read") => Some(()),
        _ => None,
    })
    .await;

    // and answers in it
    let r = bob.command(Command::Message { to: alice_did.clone(), text: "hi Alice".into() }).await;
    assert_eq!(r, Response::Conversation { conversation: conversation.clone() }, "the same conversation, by its peer");
    let m = next(&mut a_changes, "Alice gets the answer", |c| match c {
        Change::Message { message } if !message.mine => Some(message.clone()),
        _ => None,
    })
    .await;
    assert_eq!(m.text.as_deref(), Some("hi Alice"));

    let thread = |app: &App, conversation: &str| {
        let (app, conversation) = (app.clone(), conversation.to_string());
        async move {
            let Response::Thread { messages } = app.command(Command::Thread { conversation }).await else { panic!("no thread") };
            messages
        }
    };
    let messages = thread(&alice, &conversation).await;
    let texts: Vec<_> = messages.iter().map(|m| (m.mine, m.text.clone().unwrap_or_default())).collect();
    assert_eq!(texts, vec![(true, "found you".to_string()), (false, "hi Alice".to_string())]);
    assert_eq!((messages[0].status.as_deref(), messages[1].status.as_deref()), (Some("read"), None));
    // M§10.5: she reads his answer and he is not told, since she does not let others know
    assert_eq!(alice.state().messaging.conversations[0].unread, 1);
    let r = alice.command(Command::Read { conversation: conversation.clone(), through: Some(messages[1].id.clone()) }).await;
    assert_eq!(r, Response::Ok);
    assert_eq!(alice.state().messaging.conversations[0].unread, 0);

    // a contact (M§8.2): an identity and the name Alice has for it, for Bob to introduce himself to
    let carol = "did:dsip:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    assert_eq!(alice.command(Command::SetName { identity: carol.into(), name: Some("Carol Jones".into()) }).await, Response::Ok);
    let r = alice.command(Command::ShareContact { to: bob_did.clone(), identity: carol.into(), name: None }).await;
    assert_eq!(r, Response::Conversation { conversation: conversation.clone() });
    let m = next(&mut b_changes, "Bob gets the contact", |c| match c {
        Change::Message { message } if !message.mine && message.kind == "contact" => Some(message.clone()),
        _ => None,
    })
    .await;
    assert_eq!((m.contact.as_deref(), m.name.as_deref()), (Some(carol), Some("Carol Jones")), "the name Alice gave it");
    assert!(!bob.state().names.contains_key(carol), "shown, not added: Bob is no contact of Carol's by this");
    let r = alice.command(Command::ShareContact { to: bob_did.clone(), identity: "Carol".into(), name: None }).await;
    assert!(matches!(r, Response::Error { .. }), "not an identity: {r:?}");
    for a in [&alice, &bob] {
        assert_eq!(a.command(Command::DeleteMessage { conversation: conversation.clone(), id: m.id.clone() }).await, Response::Ok);
    }

    // the contact went after she read: her reading had time to reach him, and did not
    let his: Vec<_> = thread(&bob, &conversation).await.into_iter().filter(|m| m.mine).map(|m| m.status).collect();
    assert_eq!(his, [Some("delivered".to_string())]);

    // a file: sealed, uploaded to Alice's mailbox, sent; Bob's app fetches it, decrypts it and says where it is
    let file = dir.join("plan.pdf");
    let body: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&file, &body).unwrap();
    let r = alice.command(Command::SendFile { to: bob_did.clone(), path: file.to_string_lossy().into(), name: None }).await;
    assert_eq!(r, Response::Conversation { conversation: conversation.clone() });
    let m = next(&mut b_changes, "Bob gets the file", |c| match c {
        Change::Message { message } if !message.mine && message.kind == "file" => Some(message.clone()),
        _ => None,
    })
    .await;
    assert_eq!((m.name.as_deref(), m.content_type.as_deref()), (Some("plan.pdf"), Some("application/pdf")));
    let path = next(&mut b_changes, "Bob's copy", |c| match c {
        Change::MessageFile { id, path, .. } if *id == m.id => Some(path.clone()),
        _ => None,
    })
    .await;
    assert!(path.ends_with("-plan.pdf"), "{path}");
    assert_eq!(std::fs::read(&path).unwrap(), body, "the same bytes, decrypted");
    let shown = thread(&bob, &conversation).await.into_iter().find(|x| x.id == m.id).unwrap();
    assert_eq!(shown.path.as_deref(), Some(path.as_str()), "the thread knows where it is");
    let mine = thread(&alice, &conversation).await.into_iter().find(|x| x.id == m.id).unwrap();
    assert!(mine.mine && mine.path.is_some(), "the sender keeps a copy too");
    alice.command(Command::DeleteMessage { conversation: conversation.clone(), id: m.id.clone() }).await;
    bob.command(Command::DeleteMessage { conversation: conversation.clone(), id: m.id.clone() }).await;
    for kept in [mine.path.as_deref().unwrap(), &path] {
        assert!(!std::path::Path::new(kept).exists(), "a message deleted takes its file with it: {kept}");
    }
    assert!(file.exists(), "the file she sent it from is hers");
    let messages = thread(&alice, &conversation).await;

    // Alice deletes his message on her device; his thread still has it
    let r = alice.command(Command::DeleteMessage { conversation: conversation.clone(), id: messages[1].id.clone() }).await;
    assert_eq!(r, Response::Ok);
    assert_eq!(thread(&alice, &conversation).await.len(), 1);
    assert_eq!(thread(&bob, &conversation).await.len(), 2);
    assert!(matches!(alice.command(Command::DeleteMessage { conversation: conversation.clone(), id: messages[1].id.clone() }).await,
                     Response::Error { .. }), "gone already");

    // and the conversation: no longer listed, until Bob writes in it again
    assert_eq!(alice.command(Command::DeleteConversation { conversation: conversation.clone() }).await, Response::Ok);
    assert!(thread(&alice, &conversation).await.is_empty());
    assert!(!alice.state().messaging.conversations.iter().any(|c| c.group == conversation));
    assert_eq!(bob.command(Command::Message { to: alice_did.clone(), text: "still there?".into() }).await,
               Response::Conversation { conversation: conversation.clone() });
    until(&alice, "the conversation listed again", |s| s.messaging.conversations.iter().any(|c| c.group == conversation)).await;
    let texts: Vec<_> = thread(&alice, &conversation).await.into_iter().filter_map(|m| m.text).collect();
    assert_eq!(texts, ["still there?"], "only what came after");
    alice.stop().await;
    bob.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mailbox that enrols only by admission code: the app says it needs one, refuses a wrong one without enrolling,
/// enrols with the code the operator issued, and then messages as on any mailbox (M§4.1, spec-gap 185).
#[tokio::test(flavor = "multi_thread")]
async fn a_mailbox_enrolling_by_code_asks_for_it_then_serves() {
    let dir = std::env::temp_dir().join(format!("dsip-app-admission-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let (did, url, server) = mailbox_with(&dir, "mailbox-a", &tls, &hints, true).await;
    let alice = app(&net, &dir, "Alice", (did, url), &hints).await;
    let bob = app(&net, &dir, "Bob", mailbox(&dir, "mailbox-b", &tls, &hints).await, &hints).await;
    let (alice_did, bob_did) = (alice.state().me.identity, bob.state().me.identity);

    until(&alice, "Alice asked for a code", |s| s.messaging.admission.as_deref() == Some("required")).await;
    assert!(matches!(alice.command(Command::Admit { code: "  ".into() }).await, Response::Error { .. }), "no code");
    assert!(matches!(alice.command(Command::Admit { code: "not-a-code".into() }).await, Response::Error { .. }));
    assert_eq!(alice.state().messaging.admission.as_deref(), Some("refused"));
    let enrolled = |v: Value| v["enrolled"].as_array().map(Vec::len).unwrap_or(0);
    assert_eq!(enrolled(server.admin("enrolments", &[], false).await), 0, "nobody enrolled");

    let code = server.admin("admission-new", &[("spec", "1")], true).await["code"].as_str().unwrap().to_string();
    assert_eq!(alice.command(Command::Admit { code: format!(" {code}\n") }).await, Response::Ok, "pasted, with spaces");
    assert_eq!(alice.state().messaging.admission, None);
    assert_eq!(enrolled(server.admin("enrolments", &[], false).await), 1, "Alice, by the code");
    until(&bob, "Bob bound", |s| s.messaging.connected).await;
    hints_published(&hints, &[&alice, &bob]).await;

    // Bob, on an open mailbox, reaches Alice on hers; she grants and he is told
    let mut b_changes = bob.subscribe();
    let r = bob.command(Command::Introduce { to: alice_did.clone(), purpose: "hello from Bob".into(), name: Some("Alice".into()) }).await;
    assert_eq!(r, Response::Ok);
    until(&alice, "Alice sees the request", |s| s.messaging.requests.iter().any(|q| q.from == bob_did)).await;
    let request = alice.state().messaging.requests[0].clone();
    assert_eq!(alice.command(Command::AcceptRequest { id: request.id }).await, Response::Ok);
    let by = next(&mut b_changes, "Bob's grant", |c| match c {
        Change::Granted { by } => Some(by.clone()),
        _ => None,
    })
    .await;
    assert_eq!(by, alice_did);
    alice.stop().await;
    bob.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// §19.4 (`profile-card/1.0`): each side's card goes only by its own standing choice, sealed, to the other, which
/// said in its hint (Bob) or on its introduction (Alice) that it takes cards.
#[tokio::test(flavor = "multi_thread")]
async fn profile_cards_go_with_the_introduction_and_the_grant_when_shared() {
    let dir = std::env::temp_dir().join(format!("dsip-app-cards-e2e-{}", std::process::id()));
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

    // a picture is a JPEG or a PNG of at most 4,096 bytes
    let file = |name: &str, bytes: &[u8]| {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    };
    let mut jpeg = JPEG.to_vec();
    jpeg.resize(4_096, 7);
    let mut large = jpeg.clone();
    large.push(7);
    for (bad, why) in [(file("large.jpg", &large), "at most 4096"), (file("a.gif", b"GIF89a..."), "JPEG or a PNG"), (file("wide.png", &WIDE), "1024")] {
        let Response::Error { message } = alice.command(Command::SetPicture { path: Some(bad) }).await else { panic!("taken") };
        assert!(message.contains(why), "{message}");
    }
    assert_eq!(alice.command(Command::SetPicture { path: Some(file("alice.jpg", &jpeg)) }).await, Response::Ok);
    let mine = alice.state().profile;
    assert_eq!(std::fs::read(mine.picture.as_deref().expect("her picture")).unwrap(), jpeg);
    assert!(!mine.with_introductions && !mine.with_grants, "nothing is shared until she says so");
    assert_eq!(alice.command(Command::ShareProfile { introductions: Some(true), grants: None }).await, Response::Ok);
    assert_eq!(bob.command(Command::ShareProfile { introductions: None, grants: Some(true) }).await, Response::Ok);
    assert!(alice.state().profile.with_introductions && !alice.state().profile.with_grants);

    // Alice asks: Bob's hint says he takes cards, his mailbox takes the larger introduction, so hers rides sealed
    let mut a_changes = alice.subscribe();
    let r = alice.command(Command::Introduce { to: bob_did.clone(), purpose: "hello from Alice".into(), name: None }).await;
    assert_eq!(r, Response::Ok);
    until(&bob, "Bob sees the request", |s| s.messaging.requests.iter().any(|q| q.from == alice_did)).await;
    let request = bob.state().messaging.requests[0].clone();
    assert_eq!(request.purpose.as_deref(), Some("hello from Alice"));
    let card = request.card.clone().expect("her card, with the request");
    assert_eq!(card.name.as_deref(), Some("Alice"));
    assert_eq!(std::fs::read(card.picture.as_deref().expect("her picture")).unwrap(), jpeg);
    assert!(bob.state().cards.is_empty(), "an introduction's card is shown with the request only");

    // Bob accepts: her card stays with the contact, and his goes on the grant
    assert_eq!(bob.command(Command::AcceptRequest { id: request.id }).await, Response::Ok);
    assert_eq!(bob.state().cards.get(&alice_did), Some(&card));
    next(&mut a_changes, "Alice's grant", |c| matches!(c, Change::Granted { by } if *by == bob_did).then_some(())).await;
    until(&alice, "Alice has Bob's card", |s| s.cards.contains_key(&bob_did)).await;
    assert_eq!(alice.state().cards[&bob_did], dsip_app::Card { name: Some("Bob".into()), picture: None }, "his name; he has no picture");
    assert_eq!(std::fs::read(bob.state().cards[&alice_did].picture.as_deref().unwrap()).unwrap(), jpeg, "her picture is still kept");

    // a picture taken away is gone; the cards received are kept in the identity's folder
    assert_eq!(alice.command(Command::SetPicture { path: None }).await, Response::Ok);
    assert_eq!(alice.state().profile.picture, None);
    let bobs = Path::new(card.picture.as_deref().unwrap()).parent().and_then(Path::parent).expect("his identity's folder").to_path_buf();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(bobs.join(dsip_app::profile::CARDS_FILE)).unwrap()).unwrap();
    assert_eq!(saved[&alice_did]["card"]["display_name"], "Alice");

    // Bob withdraws his grant. Alice is sent nothing of it: following him ends by policy while the grant still ran,
    // and his card, which that grant carried, is shown no more (§19.4 "Keeping it", spec-gap 190). Hers came on her
    // introduction, no grant of his: Bob keeps it with the contact.
    assert_eq!(bob.command(Command::SetPresence { state: Some("available".into()) }).await, Response::Ok);
    until(&alice, "Alice follows Bob, admitted by his grant", |s| s.presence.following.iter().any(|p| p.identity == bob_did && p.state.is_some())).await;
    assert_eq!(bob.command(Command::RevokeGrants { identity: alice_did.clone() }).await, Response::Revoked { count: 1 });
    until(&alice, "Bob's card is gone", |s| !s.cards.contains_key(&bob_did)).await;
    assert!(bob.state().cards.contains_key(&alice_did));

    // Alice asks again. Bob introduced himself back when he accepted her, which made her requests ones his app
    // accepts by itself; withdrawing ended that: this one waits for him, and nothing is shared with her meanwhile.
    assert!(!bob.state().messaging.introduced.iter().any(|i| i.to == alice_did), "the introduction back is forgotten");
    let r = alice.command(Command::Introduce { to: bob_did.clone(), purpose: "let me back in".into(), name: None }).await;
    assert_eq!(r, Response::Ok);
    until(&bob, "Bob sees her second request", |s| s.messaging.requests.iter().any(|q| q.purpose.as_deref() == Some("let me back in"))).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let s = bob.state();
    assert!(s.messaging.requests.iter().any(|q| q.from == alice_did), "the request is still his to answer");
    assert!(!s.presence.sharing.contains(&alice_did), "and no grant went to her by itself");
    let _ = std::fs::remove_dir_all(&dir);
}

/// §19.4 "A changed card" (spec-gap 192): a picture set after two identities are contacts reaches the other, on a
/// grant that follows the one each issued and revokes nothing. Nobody is told of an acceptance again, and each goes
/// on following the other's presence.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_card_goes_in_the_conversation_past_what_a_mailbox_takes_from_a_stranger() {
    let dir = std::env::temp_dir().join(format!("dsip-app-cards-conversation-{}", std::process::id()));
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

    // contacts who have written to each other: there is a direct conversation
    let r = alice.command(Command::Introduce { to: bob_did.clone(), purpose: "hello from Alice".into(), name: None }).await;
    assert_eq!(r, Response::Ok);
    until(&bob, "Bob sees the request", |s| s.messaging.requests.iter().any(|q| q.from == alice_did)).await;
    let id = bob.state().messaging.requests[0].id.clone();
    assert_eq!(bob.command(Command::AcceptRequest { id }).await, Response::Ok);
    until(&alice, "Alice holds Bob's grant", |s| s.messaging.introduced.iter().any(|i| i.to == bob_did && i.accepted)).await;
    until(&bob, "Bob holds Alice's grant", |s| s.messaging.introduced.iter().any(|i| i.to == alice_did && i.accepted)).await;
    let r = alice.command(Command::Message { to: bob_did.clone(), text: "hi Bob".into() }).await;
    assert!(matches!(r, Response::Conversation { .. }), "{r:?}");
    until(&bob, "Bob is in the conversation", |s| s.messaging.conversations.iter().any(|c| c.peer.as_deref() == Some(alice_did.as_str()))).await;
    assert_eq!(bob.command(Command::SetPresence { state: Some("available".into()) }).await, Response::Ok);
    until(&alice, "Alice follows Bob", |s| s.presence.following.iter().any(|p| p.identity == bob_did && p.state.is_some())).await;

    let file = |name: &str, fill: u8| {
        let mut jpeg = JPEG.to_vec();
        jpeg.resize(2_000, fill);
        let p = dir.join(name);
        std::fs::write(&p, &jpeg).unwrap();
        (p.to_string_lossy().into_owned(), jpeg)
    };
    let picture_of = |s: &dsip_app::State, who: &str| s.cards.get(who).and_then(|c| c.picture.as_deref()).and_then(|p| std::fs::read(p).ok());
    let mut a_changes = alice.subscribe();
    assert_eq!(bob.command(Command::ShareProfile { introductions: None, grants: Some(true) }).await, Response::Ok);

    // seven pictures one after another: a mailbox takes five grants an hour from one sender, and these are no grants
    for n in 1..=7u8 {
        let (path, bytes) = file(&format!("bob-{n}.jpg"), n);
        assert_eq!(bob.command(Command::SetPicture { path: Some(path) }).await, Response::Ok);
        until(&alice, &format!("Alice has Bob's picture {n}"), |s| picture_of(s, &bob_did).as_ref() == Some(&bytes)).await;
    }
    assert_eq!(alice.state().cards[&bob_did].name.as_deref(), Some("Bob"));
    // and none takes it away
    assert_eq!(bob.command(Command::SetPicture { path: None }).await, Response::Ok);
    until(&alice, "Bob's picture is gone at Alice's", |s| s.cards.get(&bob_did).is_some_and(|c| c.picture.is_none())).await;

    // a card is no message and accepts nothing; Alice still follows Bob
    while let Ok(c) = a_changes.try_recv() {
        assert!(!matches!(c, Change::Granted { .. } | Change::Message { .. }), "Alice was told of {c:?}");
    }
    let thread = alice.command(Command::Thread { conversation: alice.state().messaging.conversations[0].group.clone() }).await;
    assert!(matches!(&thread, Response::Thread { messages, .. } if messages.len() == 1), "only the message is in the thread: {thread:?}");
    assert_eq!(bob.command(Command::SetPresence { state: Some("busy".into()) }).await, Response::Ok);
    until(&alice, "Alice sees Bob busy", |s| s.presence.following.iter().any(|p| p.identity == bob_did && p.state.as_deref() == Some("busy"))).await;
    alice.stop().await;
    bob.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_card_reaches_those_already_contacts() {
    let dir = std::env::temp_dir().join(format!("dsip-app-cards-changed-{}", std::process::id()));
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

    // contacts, neither with a picture and neither sharing a card: Bob accepts Alice, and she him in turn
    let r = alice.command(Command::Introduce { to: bob_did.clone(), purpose: "hello from Alice".into(), name: None }).await;
    assert_eq!(r, Response::Ok);
    until(&bob, "Bob sees the request", |s| s.messaging.requests.iter().any(|q| q.from == alice_did)).await;
    let id = bob.state().messaging.requests[0].id.clone();
    assert_eq!(bob.command(Command::AcceptRequest { id }).await, Response::Ok);
    until(&alice, "Alice holds Bob's grant", |s| s.messaging.introduced.iter().any(|i| i.to == bob_did && i.accepted)).await;
    until(&bob, "Bob holds Alice's grant", |s| s.messaging.introduced.iter().any(|i| i.to == alice_did && i.accepted)).await;
    assert!(alice.state().cards.is_empty() && bob.state().cards.is_empty(), "no card went: neither shares one");
    assert_eq!(bob.command(Command::SetPresence { state: Some("available".into()) }).await, Response::Ok);
    until(&alice, "Alice follows Bob", |s| s.presence.following.iter().any(|p| p.identity == bob_did && p.state.is_some())).await;

    let file = |name: &str, fill: u8| {
        let mut jpeg = JPEG.to_vec();
        jpeg.resize(2_000, fill);
        let p = dir.join(name);
        std::fs::write(&p, &jpeg).unwrap();
        (p.to_string_lossy().into_owned(), jpeg)
    };
    let picture_of = |s: &dsip_app::State, who: &str| s.cards.get(who).and_then(|c| c.picture.as_deref()).and_then(|p| std::fs::read(p).ok());
    // Bob clears his sent introductions: Alice is his contact all the same, and what she sends later accepts nothing
    assert_eq!(bob.command(Command::ForgetIntroduction { to: alice_did.clone() }).await, Response::Ok);
    assert!(bob.state().messaging.introduced.is_empty());
    let (mut a_changes, mut b_changes) = (alice.subscribe(), bob.subscribe());

    // Bob sets a picture while he shares nothing: it stays with him. Sharing turned on sends it.
    let (path, bobs) = file("bob.jpg", 1);
    assert_eq!(bob.command(Command::SetPicture { path: Some(path) }).await, Response::Ok);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(alice.state().cards.is_empty(), "a card leaves only by its user's standing choice");
    assert_eq!(bob.command(Command::ShareProfile { introductions: None, grants: Some(true) }).await, Response::Ok);
    until(&alice, "Alice has Bob's picture", |s| picture_of(s, &bob_did).as_ref() == Some(&bobs)).await;
    assert_eq!(alice.state().cards[&bob_did].name.as_deref(), Some("Bob"));

    // Alice shares first and sets her picture after: the change sends it
    assert_eq!(alice.command(Command::ShareProfile { introductions: None, grants: Some(true) }).await, Response::Ok);
    let (path, alices) = file("alice.jpg", 2);
    assert_eq!(alice.command(Command::SetPicture { path: Some(path) }).await, Response::Ok);
    until(&bob, "Bob has Alice's picture", |s| picture_of(s, &alice_did).as_ref() == Some(&alices)).await;

    // another picture replaces it, and none takes it away
    let (path, newer) = file("bob-2.jpg", 3);
    assert_eq!(bob.command(Command::SetPicture { path: Some(path) }).await, Response::Ok);
    until(&alice, "Alice has Bob's new picture", |s| picture_of(s, &bob_did).as_ref() == Some(&newer)).await;
    assert_eq!(alice.command(Command::SetPicture { path: None }).await, Response::Ok);
    until(&bob, "Alice's picture is gone at Bob's", |s| s.cards.get(&alice_did).is_some_and(|c| c.picture.is_none())).await;
    assert_eq!(bob.state().cards[&alice_did].name.as_deref(), Some("Alice"));

    // nothing was revoked: Alice still follows Bob and sees what he says next, and his card is still shown
    assert_eq!(bob.command(Command::SetPresence { state: Some("busy".into()) }).await, Response::Ok);
    until(&alice, "Alice sees Bob busy", |s| s.presence.following.iter().any(|p| p.identity == bob_did && p.state.as_deref() == Some("busy"))).await;
    assert!(alice.state().cards.contains_key(&bob_did), "his card was not dropped");
    // and no one was told of an acceptance again
    for (who, changes) in [("Alice", &mut a_changes), ("Bob", &mut b_changes)] {
        while let Ok(c) = changes.try_recv() {
            assert!(!matches!(c, Change::Granted { .. }), "{who} was told of a grant again");
        }
    }
    alice.stop().await;
    bob.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// Found on real devices: a phone asleep for more than an hour had no hint, so no message found its mailbox and
/// nothing woke it. The app leaves the hints of the coming week with a mailbox that keeps them (W§4.5, spec-gap 196).
#[tokio::test(flavor = "multi_thread")]
async fn the_hints_of_the_coming_week_are_left_with_a_mailbox_that_keeps_them() {
    let dir = std::env::temp_dir().join(format!("dsip-app-schedule-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let the_box = mailbox_keeping_schedules(&dir, "mailbox", &tls, &hints).await;
    let alice = app(&net, &dir, "alice", the_box, &hints).await;
    until(&alice, "Alice's mailbox bound", |s| s.messaging.connected).await;

    // the mailbox took the schedule: the app notes when, and what it said, so that it is not sent again for a day
    let note = dir.join("alice-messaging").join("hint-schedule.json");
    // 252 hints signed, sent and stored: twelve to nineteen seconds in a debug build on GitHub's machines
    tokio::time::timeout(Duration::from_secs(60), async {
        while !note.exists() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the schedule was left with the mailbox");
    // and the mailbox holds it: 252 hints, a week of them
    let held: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("mailbox").join("hint-schedules.json")).unwrap()).unwrap();
    let of_alice = held["schedules"].as_object().unwrap().values().next().unwrap().as_array().unwrap();
    assert_eq!(of_alice.len(), 252, "a week, two thirds of an hour apart");
    let (first, last) = (of_alice[0]["issued_at"].as_i64().unwrap(), of_alice[251]["issued_at"].as_i64().unwrap());
    assert_eq!(last - first, 251 * 2400);
    drop(alice);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two accounts of one install, each at its own mailbox, write to each other and to somebody else: each has its own
/// requests, contacts and conversations, and stopping one leaves the other receiving.
#[tokio::test(flavor = "multi_thread")]
async fn two_accounts_of_one_install_message_apart() {
    use dsip_app::accounts::{Accounts, Label};
    let dir = std::env::temp_dir().join(format!("dsip-app-messages-accounts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let cfg = |name: &str, mailbox: (String, String)| {
        let mut cfg = Config::new(net.identity(name), net.url());
        cfg.dialer = Some(net.dialer());
        cfg.audio = None;
        cfg.messaging = Some(MessagingConfig { mailbox, hints_nodes: vec![hints.clone()], ca: Some(dir.join("cert.pem")),
                                               state_dir: dir.join(format!("{name}-messaging")), fetch_did_web: false, read_receipts: false });
        cfg
    };
    let (home, work) = (cfg("Home", mailbox(&dir, "mailbox-h", &tls, &hints).await), cfg("Work", mailbox(&dir, "mailbox-w", &tls, &hints).await));
    let devices = dsip_app::Devices::open(None, None, &(None, None)).expect("no devices are needed");
    let label = |id: &str| Label { id: id.into(), ..Default::default() };
    let all = Accounts::start(devices, vec![(label("home"), Ok(home)), (label("work"), Ok(work))]).await;
    assert!(all.failed().is_empty(), "{:?}", all.failed());
    let (home, work) = (all.get("home").unwrap().clone(), all.get("work").unwrap().clone());
    let carol = App::start(cfg("Carol", mailbox(&dir, "mailbox-c", &tls, &hints).await)).await.expect("Carol's app starts");
    for a in [&home, &work, &carol] {
        until(a, "bound to the mailbox", |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&home, &work, &carol]).await;
    let did = |a: &App| a.state().me.identity;
    let text = |c: &Change| match c {
        Change::Message { message } if !message.mine => message.text.clone().map(|t| (message.from.clone(), t)),
        _ => None,
    };

    // each of the two others asks one account only, and only that one is asked
    for (from, to) in [(&home, &work), (&carol, &work)] {
        let mut granted = from.subscribe();
        assert_eq!(from.command(Command::Introduce { to: did(to), purpose: "hello".into(), name: None }).await, Response::Ok);
        let who = did(from);
        until(to, "the request", |s| s.messaging.requests.iter().any(|q| q.from == who)).await;
        // (work, having accepted home, introduces itself back)
        let (at_home, theirs) = (home.state().messaging.requests, did(&carol));
        assert!(!at_home.iter().any(|q| q.from == theirs), "a request to work showed at home: {at_home:#?}");
        let id = to.state().messaging.requests.iter().find(|q| q.from == who).unwrap().id.clone();
        assert_eq!(to.command(Command::AcceptRequest { id }).await, Response::Ok);
        let by_whom = did(to);
        next(&mut granted, "the grant", |c| matches!(c, Change::Granted { by } if *by == by_whom).then_some(())).await;
    }

    until(&home, "work's introduction back is answered, not left as a request", |s| s.messaging.requests.is_empty()).await;
    let (mut h, mut w) = (home.subscribe(), work.subscribe());
    let r = home.command(Command::Message { to: did(&work), text: "from home".into() }).await;
    assert!(matches!(r, Response::Conversation { .. }), "{r:?}");
    assert_eq!(next(&mut w, "work gets it", text).await, (did(&home), "from home".into()));
    let r = work.command(Command::Message { to: did(&home), text: "from work".into() }).await;
    assert!(matches!(r, Response::Conversation { .. }), "{r:?}");
    assert_eq!(next(&mut h, "home gets the answer", text).await, (did(&work), "from work".into()));

    // home stopped: work still receives, and what Carol writes to work is work's alone
    home.stop().await;
    let r = carol.command(Command::Message { to: did(&work), text: "for work".into() }).await;
    assert!(matches!(r, Response::Conversation { .. }), "{r:?}");
    assert_eq!(next(&mut w, "work gets Carol's", text).await, (did(&carol), "for work".into()));
    assert_eq!((home.state().messaging.conversations.len(), work.state().messaging.conversations.len()), (1, 2));
    all.stop().await;
    carol.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// What was shared with somebody is withdrawn at the mailbox too (M§5.7 `revoked_grants`): they start no conversation by
/// it any more, and somebody else still does.
#[tokio::test(flavor = "multi_thread")]
async fn somebody_whose_permission_is_withdrawn_starts_no_conversation() {
    let dir = std::env::temp_dir().join(format!("dsip-app-withdrawn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let alice = app(&net, &dir, "Alice", mailbox(&dir, "mailbox-a", &tls, &hints).await, &hints).await;
    let bob = app(&net, &dir, "Bob", mailbox(&dir, "mailbox-b", &tls, &hints).await, &hints).await;
    let carol = app(&net, &dir, "Carol", mailbox(&dir, "mailbox-c", &tls, &hints).await, &hints).await;
    for a in [&alice, &bob, &carol] {
        until(a, "bound to the mailbox", |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob, &carol]).await;
    let (alice_did, bob_did) = (alice.state().me.identity, bob.state().me.identity);
    for who in [&alice, &carol] {
        let mut changes = who.subscribe();
        let me = who.state().me.identity;
        assert_eq!(who.command(Command::Introduce { to: bob_did.clone(), purpose: "hello".into(), name: None }).await, Response::Ok);
        until(&bob, "the request", |s| s.messaging.requests.iter().any(|q| q.from == me)).await;
        let id = bob.state().messaging.requests.iter().find(|q| q.from == me).unwrap().id.clone();
        assert_eq!(bob.command(Command::AcceptRequest { id }).await, Response::Ok);
        next(&mut changes, "the grant", |c| matches!(c, Change::Granted { .. }).then_some(())).await;
    }

    let r = bob.command(Command::RevokeGrants { identity: alice_did.clone() }).await;
    assert!(matches!(r, Response::Revoked { count } if count > 0), "{r:?}");
    tokio::time::sleep(Duration::from_secs(4)).await; // the messenger says it on its next tick, each second
    let r = alice.command(Command::Message { to: bob_did.clone(), text: "still there?".into() }).await;
    assert!(!matches!(r, Response::Conversation { .. }), "she still starts a conversation: {r:?}");
    let r = carol.command(Command::Message { to: bob_did.clone(), text: "hi Bob".into() }).await;
    assert!(matches!(r, Response::Conversation { .. }), "{r:?}");
    assert!(!bob.state().messaging.conversations.iter().any(|c| c.peer.as_deref() == Some(&alice_did)));
    let _ = std::fs::remove_dir_all(&dir);
}
