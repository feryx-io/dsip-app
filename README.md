# dsip-app

The official DSIP client, for Windows, macOS, Linux, Android and iOS. DSIP (Decentralized Session Initiation
Protocol) is an identity-first protocol for calls and messages: the spec and its conformance suite are in
[DSIP](https://github.com/feryx-io/DSIP), the Rust stack and its services in
[dsip-rs](https://github.com/feryx-io/dsip-rs). This repository is the app over that stack, following dsip-rs's
[app plan](https://github.com/feryx-io/dsip-rs/blob/main/docs/dsip-app-plan.md).

**Status: stage A2, the running client.** There is no UI yet. The `dsip-app` crate is the client the screens will
sit on:
- **Calls:** it binds an identity to its relay, rings for incoming calls, places calls, and carries their sound
  through the microphone and speaker. With `--hints-node`, it publishes its relay in its hint, and a call to
  someone bound to another relay goes through theirs, as the browser client does.
- **Profile cards** (core §19.4, `profile-card/1.0`): your name and a small picture, sent sealed with the
  introductions you send and the requests you accept, each only once you turn it on (`share-profile`; both are off
  to begin with) and only to someone whose app takes cards (its hint says so). A card you receive is shown as its
  sender's claim, not verified; a name or picture you gave a contact yourself comes first.
- **Messages:** first contact (introduce, accept), then direct and group conversations, through the identity's
  mailbox. A group is made with identities that granted you; any member adds or removes another, and you leave one. A
  `did:dsip` identity's mailbox is found through its hint on the hints nodes, which the app publishes, as the browser
  client does.
- **Presence:** it publishes the state you pick and follows other identities' presence. Accepting an introduction
  grants calls, messages and presence in one grant. The app that asked holds that grant and follows the identity that
  granted it, through whichever relay that identity's hint names. Accepting works both ways: the accepting app
  introduces itself back, and the app that asked first accepts that by itself, so each side follows the other. Presence is private unless granted. Records are
  sealed (P§12): only the identities you granted read them, never a relay. `revoke` withdraws a grant, and the
  others you granted get new keys at their mailboxes. The identities you follow are kept (`following.json` in the
  identity directory) and followed again when the app starts.
- **Files:** a file or picture is sealed with a fresh key, uploaded to your mailbox and sent as an `image` or `file`
  (M§8.2, M§8.4). The receiving app fetches it, checks it and decrypts it into its media folder, to open or save.
  `dsip-app send-file <to> <path>` does the same from the CLI. One larger than the app fetches by itself, or kept by a
  host this device does not use, waits: the message says where it is and how large, and it is fetched when you ask
  (`dsip-app fetch-file <group id> <message id>`). A picture is shown in the conversation when its header says a size
  a screen can take; others are files to open or save.
- **Contacts and history:** the names you give identities are the app's address book (`names.json` in the identity
  directory, never sent). Whoever accepts your introduction, and whoever you accept, is added to it. Ended calls are
  kept (`calls.json`, the latest 200), and so are the introductions you sent (`introductions.json`). A call, a
  contact, a message or a conversation is deleted on this device only; a deleted message is not shown again when its
  copy comes back from the archive.
- **Hold:** any number of calls can be held while you talk on one (`dsip-app hold`, `resume`, `hold-and-answer`). A held
  call neither hears you nor is heard. It hears the app's own tune, silence, or an audio file of yours (its first
  five minutes, kept in the identity directory; `dsip-app hold-music`). A camera stays off after a hold until you
  turn it on.
- **Alerts:** the app tells you of a new message, a request to message you (or an answer to yours), and a missed
  call. It shows them inside the app while the app is in front, and through the system's notifications while it is
  not. On a desktop, a call ringing while the window is behind others is shown too. Alerts are on by default and can
  be turned off, or turned off by kind, in Settings (`alerts.json`).
- **Control:** a local control channel that the `dsip-app` CLI drives: a Unix socket on Linux and macOS, a named pipe
  on Windows (`\\.\pipe\dsip-app-<user>`), each open to its user alone.

The desktop app (`app/`, A3) is built on Flutter over this crate; its installers are made on a release tag (A4,
`app/README.md`). The app updates itself from signed releases. Builds are not code-signed yet (A4c waits for the certificates, as Anvil's); the mobile apps are under way (A5: Android and iOS builds, the system's call screen, the call's audio route, and waking by push: FCM on Android, PushKit for calls and alerts for messages on iOS).

```
crates/dsip-app     the running client: State, Change, Command, the control socket, audio, and the CLI
```

## Try it

```sh
dsip-app init --identity ~/.dsip/alice --name Alice           # prints Alice's DID
dsip-app run --identity ~/.dsip/alice --relay wss://relay.example.com:8443/dsip &
dsip-app watch &                                               # the state, then every change, one JSON line each
dsip-app call did:dsip:…                                    # Bob's DID
dsip-app hangup
dsip-app quit
```

The identity's keys go to the system's store (A6a): the Keychain on macOS, Credential Manager on Windows, the Secret
Service on Linux, one item named by the device's DID. The folder keeps what is public (`identity.json`,
`delegation.json`). Where there is no store (a Linux machine with no Secret Service), or with `--key-files`, they stay in
`controller.key` and `device.key`, readable by their owner alone. An identity made before is moved in at its next
`run`.

A backup a person can keep (A6b): `echo "$PASSPHRASE" | dsip-app export --identity ~/.dsip/alice --out alice-backup.txt`
prints a recovery code (`DSIP1-…`, the identity key sealed under the passphrase with Argon2id and XChaCha20-Poly1305),
and writes a file holding it. `dsip-app restore --identity ~/.dsip/alice --name Alice alice-backup.txt` (the passphrase
again on standard input) makes that identity this install's, with a new device key. The app does the same: Settings,
Identity backup; and "Restore from a backup" at the first run.

An identity on a domain of your own (A6d): `dsip-app web --identity ~/.dsip/alice --did did:web:alice.example.com
--relay wss://relay.example.com:8443/dsip [--mailbox … --mailbox-did …]` prints the DID document the domain must serve
and where (`https://alice.example.com/.well-known/did.json`). The document names the identity key, the key agreement
key, the relay and the mailbox, since a `did:web` is reached by its document alone. `--check` fetches it and says what
differs. `--move` checks, then makes the identity that `did:web` once nothing differs: its delegations are signed again,
and its keys stay where they are. Contacts see it as a new identity. The app does the same: Settings, Your own domain.

Another device of the same identity, without the identity key (A6): on the new device `dsip-app join --identity
~/.dsip/alice-laptop` prints a join code and a check code. The join code (`DSIPJ3-…`) is the new device's `did:dsip`:
it names the device's keys without carrying them, since DSIP 2.0's are 3.2 KB. While the new device shows it, it
listens on the local network, and the code's QR form carries where, and a secret for this pairing
(`DSIPJ3-…/K…/192.168.1.20:40123`). On a device that has the identity, `dsip-app welcome --identity ~/.dsip/alice
<that form>` asks the new device there for its keys, checks them against the code, shows the check code, and once you
say that the new device shows the same sends the welcome code back. What passes between the two is sealed under the
secret, which is never sent, so a device that did not see the QR code takes no part. The new device joins: its own key,
the identity's delegation of it, and the identity's key agreement key, so it opens what is sealed to the identity and
signs nothing as it. It checks the welcome code, says which identity it is from, and asks before anything joins.
(`--yes` on either does not ask.) Between devices on different networks both go by paste: `join` prints the join code
with the device's keys after it (about 10 KB), `welcome` given that prints the welcome code (about 20 KB), which is
pasted back. The app does the same: "Join another device" at the first run, and Settings, Your devices, Add a device. A
computer has no camera to scan a phone's join code with, so Add a device also shows a QR code of its own (`DSIPH2-…`, a
secret and where it listens): the phone joining scans that and asks there, and the computer welcomes it once you
confirm that both show the same check code. Both devices need version 0.12.1 or later.

The device with the identity key remembers those it added (`devices.json` in the identity folder) and brings each into
the identity's conversations once it has started. It also renews their places in the identity, which last 30 days, so
open the app on it now and then. Settings, Your devices lists them and removes one: its delegation is revoked at the
relay and the mailbox, it is taken out of every conversation, and the identity's key agreement key is replaced by one it
does not have, which the devices that stay get by themselves. What it has already it keeps.

With a mailbox, the same app messages:

```sh
dsip-app run --identity ~/.dsip/alice --relay wss://relay.example.com:8443/dsip \
    --mailbox wss://mailbox.example.com:9443/dsip --mailbox-did did:dsip:… --hints-node https://hints.example.com &
dsip-app introduce did:dsip:…bob "it's Alice"     # Bob's app lists the request; he runs `dsip-app accept <id>`
dsip-app message did:dsip:…bob hello              # once he has: the direct conversation is made on the way
dsip-app thread <group id>                           # `state` lists the conversations
dsip-app group did:dsip:…bob did:dsip:…carol   # a group conversation; prints its group id, then `message` it
dsip-app add <group id> did:dsip:…dave            # `remove <group id> <did>`, `leave <group id>`
dsip-app presence busy                               # available, busy, away, dnd, offline (invisible), or auto
dsip-app follow did:dsip:…carol                   # shown under presence.following once Carol has granted you
dsip-app revoke did:dsip:…carol                   # withdraw what you granted Carol; the others get new keys
dsip-app share-again did:dsip:…carol              # give it back: Carol introduces nothing again
dsip-app picture me.jpg                              # your card's picture: a JPEG or PNG of at most 4,096 bytes
dsip-app share-profile --introductions true          # send your card with introductions; `--grants true`: on accepting
dsip-app audio --input <id> --output <id>            # ids from `state`'s audio.devices; `audio` alone looks again
```

Or let a domain say where its servers are: `dsip-app run --identity ~/.dsip/alice --server feryx.io` reads
`https://feryx.io/.well-known/dsip`, and takes from it what the flags do not give: one relay and one mailbox from its
pools (picked by the identity, so the same on every start), and its hints nodes and STUN servers. The file:

```json
{"version": 1,
 "relays": ["wss://relay1.feryx.io/dsip", "wss://relay2.feryx.io/dsip"],
 "mailboxes": [{"uri": "wss://mailbox1.feryx.io/dsip", "did": "did:web:mailbox1.feryx.io"}],
 "hints_nodes": ["https://hints.feryx.io"],
 "stun": ["stun:turn.feryx.io:3478"]}
```

The app's first run does the same with one Server field (`feryx.io` unless changed), picking at random and keeping
what it picked; "Enter the relay and mailbox yourself" there takes addresses instead. An operator adds a relay or
mailbox to the lists, and new devices start using it, with no app release.

A call is sealed to a key the other identity publishes, so who runs the servers on the way does not read who calls
whom. When that key is not found nothing is sent, and the app asks: try again, or call without it, for that call alone
(`dsip-app call --in-clear`); the call then says so for as long as it lasts.

On Bob's side, `dsip-app answer` takes the call that rings, a video call too, with his camera off; `--video` answers
with it. `--audio tone` uses a test tone instead of the
microphone (headless machines); `--audio none` signals calls with no sound. `--ca relay.pem` trusts a relay's
self-signed certificate. `--input` and `--output` pick the microphone and speaker at the start (the system's default
otherwise; a device gone since leaves the default).

Waking a sleeping phone (A5d, DSIP's Wake Profile): with `--push-gateway did:web:push.example` (the publisher's
gateway), `dsip-app push --provider fcm --app <project> --token <token>` gives the phone's platform push token. The app
enrols it at the gateway under a key of its own (the gateway never learns the device's DID), and registers with the
relay for calls and the mailbox for messages, each when its `hello` says it wakes devices. The registration is given
again when half its 30 days are gone, and at once for a new token; `push --off` ends it. An iPhone has two tokens, as
APNs takes each for its own topic only (spec-gap 178): `--provider apns --app <bundle>.voip --token <PushKit's>
--message-app <bundle> --message-token <the alert token>` enrols them apart, PushKit's given to the relay and the
alert token to the mailbox. `state` shows where each stands under `push` (`no-token`: no token for that waker's
kinds). A woken app reads its push's data with `dsip-app open-wake '<json>'`: what woke it, the waker to
bind to, and for a call the caller as the relay's sealed hint names them, a claim until the invite verifies. The
keys live in `wake.json` beside the identity, readable by its owner alone.

## How it is built

- **One state, one stream of changes.** [`App`](crates/dsip-app/src/lib.rs) owns the identity and a
  [`dsip_phone::Phone`](https://github.com/feryx-io/dsip-rs/tree/main/crates/dsip-phone). It keeps the `State` a
  screen shows, and publishes each change to it as one `Change`. Commands go in; screens only read. The CLI drives
  the running app through the control socket (one JSON command per line), so the CLI and the app can't behave
  differently, and CI tests the client without a UI. The model is [Anvil](https://github.com/thevoiceguy/anvil)'s
  `anvil-app`.
- **Protocol decisions stay in dsip-rs.** The phone's endpoint core and call glue decide what is sent and when
  media starts; this crate adds no protocol of its own.
- **Sound.** Anvil's `anvil-audio` provides the devices (cpal, plus echo cancellation and noise suppression in
  Rust). The microphone is encoded to 48 kHz Opus and fed to the call's WebRTC leg (dsip-media); what the leg
  receives is decoded to the speaker.
- **Messages.** A `dsip-messenger` on a thread of its own (its store is SQLite). It uploads fresh KeyPackages and
  syncs live on every binding, publishes the device's hint, and turns what the engine hears into changes.
- **dsip-rs by one ref.** Every `dsip-*` crate is pinned to the same dsip-rs ref (dsip-rs `RELEASING.md`,
  "Downstream"): a release tag, or between releases the commit carrying what the app needs.

## Build and test

Rust as pinned in `rust-toolchain.toml`. On Linux, ALSA's headers (`libasound2-dev`). On Windows, the MSVC build
tools, CMake, and a full Perl for OpenSSL's build from source ([Strawberry Perl](https://strawberryperl.com); set
`OPENSSL_SRC_PERL` to its `perl.exe` if another Perl, such as Git Bash's, comes first on the `PATH`).

```sh
cargo test --workspace     # two apps on an in-process relay: a call rings, is answered, carries sound both ways;
                           # on Linux, two apps on two mailboxes introduce, grant and message through hints alone,
                           # and the grant shares presence
cargo clippy --workspace --all-targets -- -D warnings
```

## License

MIT or Apache-2.0, at your option.

The Feryx emblem (`app/tool/emblem.png`) and the app icons made from it are not covered by these licenses: all rights in
them are reserved. If you distribute a changed version of the app, replace them with an icon of your own
(`app/tool/icons.py` makes every size from one picture).
