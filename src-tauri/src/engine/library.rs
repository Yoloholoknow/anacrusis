//! Library, catalogue and search reads; library writes; lyrics and settings.

use super::web::{self, Web};
use super::{Engine, internal, lock, map};
use crate::contract::*;
use anacrusis_core::{api, paths, pins};
use serde_json::{Value, json};
use std::sync::Arc;

type Reply<T> = Result<T, BackendError>;

/// Spotify's page cap for library lists, and the lower one developer-mode apps
/// get for catalogue lists and search.
const LIBRARY_PAGE: u32 = 50;
const CATALOGUE_PAGE: u32 = 10;
/// How many URIs one `contains` request takes.
const CONTAINS_BATCH: usize = 40;
const MAX_ITEMS: u32 = 2000;
pub const MAX_MIXES: usize = 12;

/// The id of a `spotify:<kind>:<id>` URI. Anything else is refused, so a URI
/// never reaches a request path unchecked.
pub fn id_of<'a>(uri: &'a str, kind: &str) -> Reply<&'a str> {
    uri.strip_prefix("spotify:")
        .and_then(|rest| rest.strip_prefix(kind))
        .and_then(|rest| rest.strip_prefix(':'))
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
        .ok_or_else(|| BackendError::new(ErrorCode::NotFound, format!("Not a {kind}: {uri}")))
}

fn page_of<T>(items: Vec<T>, offset: u32, limit: u32, total: u32) -> Page<T> {
    Page {
        items,
        offset,
        limit,
        total,
    }
}

impl Web {
    /// Whether each URI is in the library; `None` when Spotify would not say.
    pub fn contains(&self, uris: &[String]) -> Option<Vec<bool>> {
        let mut saved = Vec::with_capacity(uris.len());
        for batch in uris.chunks(CONTAINS_BATCH) {
            let joined = batch.join(",");
            let answer = self
                .get("/me/library/contains", &[("uris", &joined)])
                .ok()?;
            let answer = answer.as_array()?;
            if answer.len() != batch.len() {
                return None;
            }
            saved.extend(answer.iter().map(|v| v.as_bool() == Some(true)));
        }
        Some(saved)
    }

    /// Sets `liked` on the tracks that have a library URI.
    fn mark_liked(&self, tracks: &mut [Track]) {
        let uris: Vec<String> = tracks
            .iter()
            .filter(|t| t.playable)
            .map(|t| t.uri.clone())
            .collect();
        if let Some(saved) = self.contains(&uris) {
            let mut saved = saved.into_iter();
            for track in tracks.iter_mut().filter(|t| t.playable) {
                track.liked = saved.next();
            }
        }
    }

    fn one_saved(&self, uri: &str) -> Option<bool> {
        self.contains(&[uri.to_string()])?.first().copied()
    }
}

/// The signed-in user's playlists, from `offset`.
fn playlists(engine: &Engine, offset: u32, limit: u32) -> Reply<Page<Playlist>> {
    let me = engine.load_user().map(|u| u.0).unwrap_or_default();
    let (items, total) = engine
        .web
        .page("/me/playlists", &[], offset, limit, LIBRARY_PAGE)?;
    let pinned = pins::load("playlists");
    let items = items
        .iter()
        .filter_map(|v| {
            let is_pinned = v["uri"].as_str().is_some_and(|u| pinned.contains(u));
            map::playlist(v, &me, true, is_pinned)
        })
        .collect();
    Ok(page_of(items, offset, limit, total))
}

fn saved_albums(web: &Web, offset: u32, limit: u32) -> Reply<Page<Album>> {
    let (items, total) = web.page("/me/albums", &[], offset, limit, LIBRARY_PAGE)?;
    let items = items
        .iter()
        .filter_map(|v| map::album(&v["album"]))
        .map(|mut a| {
            a.saved = Some(true);
            a
        })
        .collect();
    Ok(page_of(items, offset, limit, total))
}

/// Followed artists page by cursor, so the whole list is read and sliced.
fn followed_artists(web: &Web, offset: u32, limit: u32) -> Reply<Page<Artist>> {
    let mut all = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let mut query = vec![("type", "artist"), ("limit", "50")];
        if let Some(after) = &after {
            query.push(("after", after));
        }
        let answer = web.get("/me/following", &query)?;
        let page = &answer["artists"];
        all.extend(
            map::list(&page["items"])
                .iter()
                .filter_map(map::artist)
                .map(|mut a| {
                    a.followed = Some(true);
                    a
                }),
        );
        after = page["cursors"]["after"].as_str().map(str::to_string);
        if after.is_none() || all.len() as u32 >= MAX_ITEMS {
            break;
        }
    }
    let total = all.len() as u32;
    let items = all
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .collect();
    Ok(page_of(items, offset, limit, total))
}

/// Stands in for a row Spotify will not describe, so the others keep theirs.
pub(super) fn unavailable() -> Track {
    Track {
        uri: String::new(),
        title: "Unavailable".into(),
        artists: Vec::new(),
        album: AlbumRef {
            uri: String::new(),
            name: String::new(),
        },
        duration_ms: 0,
        cover_url: None,
        explicit: false,
        playable: false,
        liked: None,
        added_at: None,
    }
}

fn playlist_tracks(web: &Web, uri: &str, offset: u32, limit: u32) -> Reply<Page<Track>> {
    let id = id_of(uri, "playlist")?;
    let (items, total) = web.page(
        &format!("/playlists/{id}/items"),
        &[],
        offset,
        limit,
        LIBRARY_PAGE,
    )?;
    // Every entry keeps its row, so reorder indices match Spotify's.
    let mut tracks: Vec<Track> = items
        .iter()
        .map(|v| map::entry(v).unwrap_or_else(unavailable))
        .collect();
    web.mark_liked(&mut tracks);
    Ok(page_of(tracks, offset, limit, total))
}

/// Spotify answers "forbidden" or "not found" for what a developer-mode app
/// may not read.
fn refused(error: &BackendError) -> bool {
    matches!(error.code, ErrorCode::Forbidden | ErrorCode::NotFound)
}

/// A playlist's rows: from the Web API, or over the librespot session when it
/// refuses, as it does for Spotify's own playlists and mixes. Blocking.
fn playlist_rows(engine: &Engine, uri: &str, offset: u32, limit: u32) -> Reply<Page<Track>> {
    let error = match playlist_tracks(&engine.web, uri, offset, limit) {
        Err(error) if refused(&error) => error,
        answer => return answer,
    };
    let Some(live) = lock(&engine.live).clone() else {
        return Err(error);
    };
    id_of(uri, "playlist")?;
    let (mut tracks, total) = tokio::runtime::Handle::current()
        .block_on(internal::playlist_page(&live.session, uri, offset, limit))?;
    engine.web.mark_liked(&mut tracks);
    Ok(page_of(tracks, offset, limit, total))
}

/// A mix's name and cover, fetched once.
fn mix(engine: &Engine, uri: &str, me: &str) -> Option<Playlist> {
    if let Some(known) = lock(&engine.mixes).get(uri) {
        return Some(known.clone());
    }
    let id = id_of(uri, "playlist").ok()?;
    let answer = engine.web.get(&format!("/playlists/{id}"), &[]).ok()?;
    let found = map::playlist(&answer, me, false, false)?;
    lock(&engine.mixes).insert(uri.to_string(), found.clone());
    Some(found)
}

/// Mixes played lately first, then the ones saved to the library.
fn mixes(engine: &Engine, saved: &[String]) -> Vec<Playlist> {
    let me = engine.load_user().map(|u| u.0).unwrap_or_default();
    let recent = engine
        .web
        .get("/me/player/recently-played", &[("limit", "50")])
        .unwrap_or_default();
    let recent = map::list(&recent["items"])
        .iter()
        .filter_map(|v| v["context"]["uri"].as_str())
        .filter_map(internal::mix_of);
    let mut uris = lock(&engine.stored).mixes.clone();
    for uri in saved.iter().map(String::as_str).chain(recent) {
        if !uris.iter().any(|u| u == uri) {
            uris.push(uri.to_string());
        }
    }
    uris.truncate(MAX_MIXES);
    let pinned = pins::load("playlists");
    uris.iter()
        .filter_map(|uri| mix(engine, uri, &me))
        .map(|mut p| {
            p.followed = saved.contains(&p.uri);
            p.pinned = pinned.contains(&p.uri);
            p
        })
        .collect()
}

fn search_query(web: &Web, query: &str, kinds: &str) -> Reply<Value> {
    web.get("/search", &[("q", query), ("type", kinds), ("limit", "10")])
}

fn found_tracks(answer: &Value) -> Vec<Track> {
    map::list(&answer["tracks"]["items"])
        .iter()
        .filter_map(map::track)
        .collect()
}

impl Engine {
    /// A signed-in read, off the async threads.
    async fn read<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Engine) -> Reply<T> + Send + 'static,
    ) -> Reply<T> {
        self.require_sign_in()?;
        self.blocking(work).await
    }

    pub async fn get_home(self: &Arc<Self>) -> Reply<HomeData> {
        self.require_sign_in()?;
        let recent = self.read(|e| {
            let answer = e
                .web
                .get("/me/player/recently-played", &[("limit", "30")])?;
            let mut tracks: Vec<Track> = map::list(&answer["items"])
                .iter()
                .filter_map(|v| map::track(&v["track"]))
                .collect();
            let mut seen = std::collections::HashSet::new();
            tracks.retain(|t| seen.insert(t.uri.clone()));
            e.web.mark_liked(&mut tracks);
            Ok(tracks)
        });
        let top_tracks = self.read(|e| {
            let answer = e.web.get("/me/top/tracks", &[("limit", "20")])?;
            let mut tracks: Vec<Track> = map::list(&answer["items"])
                .iter()
                .filter_map(map::track)
                .collect();
            e.web.mark_liked(&mut tracks);
            Ok(tracks)
        });
        let top_artists = self.read(|e| {
            let answer = e.web.get("/me/top/artists", &[("limit", "12")])?;
            Ok(map::list(&answer["items"])
                .iter()
                .filter_map(map::artist)
                .collect::<Vec<_>>())
        });
        let playlists = self.read(|e| playlists(e, 0, 12).map(|p| p.items));
        let albums = self.read(|e| saved_albums(&e.web, 0, 12).map(|p| p.items));
        let (recent, top_tracks, top_artists, playlists, albums) =
            tokio::join!(recent, top_tracks, top_artists, playlists, albums);
        // One missing shelf is fine; all of them missing is a failure.
        if let (Err(e), Err(_), Err(_), Err(_), Err(_)) =
            (&recent, &top_tracks, &top_artists, &playlists, &albums)
        {
            return Err(e.clone());
        }
        Ok(HomeData {
            recently_played: recent.unwrap_or_default(),
            top_tracks: top_tracks.unwrap_or_default(),
            top_artists: top_artists.unwrap_or_default(),
            playlists: playlists.unwrap_or_default(),
            albums: albums.unwrap_or_default(),
        })
    }

    pub async fn get_liked_tracks(self: &Arc<Self>, offset: u32, limit: u32) -> Reply<Page<Track>> {
        self.read(move |e| {
            let (items, total) = e.web.page("/me/tracks", &[], offset, limit, LIBRARY_PAGE)?;
            let items = items
                .iter()
                .map(|v| map::entry(v).unwrap_or_else(unavailable))
                .map(|mut t| {
                    t.liked = (!t.uri.is_empty()).then_some(true);
                    t
                })
                .collect();
            Ok(page_of(items, offset, limit, total))
        })
        .await
    }

    pub async fn get_saved_albums(self: &Arc<Self>, offset: u32, limit: u32) -> Reply<Page<Album>> {
        self.read(move |e| saved_albums(&e.web, offset, limit))
            .await
    }

    pub async fn get_followed_artists(
        self: &Arc<Self>,
        offset: u32,
        limit: u32,
    ) -> Reply<Page<Artist>> {
        self.read(move |e| followed_artists(&e.web, offset, limit))
            .await
    }

    pub async fn get_playlists(self: &Arc<Self>, offset: u32, limit: u32) -> Reply<Page<Playlist>> {
        self.read(move |e| playlists(e, offset, limit)).await
    }

    pub async fn get_mixes(self: &Arc<Self>) -> Reply<Vec<Playlist>> {
        self.require_sign_in()?;
        let live = lock(&self.live).clone();
        let saved = match live {
            Some(live) => internal::saved_mixes(&live.session).await,
            None => Vec::new(),
        };
        self.read(move |e| Ok(mixes(e, &saved))).await
    }

    pub async fn get_playlist(self: &Arc<Self>, uri: String) -> Reply<PlaylistDetail> {
        self.read(move |e| {
            let id = id_of(&uri, "playlist")?;
            let me = e.load_user().map(|u| u.0).unwrap_or_default();
            let v = e.web.get(&format!("/playlists/{id}"), &[])?;
            let mine = v["owner"]["id"].as_str() == Some(me.as_str());
            let followed = e.web.one_saved(&uri).unwrap_or(mine);
            let pinned = pins::load("playlists").contains(&uri);
            let mut playlist = map::playlist(&v, &me, followed, pinned)
                .ok_or_else(|| BackendError::new(ErrorCode::NotFound, "Playlist not found"))?;
            // If neither route can read the songs, the header still loads and
            // the UI's own request for the rows reports why.
            let tracks = match playlist_rows(e, &uri, 0, 100) {
                Err(error) if refused(&error) => page_of(Vec::new(), 0, 100, 0),
                other => other?,
            };
            // The Web API counts nothing for a playlist it will not list.
            if playlist.track_count == 0 {
                playlist.track_count = tracks.total;
            }
            Ok(PlaylistDetail { playlist, tracks })
        })
        .await
    }

    pub async fn get_playlist_tracks(
        self: &Arc<Self>,
        uri: String,
        offset: u32,
        limit: u32,
    ) -> Reply<Page<Track>> {
        self.read(move |e| playlist_rows(e, &uri, offset, limit))
            .await
    }

    pub async fn get_album(self: &Arc<Self>, uri: String) -> Reply<AlbumDetail> {
        self.read(move |e| {
            let id = id_of(&uri, "album")?;
            let v = e.web.get(&format!("/albums/{id}"), &[])?;
            let mut album = map::album(&v)
                .ok_or_else(|| BackendError::new(ErrorCode::NotFound, "Album not found"))?;
            album.saved = e.web.one_saved(&uri);
            let mut items = map::list(&v["tracks"]["items"]).to_vec();
            let total = v["tracks"]["total"].as_u64().unwrap_or(0) as u32;
            if total > items.len() as u32 {
                let have = items.len() as u32;
                let (more, _) = e.web.page(
                    &format!("/albums/{id}/tracks"),
                    &[],
                    have,
                    total.min(MAX_ITEMS) - have,
                    CATALOGUE_PAGE,
                )?;
                items.extend(more);
            }
            // An album's own tracks carry no album object.
            let mut tracks: Vec<Track> = items
                .iter()
                .filter_map(map::track)
                .map(|mut t| {
                    t.album = AlbumRef {
                        uri: album.uri.clone(),
                        name: album.name.clone(),
                    };
                    t.cover_url = album.cover_url.clone();
                    t
                })
                .collect();
            e.web.mark_liked(&mut tracks);
            Ok(AlbumDetail { album, tracks })
        })
        .await
    }

    pub async fn get_artist(self: &Arc<Self>, uri: String) -> Reply<ArtistDetail> {
        self.read(move |e| {
            let id = id_of(&uri, "artist")?;
            let v = e.web.get(&format!("/artists/{id}"), &[])?;
            let mut artist = map::artist(&v)
                .ok_or_else(|| BackendError::new(ErrorCode::NotFound, "Artist not found"))?;
            artist.followed = e.web.one_saved(&uri);
            let genres = map::list(&v["genres"])
                .iter()
                .filter_map(|g| g.as_str().map(str::to_string))
                .collect();
            let (albums, _) = e.web.page(
                &format!("/artists/{id}/albums"),
                &[("include_groups", "album,single,compilation")],
                0,
                50,
                CATALOGUE_PAGE,
            )?;
            // Spotify removed the top-tracks endpoint. librespot still has the
            // list; failing that, a search by name kept to this artist.
            let listed = lock(&e.live).clone().and_then(|live| {
                tokio::runtime::Handle::current()
                    .block_on(internal::top_tracks(&live.session, &uri))
            });
            let mut top_tracks = listed.filter(|t| !t.is_empty()).unwrap_or_else(|| {
                let query = format!("artist:\"{}\"", artist.name.replace('"', ""));
                let mut found = search_query(&e.web, &query, "track")
                    .map(|a| found_tracks(&a))
                    .unwrap_or_default();
                found.retain(|t| t.artists.iter().any(|a| a.uri == uri));
                found
            });
            e.web.mark_liked(&mut top_tracks);
            Ok(ArtistDetail {
                artist,
                genres,
                top_tracks,
                albums: albums.iter().filter_map(map::album).collect(),
            })
        })
        .await
    }

    pub async fn search(self: &Arc<Self>, query: String) -> Reply<SearchResults> {
        self.read(move |e| {
            let query = query.trim();
            if query.is_empty() {
                return Ok(SearchResults {
                    tracks: Vec::new(),
                    albums: Vec::new(),
                    artists: Vec::new(),
                    playlists: Vec::new(),
                });
            }
            let answer = search_query(&e.web, query, "track,album,artist,playlist")?;
            let me = e.load_user().map(|u| u.0).unwrap_or_default();
            let pinned = pins::load("playlists");
            let mut tracks = found_tracks(&answer);
            e.web.mark_liked(&mut tracks);
            let mut playlists: Vec<Playlist> = map::list(&answer["playlists"]["items"])
                .iter()
                .filter_map(|v| {
                    let is_pinned = v["uri"].as_str().is_some_and(|u| pinned.contains(u));
                    map::playlist(v, &me, false, is_pinned)
                })
                .collect();
            let uris: Vec<String> = playlists.iter().map(|p| p.uri.clone()).collect();
            if let Some(saved) = e.web.contains(&uris) {
                for (playlist, saved) in playlists.iter_mut().zip(saved) {
                    playlist.followed = saved;
                }
            }
            Ok(SearchResults {
                tracks,
                albums: map::list(&answer["albums"]["items"])
                    .iter()
                    .filter_map(map::album)
                    .collect(),
                artists: map::list(&answer["artists"]["items"])
                    .iter()
                    .filter_map(map::artist)
                    .collect(),
                playlists,
            })
        })
        .await
    }

    pub async fn create_playlist(self: &Arc<Self>, name: String) -> Reply<Playlist> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        let made = api::playlists::create_playlist(&client, &name)
            .await
            .map_err(web::text_error)?;
        self.library_changed(LibraryKind::Playlists, None);
        let owner = lock(&self.user)
            .as_ref()
            .map(|u| u.1.clone())
            .unwrap_or_default();
        Ok(Playlist {
            uri: made.uri,
            name: made.name,
            description: String::new(),
            owner,
            track_count: 0,
            cover_url: None,
            editable: true,
            followed: true,
            pinned: false,
        })
    }

    pub async fn rename_playlist(self: &Arc<Self>, uri: String, name: String) -> Reply<()> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        api::playlists::rename_playlist(&client, &uri, &name)
            .await
            .map_err(web::text_error)?;
        self.library_changed(LibraryKind::Playlists, None);
        self.library_changed(LibraryKind::Playlist, Some(uri));
        Ok(())
    }

    pub async fn delete_playlist(self: &Arc<Self>, uri: String) -> Reply<()> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        api::playlists::delete_playlist(&client, &uri)
            .await
            .map_err(web::text_error)?;
        self.library_changed(LibraryKind::Playlists, None);
        Ok(())
    }

    pub async fn add_to_playlist(
        self: &Arc<Self>,
        uri: String,
        track_uris: Vec<String>,
    ) -> Reply<()> {
        let changed = uri.clone();
        self.read(move |e| {
            let id = id_of(&uri, "playlist")?;
            for batch in track_uris.chunks(100) {
                e.web.request(
                    "POST",
                    &format!("/playlists/{id}/items"),
                    &[],
                    Some(&json!({ "uris": batch })),
                )?;
            }
            Ok(())
        })
        .await?;
        self.library_changed(LibraryKind::Playlist, Some(changed));
        Ok(())
    }

    pub async fn remove_from_playlist(
        self: &Arc<Self>,
        uri: String,
        track_uris: Vec<String>,
    ) -> Reply<()> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        for track in &track_uris {
            api::playlists::remove_track(&client, &uri, track)
                .await
                .map_err(web::text_error)?;
        }
        self.library_changed(LibraryKind::Playlist, Some(uri));
        Ok(())
    }

    pub async fn reorder_playlist(self: &Arc<Self>, uri: String, from: u32, to: u32) -> Reply<()> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        api::playlists::reorder_track(&client, &uri, from as usize, to as usize)
            .await
            .map_err(web::text_error)?;
        self.library_changed(LibraryKind::Playlist, Some(uri));
        Ok(())
    }

    pub async fn set_liked(self: &Arc<Self>, uri: String, liked: bool) -> Reply<()> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        if liked {
            api::library::like_track(&client, &uri).await
        } else {
            api::library::unlike_track(&client, &uri).await
        }
        .map_err(web::text_error)?;
        let current = {
            let mut model = lock(&self.model);
            model.amend_local_track(&uri, |track, _| track.liked = Some(liked));
            match model.playback.track.as_mut().filter(|t| t.uri == uri) {
                Some(track) => {
                    track.liked = Some(liked);
                    model.queue.current = model.playback.track.clone();
                    true
                }
                None => false,
            }
        };
        if current {
            self.emit_playback();
            self.emit_queue();
        }
        self.library_changed(LibraryKind::Liked, Some(uri));
        Ok(())
    }

    pub async fn set_album_saved(self: &Arc<Self>, uri: String, saved: bool) -> Reply<()> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        if saved {
            api::library::save_album(&client, &uri).await
        } else {
            api::library::unsave_album(&client, &uri).await
        }
        .map_err(web::text_error)?;
        self.library_changed(LibraryKind::Albums, Some(uri));
        Ok(())
    }

    pub async fn set_artist_followed(self: &Arc<Self>, uri: String, followed: bool) -> Reply<()> {
        self.require_sign_in()?;
        let client = self.api_client().await?;
        if followed {
            api::library::follow_artist(&client, &uri).await
        } else {
            api::library::unfollow_artist(&client, &uri).await
        }
        .map_err(web::text_error)?;
        self.library_changed(LibraryKind::Artists, Some(uri));
        Ok(())
    }

    pub async fn set_playlist_followed(self: &Arc<Self>, uri: String, followed: bool) -> Reply<()> {
        let changed = uri.clone();
        self.read(move |e| {
            id_of(&uri, "playlist")?;
            let method = if followed { "PUT" } else { "DELETE" };
            e.web
                .request(method, "/me/library", &[("uris", &uri)], None)
                .map(drop)
        })
        .await?;
        self.library_changed(LibraryKind::Playlists, Some(changed));
        Ok(())
    }

    /// Pins are local, shared with the terminal app.
    pub fn set_pinned(&self, kind: PinKind, uri: String, pinned: bool) {
        let (name, changed) = match kind {
            PinKind::Playlist => ("playlists", LibraryKind::Playlists),
            PinKind::Track => ("tracks", LibraryKind::Liked),
        };
        let mut set = pins::load(name);
        if set.contains(&uri) != pinned {
            pins::toggle_in_place(&mut set, &uri);
            pins::save(name, &set);
        }
        self.emit_settings();
        self.library_changed(changed, Some(uri));
    }

    pub async fn reload_lyrics(self: &Arc<Self>) -> Reply<()> {
        let uri = {
            let model = lock(&self.model);
            model.playback.track.as_ref().map(|t| t.uri.clone())
        };
        let Some(uri) = uri else { return Ok(()) };
        anacrusis_core::lyrics::forget(&paths::cache_dir(), &uri);
        let generation = lock(&self.model).restart_lyrics();
        if let Some(generation) = generation {
            self.emit_lyrics();
            self.fetch_lyrics_later(generation);
        }
        Ok(())
    }

    pub fn set_lyrics_offset(&self, uri: String, offset_ms: i64) {
        self.store(|s| {
            if offset_ms == 0 {
                s.lyrics_offsets.remove(&uri);
            } else {
                s.lyrics_offsets.insert(uri.clone(), offset_ms);
            }
        });
        let current = {
            let mut model = lock(&self.model);
            model.amend_local_track(&uri, |_, offset| *offset = offset_ms);
            let current = model.lyrics.track_uri.as_deref() == Some(uri.as_str());
            if current {
                model.lyrics.offset_ms = offset_ms;
            }
            current
        };
        self.emit_settings();
        if current {
            self.emit_lyrics();
        }
    }

    pub async fn update_settings(self: &Arc<Self>, patch: SettingsPatch) -> Reply<Settings> {
        self.store(|s| {
            if let Some(view) = patch.last_view {
                s.last_view = view;
            }
            if let Some(romanize) = patch.romanize {
                s.romanize = Some(romanize);
            }
            if let Some(levelling) = patch.levelling {
                s.levelling = levelling;
                anacrusis_core::player::set_levelling(levelling);
            }
            if let Some(lossless) = patch.lossless {
                s.lossless = lossless;
            }
        });
        if patch.lossless == Some(true) {
            self.start_lossless();
        }
        match patch.volume {
            // Not an error while offline or signed out: it is remembered.
            Some(volume) => {
                if self.set_volume(volume).await.is_err() {
                    self.emit_settings();
                }
            }
            None => self.emit_settings(),
        }
        Ok(self.settings())
    }

    /// Everything the UI shows at startup.
    pub fn snapshot(&self) -> Snapshot {
        let settings = self.settings();
        let model = lock(&self.model);
        let mut playback = model.playback.clone();
        playback.position = model.position_at(super::unix_ms());
        Snapshot {
            auth: model.auth.clone(),
            connection: model.connection.clone(),
            playback,
            queue: model.queue.clone(),
            lyrics: model.lyrics.clone(),
            settings,
        }
    }
}
