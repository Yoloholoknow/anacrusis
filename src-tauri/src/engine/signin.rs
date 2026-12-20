//! Signing in (in the browser) and out.

use super::{Control, Engine, lock};
use crate::contract::*;
use anacrusis_core::{api, auth, config, paths};
use std::future::Future;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// The fixed callback ports of the two logins (see `anacrusis_core::auth` and `api`).
pub(super) const PLAYBACK_PORT: u16 = 8898;
pub(super) const WEB_PORT: u16 = 8888;
/// How long the user has to approve in the browser.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

/// Fails with a readable message when another program holds a callback port.
pub fn check_ports(ports: &[u16]) -> Result<(), String> {
    for port in ports {
        if let Err(e) = TcpListener::bind(("127.0.0.1", *port)) {
            return Err(if e.kind() == std::io::ErrorKind::AddrInUse {
                format!(
                    "Port {port} is in use, so Spotify's answer cannot be received. \
                     Quit whatever is using it (another sign-in, perhaps spot-tui) and try again."
                )
            } else {
                format!("Could not listen on port {port}: {e}")
            });
        }
    }
    Ok(())
}

/// librespot's callback listener waits forever; a request without a code ends
/// it, which frees the port.
pub fn abort_listeners(ports: &[u16]) {
    for port in ports {
        if let Ok(mut stream) = TcpStream::connect(("127.0.0.1", *port)) {
            let _ = stream.write_all(b"GET /cancelled HTTP/1.1\r\nHost: localhost\r\n\r\n");
        }
    }
}

/// Runs the sign-in, giving up (and freeing the ports) after `timeout`.
pub async fn within(
    timeout: Duration,
    ports: &[u16],
    work: impl Future<Output = Result<(), String>> + Send + 'static,
) -> Result<(), String> {
    let task = tokio::spawn(work);
    match tokio::time::timeout(timeout, task).await {
        Ok(Ok(result)) => result,
        Ok(Err(e)) => Err(format!("Sign-in stopped unexpectedly: {e}")),
        Err(_) => {
            abort_listeners(ports);
            Err("Sign-in timed out waiting for the browser. Try again.".into())
        }
    }
}

fn step_message(step: usize, steps: usize) -> String {
    format!("Approve Anacrusis in your browser (step {step} of {steps})")
}

impl Engine {
    /// Picks up a client ID added to config.toml since launch.
    fn reload_client_id(&self) -> bool {
        if lock(&self.model).auth.has_client_id {
            return true;
        }
        let Some(id) = config::load().spotify_client_id() else {
            return false;
        };
        api::set_client_id(id);
        lock(&self.model).auth.has_client_id = true;
        true
    }

    pub fn auth_status(&self) -> AuthStatus {
        if self.reload_client_id() && auth::is_signed_in() {
            let wake = {
                let mut model = lock(&self.model);
                let wake = model.auth.state == AuthState::SignedOut;
                if wake {
                    model.auth.state = AuthState::SignedIn;
                    model.auth.message = None;
                }
                wake
            };
            if wake {
                let _ = self.control.send(Control::Wake);
                self.emit_auth();
            }
        }
        lock(&self.model).auth.clone()
    }

    pub async fn sign_in(self: &Arc<Self>) -> Result<(), BackendError> {
        if !self.reload_client_id() {
            return Err(BackendError::new(
                ErrorCode::NoClientId,
                "Add your Spotify client ID first",
            ));
        }
        if self.auth_status().state == AuthState::SignedIn {
            return Ok(());
        }
        if self.signing_in.swap(true, Ordering::SeqCst) {
            return Err(BackendError::new(
                ErrorCode::Internal,
                "Sign-in is already waiting for your browser",
            ));
        }
        let result = self.run_sign_in().await;
        self.signing_in.store(false, Ordering::SeqCst);
        match result {
            Ok(()) => {
                self.set_auth(AuthState::SignedIn, None);
                let _ = self.control.send(Control::Wake);
                self.library_changed(LibraryKind::Playlists, None);
                let engine = self.clone();
                tokio::task::spawn_blocking(move || engine.load_user());
                Ok(())
            }
            Err(e) => {
                log::warn!("sign-in failed: {e}");
                self.set_auth(AuthState::SignedOut, Some(e.clone()));
                Err(BackendError::new(ErrorCode::NotSignedIn, e))
            }
        }
    }

    async fn run_sign_in(self: &Arc<Self>) -> Result<(), String> {
        let playback_stored = paths::librespot_cache().join("credentials.json");
        let mut ports = Vec::new();
        if !playback_stored.is_file() {
            ports.push(PLAYBACK_PORT);
        }
        if !api::token_cache_path().is_file() {
            ports.push(WEB_PORT);
        }
        check_ports(&ports)?;
        let steps = ports.len();
        self.set_auth(AuthState::SigningIn, Some(step_message(1, steps)));
        // The first login's file appearing means the second has started.
        let progress = (steps == 2).then(|| {
            let engine = self.clone();
            tokio::spawn(async move {
                while !playback_stored.is_file() {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                if engine.signing_in.load(Ordering::SeqCst) {
                    engine.set_auth(AuthState::SigningIn, Some(step_message(2, 2)));
                }
            })
        });
        let result = within(SIGN_IN_TIMEOUT, &ports, auth::sign_in()).await;
        if let Some(progress) = progress {
            progress.abort();
        }
        result
    }

    pub async fn sign_out(self: &Arc<Self>) -> Result<(), BackendError> {
        if self.signing_in.load(Ordering::SeqCst) {
            abort_listeners(&[PLAYBACK_PORT, WEB_PORT]);
        }
        // The session goes first, or a late reconnect could write the
        // credentials back.
        lock(&self.model).auth.state = AuthState::SignedOut;
        let (done, stopped) = tokio::sync::oneshot::channel();
        if self.control.send(Control::Stop(done)).is_ok() {
            let _ = tokio::time::timeout(Duration::from_secs(5), stopped).await;
        }
        // Its pairing is a login too.
        if let Err(e) = self.backup.remove() {
            log::warn!("could not remove the backup player: {}", e.message);
        }
        self.web.tokens.revoke(auth::sign_out);
        if auth::is_signed_in() {
            log::warn!("a stored login reappeared after sign-out, removing it again");
            auth::sign_out();
        }
        self.forget_account();
        Ok(())
    }

    /// Drops everything about the account and tells the UI.
    pub(crate) fn forget_account(&self) {
        self.web.tokens.forget();
        *lock(&self.user) = None;
        lock(&self.mixes).clear();
        self.store(|stored| stored.mixes.clear());
        lock(&self.model).reset_account();
        self.clear_media();
        self.set_auth(AuthState::SignedOut, None);
        self.emit_playback();
        self.emit_queue();
        self.emit_lyrics();
        self.library_changed(LibraryKind::Playlists, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_port_is_reported_by_number() {
        let held = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = held.local_addr().unwrap().port();
        let message = check_ports(&[port]).unwrap_err();
        assert!(
            message.contains(&port.to_string()) && message.contains("in use"),
            "{message}"
        );
        drop(held);
        assert!(check_ports(&[port]).is_ok());
        assert!(check_ports(&[]).is_ok());
    }

    #[tokio::test]
    async fn an_abandoned_browser_login_times_out_and_unblocks_its_listener() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = std::thread::spawn(move || listener.accept().is_ok());
        let forever = std::future::pending();
        let error = within(Duration::from_millis(20), &[port], forever)
            .await
            .unwrap_err();
        assert!(error.contains("timed out"), "{error}");
        assert!(accepted.join().unwrap());
    }
}
