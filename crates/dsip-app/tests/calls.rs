//! Two apps on one in-process relay (`dsip-testkit`), each with the tone host for its devices: Alice calls Bob, Bob's
//! app rings, Bob answers by command, each side's tone reaches the other's speaker through Opus and the call's
//! WebRTC leg, and the hang-up ends both. The control socket drives the same app.

use std::time::Duration;

use dsip_app::{App, CallState, Change, Command, Config, Direction, HostKind, Response};
use dsip_testkit::Network;

async fn app(net: &Network, name: &str) -> App {
    let mut cfg = Config::new(net.identity(name), net.url());
    cfg.dialer = Some(net.dialer());
    cfg.audio = Some(HostKind::Tone);
    App::start(cfg).await.expect("the app starts")
}

/// Wait until `app`'s state satisfies `want`.
async fn until(app: &App, what: &str, want: impl Fn(&dsip_app::State) -> bool) {
    tokio::time::timeout(Duration::from_secs(15), async {
        while !want(&app.state()) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}: {:#?}", app.state().calls));
}

fn call_of(r: Response) -> u64 {
    match r {
        Response::Call { call } => call,
        other => panic!("not a call: {other:?}"),
    }
}

/// Each of `apps` once its hint is on the hints node and verifies there: a call finds the
/// other's relay through it. A fixed wait raced the publishing (seen in CI).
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
async fn a_call_rings_is_answered_carries_sound_both_ways_and_hangs_up() {
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    let mut bob_changes = bob.subscribe();
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);

    // Bob's app rings: the call is added, incoming, from Alice
    let added = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(Change::CallAdded { call }) = bob_changes.recv().await {
                return call;
            }
        }
    })
    .await
    .expect("Bob's app was told of the call");
    assert_eq!((added.direction, added.peer.as_str()), (Direction::Incoming, alice.state().me.identity.as_str()));
    until(&bob, "Bob's call rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    until(&alice, "Alice hears it ring", |s| s.calls[&id].state == CallState::Ringing).await;

    // answered by command, the one ringing (no id given)
    call_of(bob.command(Command::Answer { call: None }).await);
    let answered = |s: &dsip_app::State| s.calls.values().any(|c| matches!(c.state, CallState::Answered { .. }));
    until(&alice, "answered at Alice", answered).await;
    until(&bob, "answered at Bob", answered).await;

    // each side's tone reaches the other's speaker: counted from the answer, as Alice's played the ringback before it
    // (after the answer the speaker plays only what arrives)
    for (who, a) in [("Alice", &alice), ("Bob", &bob)] {
        let before = a.tone_heard().unwrap().0;
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let (frames, peak) = a.tone_heard().unwrap();
                if frames > before + 25 && peak > 0.05 {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{who} heard nothing: {:?}", a.tone_heard()));
        until(a, "media flag", |s| s.calls.values().any(|c| c.media)).await;
        // the call's sound counted at every stage, the microphone to the speaker
        until(a, "sound counted", |s| {
            s.calls.values().any(|c| {
                c.sound.as_ref().is_some_and(|n| {
                    n.mic > 0 && n.sent > 0 && n.heard > 0 && n.decoded > 0 && n.played > 0 && n.mic_error.is_none() && n.speaker_error.is_none() && n.stalled.is_none()
                })
            })
        })
        .await;
    }
    // the caller's counts kept the ringback it played before the answer
    assert!(alice.state().calls[&id].sound.as_ref().is_some_and(|n| n.ringback > 0), "{:?}", alice.state().calls[&id].sound);

    // mute shows in the state
    call_of(alice.command(Command::Mute { call: Some(id) }).await);
    assert!(alice.state().calls[&id].muted);

    // Alice hangs up; both end
    call_of(alice.command(Command::Hangup { call: None }).await);
    until(&alice, "ended at Alice", |s| s.calls[&id].state.ended()).await;
    until(&bob, "ended at Bob", |s| s.calls.values().all(|c| c.state.ended())).await;
    assert!(matches!(alice.command(Command::Hangup { call: None }).await, Response::Error { .. }), "nothing left to hang up");
}

/// Between the waiting tone's peak level and the ringback's, on the tone host's scale.
const QUIET: f32 = 100.0;

#[tokio::test(flavor = "multi_thread")]
async fn the_caller_hears_ringback_while_it_rings_and_not_after() {
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&alice, "ringing at Bob", |s| s.calls[&id].state == CallState::Ringing).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let (frames, peak) = alice.tone_heard().unwrap();
    assert!(frames >= 10 && peak > QUIET, "Alice's speaker plays the ringback: {frames} frames, peak {peak}");
    // the callee's speaker rings: its own chime, nothing of the caller's before the answer
    let (frames, peak) = bob.tone_heard().unwrap();
    assert!(frames >= 10 && peak > 0.05, "Bob's speaker rings: {frames} frames, peak {peak}");

    call_of(bob.command(Command::Decline { call: None }).await);
    until(&alice, "declined at Alice", |s| s.calls[&id].state.ended()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let stopped = (alice.tone_heard().unwrap().0, bob.tone_heard().unwrap().0);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(alice.tone_heard().unwrap().0, stopped.0, "the ringback stops with the call");
    assert_eq!(bob.tone_heard().unwrap().0, stopped.1, "the ring stops with the call");
}

/// A phone asleep or out of reach says nothing: the caller is told that the call still waits, hears a quiet tone that is
/// not the ringback, and the call goes on for longer than the 15 s an invite waits by default (§12.9).
#[tokio::test(flavor = "multi_thread")]
async fn a_call_nothing_answers_to_says_that_it_waits_and_goes_on() {
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    alice.hold_key_records(net.key_records());
    let to = bob.state().me.identity;
    bob.command(Command::Quit).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let id = call_of(alice.command(Command::Call { to, video: false }).await);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let c = alice.state().calls[&id].clone();
    assert!(c.state == CallState::Calling && !c.waiting, "{c:?}");
    assert_eq!(alice.tone_heard().unwrap().0, 0, "nothing heard yet");
    until(&alice, "waiting at Alice", |s| s.calls[&id].waiting).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let (frames, peak) = alice.tone_heard().unwrap();
    assert!(frames >= 10 && peak > 1.0 && peak < QUIET, "a quiet tone: {frames} frames, peak {peak}");
    tokio::time::sleep(Duration::from_secs(13)).await;
    let c = alice.state().calls[&id].clone();
    assert!(c.state == CallState::Calling && c.waiting, "past 15 s: {c:?}");
    assert!(c.sound.is_none(), "the waiting tone is no ringback, and counts as none");

    alice.command(Command::Hangup { call: None }).await;
    until(&alice, "ended at Alice", |s| s.calls[&id].state.ended()).await;
    assert!(!alice.state().calls[&id].waiting);
    let stopped = alice.tone_heard().unwrap().0;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(alice.tone_heard().unwrap().0, stopped, "the tone stops with the call");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_whose_system_rings_does_not_ring_here() {
    let net = Network::new();
    let alice = app(&net, "Alice").await;
    let mut cfg = Config::new(net.identity("Bob"), net.url());
    cfg.dialer = Some(net.dialer());
    cfg.audio = Some(HostKind::Tone);
    cfg.ring = false;
    let bob = App::start(cfg).await.expect("the app starts");
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&alice, "ringing at Bob", |s| s.calls[&id].state == CallState::Ringing).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(bob.tone_heard().unwrap().0, 0, "nothing at the callee's speaker: its system rings");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_ring_turned_off_goes_quiet_at_once_and_stays_so_until_turned_on() {
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&alice, "ringing at Bob", |s| s.calls[&id].state == CallState::Ringing).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(bob.tone_heard().unwrap().0 > 0, "Bob's speaker rings");
    // turned off while it rings: quiet from then on, the call still ringing
    assert!(matches!(bob.command(Command::Ring { on: false }).await, Response::Ok));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let stopped = bob.tone_heard().unwrap().0;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(bob.tone_heard().unwrap().0, stopped, "the ring stopped when it was turned off");
    assert!(bob.state().calls.values().any(|c| c.state == CallState::Ringing), "the call rings on, unheard");
    call_of(alice.command(Command::Hangup { call: None }).await);
    until(&bob, "ended at Bob", |s| s.calls.values().all(|c| c.state.ended())).await;
    until(&alice, "ended at Alice", |s| s.calls.values().all(|c| c.state.ended())).await;

    // the next call does not ring
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&alice, "ringing at Bob again", |s| s.calls[&id].state == CallState::Ringing).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(bob.tone_heard().unwrap().0, stopped, "no ring while it is off");
    call_of(alice.command(Command::Hangup { call: None }).await);
    until(&bob, "ended at Bob again", |s| s.calls.values().all(|c| c.state.ended())).await;
    until(&alice, "ended at Alice again", |s| s.calls.values().all(|c| c.state.ended())).await;

    // turned on: the one after it does
    assert!(matches!(bob.command(Command::Ring { on: true }).await, Response::Ok));
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&alice, "ringing at Bob once more", |s| s.calls[&id].state == CallState::Ringing).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(bob.tone_heard().unwrap().0 > stopped, "it rings again once turned on");
    // muted: no sound either, ring or beep, whatever the ring is set to; the call shows
    assert!(matches!(bob.command(Command::Quiet { on: true }).await, Response::Ok));
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let muted = bob.tone_heard().unwrap().0;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(bob.tone_heard().unwrap().0, muted, "a muted account's call makes no sound");
    assert!(bob.state().calls.values().any(|c| c.state == CallState::Ringing), "it rings on, unheard");
    assert_eq!(serde_json::to_string(&Command::Ring { on: false }).unwrap(), r#"{"command":"ring","on":false}"#);
    // the network is back, said to an app whose connections are up: nothing to do, and it says so
    assert!(matches!(bob.command(Command::Reconnect).await, Response::Ok));
    assert_eq!(serde_json::to_string(&Command::Reconnect).unwrap(), r#"{"command":"reconnect"}"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declined_call_ends_at_the_caller() {
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&bob, "Bob's call rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(bob.command(Command::Decline { call: None }).await);
    until(&alice, "declined at Alice", |s| s.calls[&id].state.ended()).await;
    let CallState::Ended { reason } = &alice.state().calls[&id].state else { unreachable!() };
    assert!(reason.starts_with("user."), "{reason}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ended_calls_are_kept_in_the_history_across_restarts_until_deleted() {
    let net = Network::new();
    let (alice_id, bob) = (net.identity("Alice"), app(&net, "Bob").await);
    let dir = alice_id.dir.clone();
    let start = |identity| {
        let mut cfg = Config::new(identity, net.url());
        cfg.dialer = Some(net.dialer());
        cfg.audio = Some(HostKind::Tone);
        App::start(cfg)
    };
    let alice = start(alice_id).await.unwrap();
    let bob_did = bob.state().me.identity;
    for _ in 0..2 {
        alice.hold_key_records(net.key_records()); // as an introduction would have given them
        let id = call_of(alice.command(Command::Call { to: bob_did.clone(), video: false }).await);
        until(&bob, "Bob's call rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
        call_of(bob.command(Command::Decline { call: None }).await);
        until(&alice, "declined at Alice", |s| s.calls[&id].state.ended()).await;
    }
    until(&alice, "two calls in Alice's history", |s| s.history.len() == 2).await;
    until(&bob, "two calls in Bob's history", |s| s.history.len() == 2).await;
    let h = alice.state().history;
    assert!(h.iter().all(|c| c.peer == bob_did && c.direction == Direction::Outgoing && !c.answered && c.reason.starts_with("user.")), "{h:?}");
    assert!(bob.state().history.iter().all(|c| c.direction == Direction::Incoming && c.peer_name.as_deref() == Some("Alice")));
    assert_ne!(h[0].session, h[1].session);

    // one that was answered keeps how long it was up, at both ends
    let id = call_of(alice.command(Command::Call { to: bob_did.clone(), video: false }).await);
    until(&bob, "Bob's call rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(bob.command(Command::Answer { call: None }).await);
    until(&alice, "answered at Alice", |s| matches!(s.calls[&id].state, CallState::Answered { .. })).await;
    tokio::time::sleep(Duration::from_millis(2200)).await;
    call_of(alice.command(Command::Hangup { call: None }).await);
    for (who, a) in [("Alice", &alice), ("Bob", &bob)] {
        until(a, "three calls in the history", |s| s.history.len() == 3).await;
        let last = a.state().history[2].clone();
        assert!(last.answered && matches!(last.duration_s, Some(2..=4)), "{who}: {last:?}");
    }
    assert_eq!(alice.command(Command::ForgetCall { session: alice.state().history[2].session.clone() }).await, Response::Ok);

    // one deleted; the other is there after a restart; then none
    assert_eq!(alice.command(Command::ForgetCall { session: h[0].session.clone() }).await, Response::Ok);
    assert!(matches!(alice.command(Command::ForgetCall { session: h[0].session.clone() }).await, Response::Error { .. }));
    alice.stop().await;
    let alice = start(dsip_phone::Identity::load(&dir).unwrap()).await.unwrap();
    assert_eq!(alice.state().history, h[1..]);
    assert_eq!(alice.command(Command::ClearHistory).await, Response::Ok);
    assert!(alice.state().history.is_empty());
    alice.stop().await;
    let alice = start(dsip_phone::Identity::load(&dir).unwrap()).await.unwrap();
    assert!(alice.state().history.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_control_channel_drives_the_same_app() {
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    // a Unix socket in a directory of its own, or on Windows a named pipe
    let dir = std::env::temp_dir().join(format!("dsip-app-control-{}", std::process::id()));
    let path = if cfg!(windows) { std::path::PathBuf::from(format!(r"\\.\pipe\dsip-app-test-{}", std::process::id())) } else { dir.join("control.sock") };
    let served = alice.clone();
    let p = path.clone();
    let server = tokio::spawn(async move { dsip_app::control::serve(served, &p).await });
    let state = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(Response::State { state }) = dsip_app::control::request(&path, &Command::State).await {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the app answers on its control channel");
    assert_eq!(state.me.identity, alice.state().me.identity);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700, "the directory is the user's alone");
    }
    // a second app is refused the channel an app serves
    let err = dsip_app::control::serve(bob.clone(), &path).await.expect_err("one app per channel");
    assert_eq!(err.kind(), std::io::ErrorKind::AddrInUse, "{err}");

    // a watcher sees the state, then the call it places through the channel
    let watch_path = path.clone();
    let watcher = tokio::spawn(async move {
        let mut lines = vec![];
        dsip_app::control::watch(&watch_path, |l| {
            lines.push(l.to_string());
            !l.contains("call_added")
        })
        .await
        .unwrap();
        lines
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let r = dsip_app::control::request(&path, &Command::Call { to: bob.state().me.identity, video: false }).await.unwrap();
    assert!(matches!(r, Response::Call { .. }), "{r:?}");
    let lines = tokio::time::timeout(Duration::from_secs(10), watcher).await.unwrap().unwrap();
    assert!(lines[0].contains("\"response\":\"state\""), "{lines:?}");
    assert!(lines.last().unwrap().contains("\"direction\":\"outgoing\""), "{lines:?}");

    let r = dsip_app::control::request(&path, &Command::Answer { call: None }).await.unwrap();
    assert!(matches!(r, Response::Error { .. }), "nothing rings at Alice: {r:?}");
    assert!(matches!(dsip_app::control::request(&path, &Command::Quit).await.unwrap(), Response::Ok));
    tokio::time::timeout(Duration::from_secs(10), server).await.unwrap().unwrap().unwrap();
    #[cfg(unix)]
    assert!(!path.exists(), "the socket is removed when the app stops");
    assert!(dsip_app::control::request(&path, &Command::State).await.is_err(), "nothing serves it once the app stops");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_to_someone_on_another_relay_goes_through_theirs_and_carries_sound() {
    // §8.1: each app publishes its hint naming its relay; Alice's finds Bob's, and the call goes through his relay
    let (mine, theirs) = (Network::new(), Network::new());
    let node = dsip_testkit::hints_node().await;
    let start = |net: &Network, name: &str| {
        let mut cfg = Config::new(net.identity(name), net.url());
        cfg.dialer = Some(net.dialer());
        cfg.audio = Some(HostKind::Tone);
        cfg.hints = Some(dsip_transport::hints::HintsClient::new(vec![node.clone()], None).unwrap());
        cfg.peer_dialer = Some(Network::peers(&[&mine, &theirs]));
        App::start(cfg)
    };
    let alice = start(&mine, "Alice").await.unwrap();
    let bob = start(&theirs, "Bob").await.unwrap();
    hints_published(&node, &[&alice, &bob]).await;

    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    assert_eq!(alice.state().calls[&id].via.as_deref(), Some(theirs.url()), "through Bob's relay");
    until(&bob, "Bob's call rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(bob.command(Command::Answer { call: None }).await);
    until(&alice, "answered at Alice", |s| matches!(s.calls[&id].state, CallState::Answered { .. })).await;
    for (who, a) in [("Alice", &alice), ("Bob", &bob)] {
        let before = a.tone_heard().unwrap().0; // Alice's speaker played the ringback before the answer
        tokio::time::timeout(Duration::from_secs(15), async {
            while !a.tone_heard().is_some_and(|(frames, peak)| frames > before + 25 && peak > 0.05) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{who} heard nothing: {:?}", a.tone_heard()));
    }
    // B§7.1: Bob's hint gave Alice the key to seal to, so both sealed a secret and the media keys take both
    until(&alice, "Alice's keys take both secrets", |s| s.calls[&id].pq_media).await;
    until(&bob, "Bob's keys take both secrets", |s| s.calls.values().any(|c| c.pq_media)).await;
    // B§7: both say what encrypts the media, and say the same
    until(&alice, "Alice says what encrypts the call", |s| s.calls[&id].encryption.is_some()).await;
    until(&bob, "Bob says what encrypts the call", |s| s.calls.values().any(|c| c.encryption.is_some())).await;
    let ours = alice.state().calls[&id].encryption.clone().unwrap();
    assert_eq!(Some(&ours), bob.state().calls.values().find_map(|c| c.encryption.as_ref()));
    assert_eq!((ours.srtp_profile.as_str(), ours.dtls_version.as_str()), ("SRTP_AEAD_AES_256_GCM", "DTLSv1.2"));
    call_of(alice.command(Command::Hangup { call: Some(id) }).await);
    until(&bob, "ended at Bob", |s| s.calls.values().all(|c| c.state.ended())).await;
}

/// One call at a time has the microphone: answering a second ends the first, whose far end hears nothing of the second.
#[tokio::test(flavor = "multi_thread")]
async fn answering_a_second_call_ends_the_first() {
    let net = Network::new();
    let (alice, bob, carol) = (app(&net, "Alice").await, app(&net, "Bob").await, app(&net, "Carol").await);
    let bobs = bob.state().me.identity;
    let up = |s: &dsip_app::State| s.calls.values().any(|c| matches!(c.state, CallState::Answered { .. }) && c.media);
    for a in [&alice, &carol] {
        a.hold_key_records(net.key_records());
    }
    let first = call_of(alice.command(Command::Call { to: bobs.clone(), video: false }).await);
    until(&bob, "the first rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(bob.command(Command::Answer { call: None }).await);
    until(&alice, "the first is up", up).await;
    until(&bob, "the first is up at Bob", up).await;

    let second = call_of(carol.command(Command::Call { to: bobs, video: false }).await);
    until(&bob, "the second rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    assert!(!alice.state().calls[&first].state.ended(), "a call only ringing ends nothing");
    // it beeps in Bob's ear, beside the call he is on: a second stream to his speaker, as many frames again
    let frames = bob.tone_heard().unwrap().0;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let played = bob.tone_heard().unwrap().0 - frames;
    assert!((80..=125).contains(&played), "{played} frames in a second: 50 are the call's, 50 the beep's");
    call_of(bob.command(Command::Answer { call: None }).await);
    until(&carol, "the second is up", |s| s.calls.get(&second).is_some_and(|c| c.media)).await;
    let heard = |a: &App, id: u64| a.state().calls.get(&id).and_then(|c| c.sound.as_ref().map(|n| n.heard)).unwrap_or(0);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let before = (heard(&alice, first), heard(&carol, second));
    tokio::time::sleep(Duration::from_secs(4)).await;
    let after = (heard(&alice, first), heard(&carol, second));
    eprintln!("packets heard in 4 s: Alice {}, Carol {}", after.0 - before.0, after.1 - before.1);
    until(&alice, "the first is over", |s| s.calls.get(&first).is_none_or(|c| c.state.ended())).await;
    assert!(!carol.state().calls[&second].state.ended());

    // on a call, none is placed; hung up, the next can be at once
    let another = Command::Call { to: alice.state().me.identity, video: false };
    assert!(matches!(bob.command(another.clone()).await, Response::Error { .. }), "a second call was placed beside the first");
    call_of(bob.command(Command::Hangup { call: None }).await);
    bob.hold_key_records(net.key_records());
    let began = std::time::Instant::now();
    while matches!(bob.command(another.clone()).await, Response::Error { .. }) {
        assert!(began.elapsed() < Duration::from_secs(2), "still on the call hung up");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    eprintln!("free to call {} ms after hanging up", began.elapsed().as_millis());
}

/// Bob's app with a call up from Alice, and Carol's app beside them.
async fn up_and_a_third(net: &Network) -> (App, App, App, u64, u64) {
    let (alice, bob, carol) = (app(net, "Alice").await, app(net, "Bob").await, app(net, "Carol").await);
    for a in [&alice, &bob, &carol] {
        a.hold_key_records(net.key_records());
    }
    let at_alice = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&bob, "Alice's call rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    let at_bob = call_of(bob.command(Command::Answer { call: None }).await);
    until(&alice, "up at Alice", |s| s.calls[&at_alice].media).await;
    until(&bob, "up at Bob", |s| s.calls[&at_bob].media).await;
    (alice, bob, carol, at_alice, at_bob)
}

/// 20 ms frames `app`'s speaker is given in a second.
async fn played_in_a_second(app: &App) -> u64 {
    let before = app.tone_heard().unwrap().0;
    tokio::time::sleep(Duration::from_secs(1)).await;
    app.tone_heard().unwrap().0 - before
}

/// Hold with no music is silence both ways; with music, the held side hears it; resumed, each hears the other. Spec: §12.8
/// "Hold".
#[tokio::test(flavor = "multi_thread")]
async fn a_held_call_is_quiet_or_plays_the_music_chosen_until_it_is_resumed() {
    let net = Network::new();
    let (alice, bob, _, at_alice, at_bob) = up_and_a_third(&net).await;
    assert_eq!(bob.state().hold_music, dsip_app::HoldMusic::Own, "the app's own piece, unless the user chose");
    assert_eq!(bob.command(Command::HoldMusic { on: false, path: None }).await, Response::Ok);
    tokio::time::sleep(Duration::from_millis(200)).await;
    call_of(bob.command(Command::Hold { call: None }).await);
    assert!(bob.state().calls[&at_bob].held, "said at once");
    until(&alice, "Alice is told", |s| s.calls[&at_alice].held_by_them && !s.calls[&at_alice].held).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let quiet = tokio::join!(played_in_a_second(&alice), played_in_a_second(&bob));
    assert!(quiet.0 <= 2 && quiet.1 <= 2, "frames played in a second: {quiet:?}");

    let resumed = |s: &dsip_app::State| s.calls.values().all(|c| !c.held && !c.held_by_them);
    call_of(bob.command(Command::Resume { call: None }).await);
    until(&bob, "resumed at Bob", resumed).await;
    until(&alice, "resumed at Alice", resumed).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let both = tokio::join!(played_in_a_second(&alice), played_in_a_second(&bob));
    assert!(both.0 > 35 && both.1 > 35, "frames played in a second: {both:?}");

    // held longer than a stall takes to show, with music: none shows, and the held side hears it
    assert_eq!(bob.command(Command::HoldMusic { on: true, path: None }).await, Response::Ok);
    let kept = bob.state().hold_music;
    assert_eq!(kept, dsip_app::HoldMusic::Own);
    // each app makes its piece as it starts: ten seconds and more in a debug build on a busy Windows runner
    tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            call_of(bob.command(Command::Hold { call: None }).await);
            tokio::time::sleep(Duration::from_millis(500)).await;
            if played_in_a_second(&alice).await > 35 {
                return;
            }
            call_of(bob.command(Command::Resume { call: None }).await); // the piece was still being written
            until(&bob, "resumed", resumed).await;
        }
    })
    .await
    .expect("Alice hears the music");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(played_in_a_second(&bob).await <= 2, "the holder hears nothing");
    let sound = alice.state().calls[&at_alice].sound.clone();
    assert!(sound.as_ref().is_some_and(|n| n.stalled.is_none()), "{sound:?}");

    // the held side may hang up
    call_of(alice.command(Command::Hangup { call: None }).await);
    until(&bob, "over at Bob", |s| s.calls[&at_bob].state.ended()).await;
}

/// A second call answered with the first held, the two exchanged, and what is left when one ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_call_is_answered_with_the_first_held_and_the_two_are_exchanged() {
    let net = Network::new();
    let (alice, bob, carol, at_alice, first) = up_and_a_third(&net).await;
    assert_eq!(bob.command(Command::HoldMusic { on: false, path: None }).await, Response::Ok);
    let at_carol = call_of(carol.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&bob, "Carol's call rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    let second = call_of(bob.command(Command::HoldAndAnswer { call: None, video: false }).await);
    until(&alice, "Alice is held", |s| s.calls[&at_alice].held_by_them).await;
    until(&carol, "Carol's call is up", |s| s.calls[&at_carol].media).await;
    until(&bob, "and at Bob", |s| s.calls[&second].media && s.calls[&first].held && !s.calls[&second].held).await;
    let talking = |a: u64| a > 35;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let heard = tokio::join!(played_in_a_second(&alice), played_in_a_second(&bob), played_in_a_second(&carol));
    assert!(heard.0 <= 2 && talking(heard.1) && heard.1 < 65 && talking(heard.2), "Alice held, Bob with Carol alone: {heard:?}");

    // there and back, twice: whoever is resumed has Bob's microphone
    for turn in 0..2 {
        call_of(bob.command(Command::Resume { call: None }).await);
        until(&bob, "Alice's is up again", |s| !s.calls[&first].held && s.calls[&second].held).await;
        until(&carol, "Carol is held", |s| s.calls[&at_carol].held_by_them).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let heard = tokio::join!(played_in_a_second(&alice), played_in_a_second(&bob), played_in_a_second(&carol));
        assert!(talking(heard.0) && talking(heard.1) && heard.2 <= 2, "turn {turn}, Bob with Alice: {heard:?}");
        call_of(bob.command(Command::Resume { call: Some(second) }).await);
        until(&bob, "Carol's is up again", |s| s.calls[&first].held && !s.calls[&second].held).await;
        until(&alice, "Alice is held", |s| s.calls[&at_alice].held_by_them).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let heard = tokio::join!(played_in_a_second(&alice), played_in_a_second(&bob), played_in_a_second(&carol));
        assert!(heard.0 <= 2 && talking(heard.1) && talking(heard.2), "turn {turn}, Bob with Carol: {heard:?}");
    }

    // hanging up with no call named ends the one Bob talks on; the held one stays held until he goes on with it
    call_of(bob.command(Command::Hangup { call: None }).await);
    until(&carol, "Carol's is over", |s| s.calls[&at_carol].state.ended()).await;
    assert!(bob.state().calls[&first].held);
    call_of(bob.command(Command::Resume { call: None }).await);
    until(&alice, "Alice is talked to", |s| !s.calls[&at_alice].held_by_them).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(talking(played_in_a_second(&alice).await));
}

/// With a call held, another can be placed; that one cannot be held before its answer, nor another placed beside it.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_is_placed_with_another_held() {
    let net = Network::new();
    let (alice, bob, carol, at_alice, first) = up_and_a_third(&net).await;
    let to_carol = Command::Call { to: carol.state().me.identity, video: false };
    assert!(matches!(bob.command(to_carol.clone()).await, Response::Error { .. }), "a call is up");
    call_of(bob.command(Command::Hold { call: None }).await);
    let second = call_of(bob.command(to_carol.clone()).await);
    for refused in [Command::Hold { call: Some(second) }, Command::Resume { call: Some(first) }, Command::Resume { call: Some(second) }, to_carol, Command::Hold { call: Some(99) }] {
        let r = bob.command(refused.clone()).await;
        assert!(matches!(r, Response::Error { .. }), "{refused:?}: {r:?}");
    }
    until(&carol, "Carol's rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(carol.command(Command::Answer { call: None }).await);
    until(&bob, "up with Carol", |s| s.calls[&second].media && s.calls[&first].held).await;
    // answering ends the call talked on, and leaves the held one
    let dave = app(&net, "Dave").await;
    dave.hold_key_records(net.key_records());
    call_of(dave.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until(&bob, "Dave's rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(bob.command(Command::Answer { call: None }).await);
    until(&bob, "Carol's is over", |s| s.calls[&second].state.ended()).await;
    assert!(bob.state().calls[&first].held && !alice.state().calls[&at_alice].state.ended());
}

/// Two identities in one process share the sound, the call numbers and the one call they may be on.
#[tokio::test(flavor = "multi_thread")]
async fn two_identities_in_one_process_are_on_one_call_between_them() {
    let net = Network::new();
    let devices = dsip_app::Devices::open(Some(HostKind::Tone), None, &(None, None)).expect("the tone host");
    let with = |name: &str| {
        let mut cfg = Config::new(net.identity(name), net.url());
        cfg.dialer = Some(net.dialer());
        cfg.audio = Some(HostKind::Tone);
        cfg.devices = Some(devices.clone());
        App::start(cfg)
    };
    let (home, work) = (with("Home").await.expect("home starts"), with("Work").await.expect("work starts"));
    let (alice, carol) = (app(&net, "Alice").await, app(&net, "Carol").await);
    for a in [&alice, &carol, &work] {
        a.hold_key_records(net.key_records());
    }
    let first = call_of(alice.command(Command::Call { to: home.state().me.identity, video: false }).await);
    until(&home, "home rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    assert!(work.state().calls.is_empty(), "a call to one identity showed at the other");
    let at_home = call_of(home.command(Command::Answer { call: None }).await);
    until(&alice, "home's call is up", |s| s.calls[&first].media).await;
    let refused = work.command(Command::Call { to: carol.state().me.identity, video: false }).await;
    assert!(matches!(refused, Response::Error { .. }), "work called while home is on a call: {refused:?}");

    let second = call_of(carol.command(Command::Call { to: work.state().me.identity, video: false }).await);
    until(&work, "work rings", |s| s.calls.values().any(|c| c.state == CallState::Ringing)).await;
    let at_work = call_of(work.command(Command::Answer { call: None }).await);
    assert_ne!(at_home, at_work, "two calls of one process have one number");
    until(&carol, "work's call is up", |s| s.calls[&second].media).await;
    until(&alice, "home's call is over", |s| s.calls.get(&first).is_none_or(|c| c.state.ended())).await;

    // one identity stopped, the other goes on with its call and its sound
    home.stop().await;
    let heard = carol.tone_heard().unwrap().0;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(carol.tone_heard().unwrap().0 > heard + 20, "work's call lost its sound when home stopped");
}

/// An account that cannot start stops no other.
#[tokio::test(flavor = "multi_thread")]
async fn one_account_that_does_not_start_leaves_the_others_running() {
    let net = Network::new();
    let devices = dsip_app::Devices::open(Some(HostKind::Tone), None, &(None, None)).expect("the tone host");
    let cfg = |name: &str| {
        let mut cfg = Config::new(net.identity(name), net.url());
        cfg.dialer = Some(net.dialer());
        cfg.audio = Some(HostKind::Tone);
        cfg
    };
    let label = |id: &str| dsip_app::accounts::Label { id: id.into(), ..Default::default() };
    let all = dsip_app::accounts::Accounts::start(devices, vec![
        (label("a"), Ok(cfg("Home"))),
        (label("b"), Err(dsip_app::Error::Keys("gone".into()))),
        (label("c"), Ok(cfg("Work"))),
    ])
    .await;
    assert_eq!(all.running().iter().map(|(l, _)| l.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    assert_eq!(all.failed().iter().map(|(l, _)| l.id.as_str()).collect::<Vec<_>>(), ["b"]);
    assert_ne!(all.get("a").unwrap().state().me.identity, all.get("c").unwrap().state().me.identity);
    all.stop().await;
}
