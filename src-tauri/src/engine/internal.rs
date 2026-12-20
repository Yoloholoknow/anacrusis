//! What the Web API refuses a developer-mode app, read over the librespot
//! session instead: the songs of Spotify's own playlists and mixes, which of
//! those are saved, and an artist's top songs. All read-only.

use crate::contract::*;
use librespot_core::session::Session;
use librespot_core::{FileId, SpotifyUri};
use librespot_metadata::{Artist, Metadata, Playlist, Track as SongData};
use librespot_protocol::playlist4_external::SelectedListContent;
use protobuf::Message;
use std::time::Duration;
use tokio::task::JoinSet;

/// Every playlist Spotify makes (editorial and per-listener) starts like this.
const SPOTIFY_MADE: &str = "spotify:playlist:37i9dQZF1";
/// The DJ is saved like a playlist but has no songs to list.
const DJ: &str = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";
/// Metadata requests in flight at once.
const AT_ONCE: usize = 10;
const TIMEOUT: Duration = Duration::from_secs(15);

/// The playlist a playback context names, if Spotify made it. Contexts carry
/// a `?sessionId=…` tail that is not part of the URI.
pub fn mix_of(context: &str) -> Option<&str> {
    let uri = context.split('?').next()?;
    (uri.starts_with(SPOTIFY_MADE)
        && uri != DJ
        && uri["spotify:playlist:".len()..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric()))
    .then_some(uri)
}

fn gone(what: &str, error: impl std::fmt::Display) -> BackendError {
    log::warn!("librespot could not read {what}: {error}");
    BackendError::new(
        ErrorCode::NotFound,
        format!("Spotify would not open {what}"),
    )
}

/// The songs of a playlist from `offset`, and how many it has in all.
pub async fn playlist_page(
    session: &Session,
    uri: &str,
    offset: u32,
    limit: u32,
) -> Result<(Vec<Track>, u32), BackendError> {
    let parsed = SpotifyUri::from_uri(uri).map_err(|e| gone("this playlist", e))?;
    let playlist = tokio::time::timeout(TIMEOUT, Playlist::get(session, &parsed))
        .await
        .map_err(|e| gone("this playlist", e))?
        .map_err(|e| gone("this playlist", e))?;
    let songs: Vec<SpotifyUri> = playlist.tracks().cloned().collect();
    let total = songs.len() as u32;
    let wanted = songs
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .collect();
    Ok((describe(session, wanted).await, total))
}

/// The artist's top songs where the account is.
pub async fn top_tracks(session: &Session, artist: &str) -> Option<Vec<Track>> {
    let uri = SpotifyUri::from_uri(artist).ok()?;
    let artist = tokio::time::timeout(TIMEOUT, Artist::get(session, &uri))
        .await
        .ok()?
        .inspect_err(|e| log::info!("librespot: no artist: {e}"))
        .ok()?;
    let mut songs = artist.top_tracks.for_country(&session.country()).0;
    songs.truncate(10);
    Some(describe(session, songs).await)
}

/// The Spotify-made playlists in the account's library. The Web API leaves
/// them out of the playlist list.
pub async fn saved_mixes(session: &Session) -> Vec<String> {
    let listed = match tokio::time::timeout(TIMEOUT, session.spclient().get_rootlist(0, Some(500)))
        .await
    {
        Ok(Ok(bytes)) => SelectedListContent::parse_from_bytes(&bytes).map_err(|e| e.to_string()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    match listed {
        Ok(list) => list
            .contents
            .get_or_default()
            .items
            .iter()
            .filter_map(|item| mix_of(item.uri()).map(str::to_string))
            .collect(),
        Err(e) => {
            log::warn!("librespot: no library list: {e}");
            Vec::new()
        }
    }
}

/// One row per URI, in order. A song that cannot be described keeps its row,
/// so positions still match the playlist's.
async fn describe(session: &Session, uris: Vec<SpotifyUri>) -> Vec<Track> {
    let mut rows: Vec<Option<Track>> = uris.iter().map(|_| None).collect();
    let mut waiting = uris.iter().cloned().enumerate();
    let mut running = JoinSet::new();
    let image_url = session
        .get_user_attribute("image-url")
        .unwrap_or_else(|| "https://i.scdn.co/image/{file_id}".into());
    loop {
        while running.len() < AT_ONCE {
            let Some((at, uri)) = waiting.next() else {
                break;
            };
            let session = session.clone();
            running.spawn(async move {
                let song = tokio::time::timeout(TIMEOUT, SongData::get(&session, &uri)).await;
                (at, song.ok().and_then(Result::ok))
            });
        }
        let Some(done) = running.join_next().await else {
            break;
        };
        if let Ok((at, Some(song))) = done {
            rows[at] = Some(row(&uris[at], song, &image_url));
        }
    }
    rows.into_iter()
        .map(|r| r.unwrap_or_else(super::library::unavailable))
        .collect()
}

fn cover(id: &FileId, template: &str) -> Option<String> {
    let id = id.to_string();
    (!id.is_empty()).then(|| template.replace("{file_id}", &id))
}

fn row(uri: &SpotifyUri, song: SongData, image_url: &str) -> Track {
    Track {
        uri: uri.to_string(),
        title: song.name,
        artists: song
            .artists
            .iter()
            .map(|a| ArtistRef {
                uri: a.id.to_string(),
                name: a.name.clone(),
            })
            .collect(),
        cover_url: song
            .album
            .covers
            .iter()
            .max_by_key(|c| c.width * c.height)
            .and_then(|c| cover(&c.id, image_url)),
        album: AlbumRef {
            uri: song.album.id.to_string(),
            name: song.album.name,
        },
        duration_ms: song.duration.max(0) as u64,
        explicit: song.is_explicit,
        playable: true,
        liked: None,
        added_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_spotify_made_playlists_are_mixes() {
        let mix = "spotify:playlist:37i9dQZF1E39H1xSxc84VP";
        assert_eq!(mix_of(mix), Some(mix));
        assert_eq!(
            mix_of("spotify:playlist:37i9dQZF1E39H1xSxc84VP?sessionId=1&mode=enhanced"),
            Some(mix)
        );
        assert_eq!(mix_of("spotify:playlist:751KjSwM5MwtFqHHRvn1FL"), None);
        assert_eq!(mix_of("spotify:album:37i9dQZF1E39H1xSxc84VP"), None);
        assert_eq!(mix_of(DJ), None);
        assert_eq!(mix_of("spotify:playlist:37i9dQZF1/../x"), None);
    }
}
