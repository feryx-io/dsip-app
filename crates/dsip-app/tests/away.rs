//! Coming back to a mailbox that gave up one's place (M§4.1: idle for its retention time, or by its operator): the app
//! has a place again by itself, and the conversations it was in go on, both ways and with nothing said twice.
#![cfg(target_os = "linux")]

use std::path::Path;
use std::time::Duration;

use dsip_app::{App, Change, Command, Config, MessagingConfig, Response, State};
use dsip_mailbox::{MailboxConfig, MailboxServer};
use dsip_testkit::Network;

/// A mailbox anyone may have a place at, its identity and its address.
async fn mailbox(dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str) -> (MailboxServer, (String, String)) {
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tcp.local_addr().unwrap().port();
    let mut cfg = MailboxConfig::new(dir.join(name), format!("https://127.0.0.1:{port}/blobs"));
    cfg.serve_any = Some(4);
    cfg.hints_nodes = vec![hints.to_string()];
    cfg.ca = Some(dir.join("cert.pem"));
    let server = MailboxServer::open(cfg).unwrap();
    server.spawn_tasks();
    let did = server.did().to_string();
    let (serving, acceptor) = (server.clone(), tls.clone());
    tokio::spawn(async move { serving.serve_tls(tcp, acceptor).await });
    (server, (did, format!("wss://127.0.0.1:{port}/dsip")))
}

async fn app(net: &Network, dir: &Path, name: &str, tls: &tokio_rustls::TlsAcceptor, hints: &str) -> (App, MailboxServer) {
    let (server, at) = mailbox(dir, &format!("mailbox-{name}"), tls, hints).await;
    let mut cfg = Config::new(net.identity(name), net.url());
    cfg.dialer = Some(net.dialer());
    cfg.audio = None;
    cfg.messaging = Some(MessagingConfig {
        mailbox: at,
        hints_nodes: vec![hints.into()],
        ca: Some(dir.join("cert.pem")),
        state_dir: dir.join(format!("{name}-messaging")),
        fetch_did_web: false,
        read_receipts: false,
    });
    (App::start(cfg).await.expect("the app starts"), server)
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

async fn say(from: &App, to: &str, text: &str) -> String {
    match from.command(Command::Message { to: to.into(), text: text.into() }).await {
        Response::Conversation { conversation } => conversation,
        other => panic!("not sent: {other:?}"),
    }
}

async fn thread(app: &App, conversation: &str) -> Vec<String> {
    let Response::Thread { messages } = app.command(Command::Thread { conversation: conversation.into() }).await else { panic!("no thread") };
    messages.into_iter().filter_map(|m| m.text).collect()
}

/// Wait until `app` has exactly `texts` in `conversation`, in any order.
async fn has(app: &App, who: &str, conversation: &str, texts: &[&str]) {
    let mut want: Vec<_> = texts.iter().map(|t| t.to_string()).collect();
    want.sort();
    let mut got = vec![];
    for _ in 0..600 {
        got = thread(app, conversation).await;
        got.sort();
        if got == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{who} has {got:?}, not {want:?}");
}

/// Alice began a conversation with Bob, so that her mailbox is its hub. One of them loses the place at their mailbox.
async fn comes_back(creator: bool) {
    let dir = std::env::temp_dir().join(format!("dsip-app-away-{creator}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let (net, hints) = (Network::new(), dsip_testkit::hints_node().await);
    let (alice, at_alice) = app(&net, &dir, "Alice", &tls, &hints).await;
    let (bob, at_bob) = app(&net, &dir, "Bob", &tls, &hints).await;
    for a in [&alice, &bob] {
        until(a, "bound to the mailbox", |s| s.messaging.connected).await;
    }
    hints_published(&hints, &[&alice, &bob]).await;
    let (a, b) = (alice.state().me.identity, bob.state().me.identity);
    granted(&alice, &bob).await;
    until(&bob, "the grant back", |s| s.messaging.introduced.iter().any(|i| i.to == a && i.accepted)).await;
    let chat = say(&alice, &b, "before").await;
    has(&bob, "Bob", &chat, &["before"]).await;
    assert_eq!(say(&bob, &a, "before too").await, chat);
    has(&alice, "Alice", &chat, &["before", "before too"]).await;

    let (back, server, who) = if creator { (&alice, &at_alice, &a) } else { (&bob, &at_bob, &b) };
    server.admin("release", &[("identity", who)], true).await;
    // the mailbox closes the connection; the app connects again by itself, and has a new place by that
    until(back, "the connection closed", |s| !s.messaging.connected).await;
    until(back, "bound again", |s| s.messaging.connected).await;

    assert_eq!(say(&alice, &b, "from Alice").await, chat, "the same conversation goes on");
    assert_eq!(say(&bob, &a, "from Bob").await, chat, "the same conversation goes on");
    let all = ["before", "before too", "from Alice", "from Bob"];
    has(&bob, "Bob", &chat, &all).await;
    has(&alice, "Alice", &chat, &all).await;
    alice.stop().await;
    bob.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_whose_place_ended_goes_on_with_a_conversation_somebody_else_began() {
    comes_back(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_whose_place_ended_goes_on_with_a_conversation_they_began() {
    comes_back(true).await;
}
