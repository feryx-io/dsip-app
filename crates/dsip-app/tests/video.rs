//! Two apps on one in-process relay with the tone host for sound and the synthetic video host (numbered H.264
//! frames, no camera or codec): a video call carries frames both ways through the call's leg; a plain call between
//! the same apps carries none.

use std::time::Duration;

use dsip_app::{App, CallState, Command, Config, HostKind, Response};
use dsip_testkit::Network;

async fn app(net: &Network, name: &str) -> App {
    let mut cfg = Config::new(net.identity(name), net.url());
    cfg.dialer = Some(net.dialer());
    cfg.audio = Some(HostKind::Tone);
    cfg.video = Some(HostKind::Tone);
    App::start(cfg).await.expect("the app starts")
}

async fn until(what: &str, want: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(20), async {
        while !want() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}"));
}

fn call_of(r: Response) -> u64 {
    match r {
        Response::Call { call } => call,
        other => panic!("not a call: {other:?}"),
    }
}

fn answered(app: &App) -> bool {
    app.state().calls.values().any(|c| matches!(c.state, CallState::Answered { .. }))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_video_call_carries_frames_both_ways() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    assert!(alice.video_frames().is_some(), "the synthetic host gives the app video");
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: true }).await);
    until("Bob's call rings", || bob.state().calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(bob.command(Command::AnswerVideo { call: None }).await);
    until("answered", || answered(&alice) && answered(&bob)).await;
    // both views say video, and each camera's frames reach the other's decoder
    until("a video call on both sides", || alice.state().calls[&id].video && bob.state().calls.values().any(|c| c.video)).await;
    until("frames both ways", || {
        let (a, b) = (alice.video_frames().unwrap(), bob.video_frames().unwrap());
        a.0 >= 10 && a.1 >= 10 && b.0 >= 10 && b.1 >= 10
    })
    .await;
    assert!(alice.state().calls[&id].camera, "a video call's camera starts with it");
    let far = |app: &App| app.state().calls.values().any(|c| c.far_video);
    until("each sees the other's pictures come in", || far(&alice) && far(&bob)).await;
    // the camera off: Alice's view says so, and her frames stop
    assert_eq!(alice.command(Command::Camera { call: Some(id), on: false }).await, Response::Ok);
    assert!(!alice.state().calls[&id].camera);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let sent = alice.video_frames().unwrap().0;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(alice.video_frames().unwrap().0, sent, "no frames with the camera off");
    // Bob's view says her pictures stopped coming (a screen shows none, not the last one); his still reach her
    until("Bob sees Alice's pictures stop", || !far(&bob)).await;
    assert!(far(&alice));
    // and on again
    assert_eq!(alice.command(Command::Camera { call: None, on: true }).await, Response::Ok);
    until("frames again", || alice.video_frames().unwrap().0 >= sent + 5).await;
    until("Bob sees Alice's pictures again", || far(&bob)).await;
    // the pictures' counters on the call's view, nothing stalled
    until("the pictures counted", || {
        alice.state().calls[&id].pictures.as_ref().is_some_and(|p| p.sent > 0 && p.received > 0 && p.stalled.is_none())
    })
    .await;
    alice.command(Command::Hangup { call: Some(id) }).await;
}

/// A video call answered without the camera: the caller is seen, and nothing of the callee's goes out until they turn
/// their camera on, which the caller then sees (§12.8, B§5.3).
#[tokio::test(flavor = "multi_thread")]
async fn a_video_call_answered_without_the_camera_sends_none() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: true }).await);
    until("Bob's call rings, and says it is a video call", || {
        bob.state().calls.values().any(|c| c.state == CallState::Ringing && c.video_offered)
    })
    .await;
    let theirs = call_of(bob.command(Command::Answer { call: None }).await);
    until("answered", || answered(&alice) && answered(&bob)).await;
    until("Bob sees Alice", || bob.state().calls[&theirs].far_video).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let view = bob.state().calls[&theirs].clone();
    assert!(view.video && !view.camera && !view.camera_wanted, "{view:?}");
    assert_eq!(bob.video_frames().unwrap().0, 0, "nothing of Bob's camera went out");
    assert_eq!(bob.command(Command::Camera { call: None, on: true }).await, Response::Ok);
    until("Alice sees Bob", || alice.state().calls[&id].far_video).await;
    assert!(bob.state().calls[&theirs].camera);
    alice.command(Command::Hangup { call: Some(id) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plain_call_carries_no_video() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until("Bob's call rings", || bob.state().calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(bob.command(Command::Answer { call: None }).await);
    until("answered and heard", || answered(&alice) && answered(&bob) && alice.state().calls[&id].media).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!alice.state().calls[&id].video, "an audio call is not a video one");
    assert_eq!(alice.video_frames(), Some((0, 0)), "no camera, nothing received");
    assert_eq!(bob.video_frames(), Some((0, 0)));
    assert!(matches!(alice.command(Command::Camera { call: Some(id), on: true }).await, Response::Error { .. }),
            "no camera in an audio call");
    alice.command(Command::Hangup { call: Some(id) }).await;
    until("the call in both histories", || alice.state().history.len() == 1 && bob.state().history.len() == 1).await;
    assert!(!alice.state().history[0].video && !bob.state().history[0].video, "kept as an audio call");
}

/// The camera's frames reach every video call, not only the first: a call over lets go of the camera's feed (dsip-media
/// 0.2.1). Seen on devices: after the first video call, each side saw its own camera, neither the other's.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_video_call_carries_frames_too() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    for round in 1..=2 {
        alice.hold_key_records(net.key_records()); // as an introduction would have given them
        let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: true }).await);
        until("Bob's call rings", || bob.state().calls.values().any(|c| c.state == CallState::Ringing)).await;
        call_of(bob.command(Command::AnswerVideo { call: None }).await);
        until("answered", || answered(&alice) && answered(&bob)).await;
        let (a0, b0) = (alice.video_frames().unwrap(), bob.video_frames().unwrap());
        until(&format!("call {round}: frames both ways"), || {
            let (a, b) = (alice.video_frames().unwrap(), bob.video_frames().unwrap());
            a.1 >= a0.1 + 10 && b.1 >= b0.1 + 10
        })
        .await;
        alice.command(Command::Hangup { call: Some(id) }).await;
        until("both ended", || !answered(&alice) && !answered(&bob)).await;
    }
    // kept as video calls, where they were placed and where they were answered
    until("both calls in both histories", || alice.state().history.len() == 2 && bob.state().history.len() == 2).await;
    assert!(alice.state().history.iter().chain(&bob.state().history).all(|c| c.video));
}

/// Video added to an audio call under way (§12.8, B§5.3): the one who asks sends its camera; the other sees it, and
/// its own camera stays off until it turns it on.
#[tokio::test(flavor = "multi_thread")]
async fn video_is_added_to_an_audio_call() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let net = Network::new();
    let (alice, bob) = (app(&net, "Alice").await, app(&net, "Bob").await);
    assert!(matches!(alice.command(Command::AddVideo { call: None }).await, Response::Error { .. }), "no call to add it to");
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until("Bob's call rings", || bob.state().calls.values().any(|c| c.state == CallState::Ringing)).await;
    assert!(matches!(alice.command(Command::AddVideo { call: Some(id) }).await, Response::Error { .. }), "not before the answer");
    let theirs = call_of(bob.command(Command::Answer { call: None }).await);
    until("answered and heard", || answered(&alice) && answered(&bob) && alice.state().calls[&id].media).await;
    assert!(!alice.state().calls[&id].video && !bob.state().calls[&theirs].video);

    assert_eq!(alice.command(Command::AddVideo { call: Some(id) }).await, Response::Call { call: id });
    until("both views say video", || alice.state().calls[&id].video && bob.state().calls[&theirs].video).await;
    until("Alice's camera is on", || alice.state().calls[&id].camera).await;
    let (a, b) = (alice.state().calls[&id].clone(), bob.state().calls[&theirs].clone());
    assert!(a.camera_wanted && !a.video_asked && !a.video_refused, "{a:?}");
    assert!(!b.camera_wanted && !b.camera, "the far end's adding video turns no camera on here: {b:?}");
    until("Alice's frames reach Bob", || bob.video_frames().unwrap().1 > 5 && bob.state().calls[&theirs].far_video).await;
    assert_eq!(alice.video_frames().unwrap().1, 0, "Bob sends none");
    assert!(matches!(alice.command(Command::AddVideo { call: Some(id) }).await, Response::Error { .. }), "it has video");
    // Bob turns his camera on: the same call carries his pictures too
    assert_eq!(bob.command(Command::Camera { call: Some(theirs), on: true }).await, Response::Ok);
    until("Bob's frames reach Alice", || alice.video_frames().unwrap().1 > 5 && alice.state().calls[&id].far_video).await;
    assert!(alice.state().calls[&id].media, "and the sound goes on");
    alice.command(Command::Hangup { call: Some(id) }).await;
    until("the call in both histories", || alice.state().history.len() == 1 && bob.state().history.len() == 1).await;
}

/// A dialer whose device can stop being heard: what it gave still carries the relay's frames to the device, and what
/// the device sends is dropped once `mute` is set.
struct Unheard {
    to: std::sync::Arc<dyn dsip_transport::conn::Dialer>,
    mute: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl dsip_transport::conn::Dialer for Unheard {
    fn dial(&self) -> dsip_transport::conn::DialFuture {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (dial, mute) = (self.to.dial(), std::sync::Arc::clone(&self.mute));
        Box::pin(async move {
            let (mut far_r, mut far_w) = tokio::io::split(dial.await?);
            let (ours, near) = tokio::io::duplex(1 << 17);
            let (mut near_r, mut near_w) = tokio::io::split(near);
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut far_r, &mut near_w).await;
            });
            tokio::spawn(async move {
                let mut buf = vec![0u8; 1 << 16];
                while let Ok(n) = near_r.read(&mut buf).await {
                    if n == 0 || (!mute.load(std::sync::atomic::Ordering::Relaxed) && far_w.write_all(&buf[..n]).await.is_err()) {
                        break;
                    }
                }
            });
            Ok(Box::new(ours) as Box<dyn dsip_transport::conn::Io>)
        })
    }
}

/// Video asked of a far end whose answer never comes (§12.8 rule 7): the asking is over at the update's `expires_at`,
/// 30 s on; the call's view says it was not taken, and the call goes on as the audio call it was.
#[tokio::test(flavor = "multi_thread")]
async fn video_asked_and_never_answered_is_not_taken_when_the_asking_lapses() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let net = Network::new();
    let mute = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let alice = app(&net, "Alice").await;
    let bob = {
        let mut cfg = Config::new(net.identity("Bob"), net.url());
        cfg.dialer = Some(std::sync::Arc::new(Unheard { to: net.dialer(), mute: std::sync::Arc::clone(&mute) }));
        cfg.audio = Some(HostKind::Tone);
        cfg.video = Some(HostKind::Tone);
        App::start(cfg).await.expect("the app starts")
    };
    alice.hold_key_records(net.key_records()); // as an introduction would have given them
    let id = call_of(alice.command(Command::Call { to: bob.state().me.identity, video: false }).await);
    until("Bob's call rings", || bob.state().calls.values().any(|c| c.state == CallState::Ringing)).await;
    call_of(bob.command(Command::Answer { call: None }).await);
    until("answered and heard", || answered(&alice) && answered(&bob) && alice.state().calls[&id].media).await;

    // nothing Bob sends reaches the relay from here: Alice's update gets to him, his answer gets nowhere
    mute.store(true, std::sync::atomic::Ordering::Relaxed);
    let asked = std::time::Instant::now();
    assert_eq!(alice.command(Command::AddVideo { call: Some(id) }).await, Response::Call { call: id });
    until("Alice's view says she is asking", || alice.state().calls[&id].video_asked).await;
    until("the update reached Bob, who took it", || bob.state().calls.values().any(|c| c.video)).await;
    tokio::time::sleep(Duration::from_secs(45)).await;
    let a = alice.state().calls[&id].clone();
    assert!(a.video_asked && !a.video_refused && !a.video, "still asking before the update expires: {a:?}");
    until("the asking lapses", || alice.state().calls[&id].video_refused).await;
    let (a, took) = (alice.state().calls[&id].clone(), asked.elapsed());
    // on time, though the phone wakes its agent every second for presence (dsip-transport's fix of that)
    assert!(took >= Duration::from_millis(58_500) && took < Duration::from_secs(64), "it lapsed at the update's expiry, not {took:?} on");
    assert!(!a.video_asked && !a.video && !a.camera && !a.camera_wanted, "{a:?}");
    assert!(matches!(a.state, CallState::Answered { .. }) && a.media, "the call goes on: {a:?}");
    assert_eq!(alice.video_frames().unwrap().0, 0, "no camera frame was sent");
    alice.command(Command::Hangup { call: Some(id) }).await;
}

/// A held video call gives its camera and picture up to the next one; resumed, its camera is off until its user turns it
/// on. Spec: §12.8 "Hold".
#[tokio::test(flavor = "multi_thread")]
async fn a_held_video_call_frees_the_camera_and_starts_it_again_only_when_asked() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let net = Network::new();
    let (alice, bob, carol) = (app(&net, "Alice").await, app(&net, "Bob").await, app(&net, "Carol").await);
    for a in [&alice, &bob, &carol] {
        a.hold_key_records(net.key_records());
    }
    let bobs = bob.state().me.identity;
    let at_alice = call_of(alice.command(Command::Call { to: bobs.clone(), video: true }).await);
    until("Bob's call rings", || bob.state().calls.values().any(|c| c.state == CallState::Ringing)).await;
    let first = call_of(bob.command(Command::AnswerVideo { call: None }).await);
    let at = |app: &App, id: u64| app.state().calls[&id].clone();
    until("pictures both ways", || at(&alice, at_alice).far_video && at(&bob, first).far_video).await;

    let at_carol = call_of(carol.command(Command::Call { to: bobs, video: true }).await);
    until("Carol's rings", || bob.state().calls.values().any(|c| c.state == CallState::Ringing)).await;
    let second = call_of(bob.command(Command::HoldAndAnswer { call: None, video: true }).await);
    until("pictures both ways with Carol", || at(&carol, at_carol).far_video && at(&bob, second).far_video && at(&bob, second).camera).await;
    until("Alice is held, no camera at either end", || {
        let (a, b) = (at(&alice, at_alice), at(&bob, first));
        a.held_by_them && !a.camera && !a.far_video && b.held && !b.camera && !b.far_video
    })
    .await;
    assert!(matches!(bob.command(Command::Camera { call: Some(first), on: true }).await, Response::Error { .. }), "a held call takes no camera");

    // back to Alice: her sound, and no camera yet
    call_of(bob.command(Command::Resume { call: None }).await);
    until("Alice is up again", || !at(&alice, at_alice).held_by_them && !at(&bob, first).held && at(&carol, at_carol).held_by_them).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!at(&bob, first).camera && !at(&alice, at_alice).camera && !at(&carol, at_carol).camera);
    // Bob's on again: she sees him
    assert_eq!(bob.command(Command::Camera { call: Some(first), on: true }).await, Response::Ok);
    until("Alice sees Bob again", || at(&alice, at_alice).far_video && at(&bob, first).camera).await;
    assert!(!at(&bob, first).far_video, "hers is still off");
    assert_eq!(alice.command(Command::Camera { call: None, on: true }).await, Response::Ok);
    until("and Bob sees Alice", || at(&bob, first).far_video).await;
}
