//! The app updating itself (app plan A4): Anvil's `anvil-update` (decision 4) with DSIP's description, releases and
//! key. Each release carries `latest.json` (its version, its page, each installer with its size and SHA-256) and
//! `latest.json.sig`, an Ed25519 signature over it made in the release workflow with the `DSIP_UPDATE_KEY` secret;
//! the manifest is accepted only under [`UPDATE_KEY`], the public half built in. Values cross as JSON, as the rest of
//! the bridge's do.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use std::time::Duration;

use anvil_update::{App, Available, Install, UpdateError, Updater};

/// The app as the updater knows it: what each installer calls it, and where (`app/packaging`).
pub const DSIP: App = App { name: "DSIP", windows_dir: "DSIP", mac_bundle: "DSIP.app", deb_prefix: "/opt/dsip" };

/// Where the latest release's manifest is.
pub const FEED: &str = "https://github.com/feryx-io/dsip-app/releases/latest/download/";

/// The public key releases are signed with (Ed25519, raw): the same as `app/packaging/update-key.pub.pem`, which the
/// release workflow checks each signature against (a test holds them together). Its private half is the
/// repository's `DSIP_UPDATE_KEY` secret and an offline copy the owner keeps; lost, installed copies take no updates
/// until reinstalled by hand with a build carrying a new key.
pub const UPDATE_KEY: [u8; 32] = [
    0x9c, 0xe9, 0xf7, 0x96, 0xff, 0x4e, 0x6b, 0x42, 0x4d, 0x00, 0x75, 0x13, 0x2d, 0xd4, 0x2d, 0x5f, //
    0x5e, 0x80, 0x6c, 0xff, 0xed, 0x26, 0x61, 0xb4, 0x8d, 0xfd, 0x61, 0x0f, 0x18, 0xdf, 0xe0, 0xe4,
];

static AVAILABLE: Mutex<Option<Available>> = Mutex::new(None);
static DOWNLOADED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// How an error begins when the update server was not reached; its cause follows. The screen says it in words of its
/// own (`rust_client.dart`).
const UNREACHABLE: &str = "unreachable: ";

/// How long to wait before each further attempt at a server that was not reached.
const WAITS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];

/// Do `ask`, and again after each of `waits` while the server is not reached: a connection that fails now and then
/// (a computer just woken, a network just changed) is not worth telling the user of. An answer of any kind is taken as
/// it is, and what took until its time limit is not begun again.
async fn reaching<T, F>(waits: &[Duration], mut ask: impl FnMut() -> F) -> anyhow::Result<T>
where
    F: std::future::Future<Output = Result<T, UpdateError>>,
{
    let mut waits = waits.iter();
    loop {
        let e = match ask().await {
            Ok(v) => return Ok(v),
            Err(UpdateError::Http(e)) if e.status().is_none() && (e.is_connect() || e.is_request() || e.is_timeout()) => e,
            Err(e) => return Err(e.into()),
        };
        match waits.next().filter(|_| !e.is_timeout()) {
            Some(wait) => tokio::time::sleep(*wait).await,
            None => anyhow::bail!("{UNREACHABLE}{}", causes(&e)),
        }
    }
}

/// `e` and what caused it, each once: reqwest's own text leaves out why.
fn causes(e: &dyn std::error::Error) -> String {
    let mut text = e.to_string();
    let mut next = e.source();
    while let Some(cause) = next {
        let why = cause.to_string();
        if !text.contains(&why) {
            text = format!("{text}: {why}");
        }
        next = cause.source();
    }
    text
}

fn updater() -> anyhow::Result<&'static Updater> {
    static UPDATER: OnceLock<Updater> = OnceLock::new();
    if let Some(u) = UPDATER.get() {
        return Ok(u);
    }
    let u = Updater::with_app(DSIP, dsip_app::VERSION, FEED, &UPDATE_KEY, Install::detect(&DSIP))?;
    Ok(UPDATER.get_or_init(|| u))
}

/// This copy's version (the release's: the `dsip-app` crate's).
#[flutter_rust_bridge::frb(sync)]
pub fn app_version() -> String {
    dsip_app::VERSION.to_string()
}

/// The latest release when it is newer than this copy, as JSON: `{"version", "notes" (its page), "can_install",
/// "reason" (why not, when it cannot), "download" (the file to install by hand, when it cannot)}`; `null` when this
/// copy is the latest.
pub async fn check_for_update() -> anyhow::Result<String> {
    let updater = updater()?;
    let available = crate::api::app::runtime().spawn(reaching(&WAITS, move || updater.check())).await??;
    let info = available.as_ref().map(|a| {
        let (reason, download) = match updater.install_kind() {
            Install::Manual { reason, target } => (
                Some(reason.clone()),
                target.and_then(|t| a.manifest.files.get(t)).map(|f| f.url.clone()).or_else(|| Some(a.manifest.notes.clone())),
            ),
            _ => (None, None),
        };
        serde_json::json!({
            "version": a.manifest.version,
            "notes": a.manifest.notes,
            "can_install": a.file.is_some(),
            "reason": reason,
            "download": download,
        })
    });
    *AVAILABLE.lock().unwrap_or_else(|e| e.into_inner()) = available;
    Ok(info.map(|i| i.to_string()).unwrap_or_else(|| "null".into()))
}

/// Fetch the release [`check_for_update`] found, checked against its manifest (size and SHA-256).
pub async fn download_update() -> anyhow::Result<()> {
    let updater = updater()?;
    let available = AVAILABLE.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or_else(|| anyhow::anyhow!("no update has been found"))?;
    let dir = private_folder()?;
    let path = crate::api::app::runtime().spawn(async move { reaching(&WAITS, || updater.download(&available, &dir)).await }).await??;
    *DOWNLOADED.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
    Ok(())
}

/// Where an update is fetched to: a folder that nobody else on the machine can write to between the check of the file
/// and its installation.
///
/// Impl: Linux has one temporary folder for everybody, so there it is the user's own cache folder, made and kept its
/// owner's alone; elsewhere the temporary folder is the user's already.
fn private_folder() -> anyhow::Result<std::path::PathBuf> {
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let cache = std::env::var_os("XDG_CACHE_HOME").map(std::path::PathBuf::from).filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))
            .ok_or_else(|| anyhow::anyhow!("no folder of the user's own to fetch the update to"))?;
        std::fs::create_dir_all(&cache)?;
        let dir = cache.join("com.feryx.dsip-update");
        // what an update before left; a link in its place goes, not what it points to
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(&dir)?,
            Ok(_) => std::fs::remove_file(&dir)?,
            Err(_) => {}
        }
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?; // refused when it exists
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        Ok(dir)
    }
    #[cfg(not(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android")))))]
    Ok(std::env::temp_dir().join("dsip-update"))
}

/// Install the release fetched once this process has gone, and start the app again: the caller stops the app and
/// quits right after.
pub fn install_update() -> anyhow::Result<()> {
    let path = DOWNLOADED.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or_else(|| anyhow::anyhow!("no update has been fetched"))?;
    updater()?.install(&path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An updater whose server hangs up on the first `drops` connections and has no release for the later ones, and
    /// how many connections it had.
    async fn served(drops: usize) -> (Updater, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let feed = format!("http://{}/", tcp.local_addr().unwrap());
        let had = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = had.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = tcp.accept().await {
                let n = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = s.read(&mut [0u8; 2048]).await;
                if n >= drops {
                    let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").await;
                }
            }
        });
        (Updater::with_app(DSIP, "0.1.0", &feed, &UPDATE_KEY, Install::detect(&DSIP)).unwrap(), had)
    }

    #[tokio::test]
    async fn a_connection_that_fails_is_tried_again_and_an_answer_is_not() {
        let (updater, had) = served(1).await;
        let e = reaching(&[Duration::ZERO; 2], || updater.check()).await.unwrap_err().to_string();
        assert!(e.contains("404") && !e.starts_with(UNREACHABLE), "{e}");
        assert_eq!(had.load(std::sync::atomic::Ordering::SeqCst), 2, "dropped once, then answered");
    }

    #[tokio::test]
    async fn a_server_that_is_not_reached_is_said_with_the_cause() {
        let (updater, had) = served(usize::MAX).await;
        let e = reaching(&[Duration::ZERO; 2], || updater.check()).await.unwrap_err().to_string();
        assert!(e.starts_with(UNREACHABLE), "{e}");
        assert_eq!(had.load(std::sync::atomic::Ordering::SeqCst), 3, "three attempts in all");

        // nobody listens: the system's reason is in the text, which reqwest's own leaves out
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let feed = format!("http://127.0.0.1:{port}/");
        let updater = Updater::with_app(DSIP, "0.1.0", &feed, &UPDATE_KEY, Install::detect(&DSIP)).unwrap();
        let e = reaching(&[], || updater.check()).await.unwrap_err().to_string();
        assert!(e.starts_with(UNREACHABLE) && e.to_lowercase().contains("os error"), "{e}");
    }

    /// The key built in is the one the release workflow checks signatures against.
    #[test]
    fn the_key_built_in_is_the_release_workflows() {
        let pem = include_str!("../../../packaging/update-key.pub.pem");
        let b64: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
        let der = base64(&b64);
        assert_eq!(der.len(), 44, "an Ed25519 SubjectPublicKeyInfo");
        assert_eq!(der[der.len() - 32..], super::UPDATE_KEY);
    }

    #[test]
    fn the_description_is_the_installers() {
        let iss = include_str!("../../../packaging/windows.iss");
        assert!(iss.contains(&format!(r"DefaultDirName={{localappdata}}\Programs\{}", super::DSIP.windows_dir)));
        let linux = include_str!("../../../packaging/linux.sh");
        assert!(linux.contains(&format!("\"$root{}/\"", super::DSIP.deb_prefix)), "the .deb installs elsewhere");
        let mac = include_str!("../../../packaging/macos.sh");
        assert!(mac.contains(super::DSIP.mac_bundle));
    }

    fn base64(text: &str) -> Vec<u8> {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::new();
        let (mut acc, mut bits) = (0u32, 0);
        for c in text.bytes().filter(|&c| c != b'=') {
            let v = ALPHABET.iter().position(|&a| a == c).expect("base64") as u32;
            acc = (acc << 6) | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
            }
        }
        out
    }
}
