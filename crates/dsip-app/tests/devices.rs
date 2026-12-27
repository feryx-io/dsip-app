//! Two devices of one identity through their life: the second joins by the pairing codes, is brought into the personal
//! group and the conversations the first is in, and reads and writes there; then it is removed, and hears nothing more.
//! The device's key agreement key is not the identity's any longer, and a third device joins with the new one.
#![cfg(target_os = "linux")]

use std::path::Path;
use std::time::Duration;

use dsip_app::{App, Change, Command, Config, MessagingConfig, Response, State};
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

struct Place<'a> {
    net: &'a Network,
    dir: &'a Path,
    hints: String,
}

impl Place<'_> {
    async fn app(&self, id: dsip_phone::Identity, state: &str, mailbox: &(String, String)) -> App {
        let mut cfg = Config::new(id, self.net.url());
        cfg.dialer = Some(self.net.dialer());
        cfg.audio = None;
        cfg.messaging = Some(MessagingConfig {
            mailbox: mailbox.clone(),
            hints_nodes: vec![self.hints.clone()],
            ca: Some(self.dir.join("cert.pem")),
            state_dir: self.dir.join(state),
            fetch_did_web: false,
            read_receipts: false,
        });
        App::start(cfg).await.expect("the app starts")
    }
}

async fn until(app: &App, what: &str, want: impl Fn(&State) -> bool) {
    tokio::time::timeout(Duration::from_secs(40), async {
        while !want(&app.state()) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}: {:#?}", app.state().messaging));
}

/// Whether `app` has `text` in one of its conversations.
async fn reads(app: &App, text: &str) -> bool {
    for c in app.state().messaging.conversations {
        if let Response::Thread { messages } = app.command(Command::Thread { conversation: c.group }).await {
            if messages.iter().any(|m| serde_json::to_string(m).unwrap().contains(text)) {
                return true;
            }
        }
    }
    false
}

async fn until_reads(app: &App, text: &str) {
    tokio::time::timeout(Duration::from_secs(40), async {
        while !reads(app, text).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{text:?} never came: {:#?}", app.state().messaging));
}

async fn say(app: &App, to: &str, text: &str) {
    let r = app.command(Command::Message { to: to.into(), text: text.into() }).await;
    assert!(!matches!(r, Response::Error { .. }), "{text}: {r:?}");
}

/// The device named `name` joins the identity in `first` by the codes, as a person carries them.
fn pair(first: &Path, dir: &Path, name: &str) -> dsip_phone::Identity {
    let _ = std::fs::remove_dir_all(dir);
    let (join, _) = dsip_app::pairing::start(dir, name).unwrap();
    let (join, _) = dsip_app::pairing::look(&dsip_app::pairing::full_join(dir, &join).unwrap()).unwrap();
    let (welcome, _) = dsip_app::pairing::welcome(first, &join).unwrap();
    dsip_app::pairing::finish(dir, &welcome).unwrap();
    dsip_app::keys::load_identity(dir).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_is_added_to_every_conversation_and_removed_from_all_of_them() {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).with_test_writer().try_init();
    let dir = std::env::temp_dir().join(format!("dsip-app-devices-life-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (cert, key) = dsip_transport::tls::ensure_self_signed(&dir, &["127.0.0.1".into(), "localhost".into()]).unwrap();
    let tls = dsip_transport::tls::acceptor(&cert, &key).unwrap();
    let hints = dsip_testkit::hints_node().await;
    let net = Network::new();
    let (ann_box, bob_box) = (mailbox(&dir, "ann-box", &tls, &hints).await, mailbox(&dir, "bob-box", &tls, &hints).await);
    let at = Place { net: &net, dir: &dir, hints };

    let ann = net.identity("Ann");
    let (ann_did, ann_dir) = (ann.meta.identity.clone(), ann.dir.clone());
    let first_key = |d: &Path| dsip_app::keys::load_identity(d).unwrap().key_agreement.unwrap();
    let desk = at.app(ann, "desk", &ann_box).await;
    let bob_id = net.identity("Bob");
    let bob_did = bob_id.meta.identity.clone();
    let bob = at.app(bob_id, "bob", &bob_box).await;
    assert!(desk.state().me.holds_key && desk.state().devices.is_empty());
    until(&desk, "Ann's mailbox", |s| s.messaging.connected).await;
    until(&bob, "Bob's mailbox", |s| s.messaging.connected).await;

    // Ann and Bob talk before there is a second device
    let mut told = bob.subscribe();
    // his hint, which names his mailbox, is published once he is bound
    tokio::time::timeout(Duration::from_secs(20), async {
        while matches!(desk.command(Command::Introduce { to: bob_did.clone(), purpose: "hello".into(), name: None }).await, Response::Error { .. }) {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    })
    .await
    .expect("introduced");
    until(&bob, "the request", |s| !s.messaging.requests.is_empty()).await;
    let request = bob.state().messaging.requests[0].id.clone();
    let mut granted = desk.subscribe();
    assert!(!matches!(bob.command(Command::AcceptRequest { id: request }).await, Response::Error { .. }));
    tokio::time::timeout(Duration::from_secs(20), async { while !matches!(granted.recv().await, Ok(Change::Granted { .. })) {} }).await.expect("granted");
    while told.try_recv().is_ok() {}
    say(&desk, &bob_did, "from the desk").await;
    until_reads(&bob, "from the desk").await;

    // her phone joins: known by its name at once, in the conversation once it has started
    let phone_dir = dir.join("phone-id");
    let phone_id = pair(&ann_dir, &phone_dir, "Ann's phone");
    let phone_did = phone_id.device.did();
    assert_eq!(desk.command(Command::DeviceAdded).await, Response::Ok);
    let shown = desk.state().devices;
    assert_eq!((shown.len(), shown[0].name.as_deref(), shown[0].device.as_str()), (1, Some("Ann's phone"), phone_did.as_str()));
    let phone = at.app(phone_id, "phone", &ann_box).await;
    assert!(!phone.state().me.holds_key);
    until(&phone, "the conversation on the phone", |s| s.messaging.conversations.len() == 1).await;
    assert_eq!(desk.state().messaging.conversations.len(), 1, "the personal group is not shown as a conversation");

    // all three read what each writes
    say(&bob, &ann_did, "to both of Ann's").await;
    until_reads(&desk, "to both of Ann's").await;
    until_reads(&phone, "to both of Ann's").await;
    say(&phone, &bob_did, "from the phone").await;
    until_reads(&bob, "from the phone").await;
    until_reads(&desk, "from the phone").await;

    // the phone is lost
    assert!(matches!(phone.command(Command::RemoveDevice { device: desk.state().me.device, reason: "lost".into() }).await, Response::Error { .. }),
            "a device without the identity key removes none");
    let before = first_key(&ann_dir);
    assert_eq!(desk.command(Command::RemoveDevice { device: phone_did.clone(), reason: "lost".into() }).await, Response::Ok);
    assert!(desk.state().devices.is_empty());
    let gone = |s: &State| s.messaging.conversations.is_empty() || !s.messaging.connected;
    until(&phone, "the phone is out", gone).await;
    until(&phone, "and says so", |s| s.messaging.device_removed).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    say(&bob, &ann_did, "for the desk alone").await;
    until_reads(&desk, "for the desk alone").await;
    say(&desk, &bob_did, "still here").await;
    until_reads(&bob, "still here").await;
    assert!(!reads(&phone, "for the desk alone").await && !reads(&phone, "still here").await);
    let after = first_key(&ann_dir);
    assert!(after.secret != before.secret && after.withheld.contains_key(&phone_did), "a key the phone does not have");
    assert!(matches!(desk.command(Command::RemoveDevice { device: phone_did, reason: "lost".into() }).await, Response::Error { .. }), "once");

    // the desk starts again, and another device joins with the new key
    drop(phone);
    let tablet_dir = dir.join("tablet-id");
    let tablet_id = pair(&ann_dir, &tablet_dir, "tablet");
    assert_eq!(first_key(&tablet_dir).secret, after.secret);
    desk.command(Command::DeviceAdded).await;
    let tablet = at.app(tablet_id, "tablet", &ann_box).await;
    until(&tablet, "the conversation on the tablet", |s| s.messaging.conversations.len() == 1).await;
    say(&bob, &ann_did, "to the desk and the tablet").await;
    until_reads(&tablet, "to the desk and the tablet").await;
    let _ = std::fs::remove_dir_all(dir);
}
