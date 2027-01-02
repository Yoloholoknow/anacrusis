//! Spotify Connect tells every device when playback changes anywhere. Listening
//! to that means asking the Web API what another device is doing only when
//! something happened, instead of on a short timer.

use super::{Engine, lock};
use futures_util::{Stream, StreamExt};
use librespot_core::dealer::protocol::Message;
use librespot_core::session::Session;
use librespot_protocol::connect::ClusterUpdate;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Lets a burst of updates settle, and the Web API catch up with Connect.
const SETTLE: Duration = Duration::from_millis(700);
/// Between two requests caused by updates, however many arrive.
const APART: Duration = Duration::from_secs(3);

/// What the update says is on, to tell a Web API answer that lags behind.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Hint {
    pub uri: String,
    pub playing: bool,
}

pub(crate) type Updates = Pin<Box<dyn Stream<Item = Option<Hint>> + Send>>;

/// Every change to playback anywhere on the account. Empty if it cannot be
/// listened to, which leaves the timer to do the work.
pub(crate) fn updates(session: &Session) -> Updates {
    let heard = session.dealer().listen_for(
        "hm://connect-state/v1/cluster",
        Message::from_raw::<ClusterUpdate>,
    );
    match heard {
        Ok(stream) => Box::pin(stream.map(|update| update.ok().and_then(|u| hint(&u)))),
        Err(e) => {
            log::warn!("cannot follow other devices by push: {e}");
            Box::pin(futures_util::stream::empty())
        }
    }
}

fn hint(update: &ClusterUpdate) -> Option<Hint> {
    let state = update.cluster.as_ref()?.player_state.as_ref()?;
    let uri = state.track.as_ref()?.uri.clone();
    (!uri.is_empty()).then_some(Hint {
        uri,
        playing: state.is_playing && !state.is_paused,
    })
}

impl Engine {
    /// Something changed somewhere: ask once, shortly, what another device is
    /// doing. Updates arriving meanwhile are covered by that one request.
    pub(crate) fn connect_changed(self: &Arc<Self>, hint: Option<Hint>) {
        if !self.pushed.swap(true, Ordering::SeqCst) {
            log::info!("following other devices by Connect updates");
        }
        *lock(&self.hint) = hint;
        if self.push_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let engine = self.clone();
        tokio::spawn(async move {
            let since = lock(&engine.polled_at).map(|at| at.elapsed());
            let wait = since.map_or(SETTLE, |s| APART.saturating_sub(s).max(SETTLE));
            tokio::time::sleep(wait).await;
            engine.push_pending.store(false, Ordering::SeqCst);
            if !engine.follows_others() {
                return;
            }
            engine.poll_remote().await;
            // The Web API can lag behind Connect: look once more if it does.
            let hint = lock(&engine.hint).clone();
            if hint.is_some_and(|h| engine.lags(&h)) {
                tokio::time::sleep(APART).await;
                if engine.follows_others() {
                    engine.poll_remote().await;
                }
            }
        });
    }

    /// Signed in, not the player ourselves, and Spotify has not asked for quiet.
    fn follows_others(&self) -> bool {
        let model = lock(&self.model);
        model.auth.state == crate::contract::AuthState::SignedIn
            && !model.playing_here()
            && !self.web.cooling()
    }

    /// Whether what is shown for another device differs from what Connect said.
    fn lags(&self, hint: &Hint) -> bool {
        let model = lock(&self.model);
        model.remote
            && (model.playback.position.playing != hint.playing
                || model
                    .playback
                    .track
                    .as_ref()
                    .is_some_and(|t| t.uri != hint.uri))
    }
}
