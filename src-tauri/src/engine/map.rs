//! Web API JSON to the UI's types. Lenient on purpose: Spotify omits and
//! renames fields between app modes, so a missing one costs that field, not
//! the whole list.

use super::model::Remote;
use crate::contract::*;
use serde_json::Value;

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

fn number(v: &Value) -> u32 {
    v.as_u64().unwrap_or(0).min(u32::MAX as u64) as u32
}

/// The first image is the largest.
fn cover(v: &Value) -> Option<String> {
    v["images"][0]["url"].as_str().map(str::to_string)
}

/// The array at `key`, or nothing.
pub fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn artist_refs(v: &Value) -> Vec<ArtistRef> {
    list(v)
        .iter()
        .map(|a| ArtistRef {
            uri: text(a, "uri"),
            name: text(a, "name"),
        })
        .collect()
}

/// A track object. Local files and podcast episodes are kept but unplayable,
/// so row numbers still match the playlist's own positions.
pub fn track(v: &Value) -> Option<Track> {
    let uri = v["uri"].as_str()?;
    let album = &v["album"];
    Some(Track {
        uri: uri.to_string(),
        title: text(v, "name"),
        artists: artist_refs(&v["artists"]),
        album: AlbumRef {
            uri: text(album, "uri"),
            name: text(album, "name"),
        },
        duration_ms: v["duration_ms"].as_u64().unwrap_or(0),
        // A podcast episode has its own images and no album.
        cover_url: cover(album).or_else(|| cover(v)),
        explicit: v["explicit"].as_bool().unwrap_or(false),
        playable: uri.starts_with("spotify:track:") && v["is_playable"].as_bool() != Some(false),
        liked: None,
        added_at: None,
    })
}

/// A liked-songs or playlist entry: `{added_at, track}` or `{added_at, item}`.
pub fn entry(v: &Value) -> Option<Track> {
    let inner = if v["item"].is_object() {
        &v["item"]
    } else {
        &v["track"]
    };
    let mut track = track(inner)?;
    track.added_at = v["added_at"].as_str().map(str::to_string);
    Some(track)
}

pub fn album(v: &Value) -> Option<Album> {
    Some(Album {
        uri: v["uri"].as_str()?.to_string(),
        name: text(v, "name"),
        artists: artist_refs(&v["artists"]),
        cover_url: cover(v),
        year: v["release_date"]
            .as_str()
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse().ok()),
        track_count: v["total_tracks"].as_u64().map(|n| n as u32),
        saved: None,
    })
}

pub fn artist(v: &Value) -> Option<Artist> {
    Some(Artist {
        uri: v["uri"].as_str()?.to_string(),
        name: text(v, "name"),
        cover_url: cover(v),
        followed: None,
    })
}

/// Playlist descriptions arrive HTML-escaped.
fn unescape(s: &str) -> String {
    s.replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&#x2F;", "/")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// `me` is the signed-in user's id. `followed` and `pinned` are the caller's
/// knowledge, not part of the object.
pub fn playlist(v: &Value, me: &str, followed: bool, pinned: bool) -> Option<Playlist> {
    let owner_id = v["owner"]["id"].as_str().unwrap_or_default();
    let total = if v["items"]["total"].is_number() {
        &v["items"]["total"]
    } else {
        &v["tracks"]["total"]
    };
    Some(Playlist {
        uri: v["uri"].as_str()?.to_string(),
        name: text(v, "name"),
        description: unescape(&text(v, "description")),
        owner: v["owner"]["display_name"]
            .as_str()
            .unwrap_or(owner_id)
            .to_string(),
        track_count: number(total),
        cover_url: cover(v),
        editable: (!me.is_empty() && owner_id == me) || v["collaborative"].as_bool() == Some(true),
        followed,
        pinned,
    })
}

pub fn device(v: &Value, this_device: Option<&str>) -> Option<Device> {
    let id = v["id"].as_str()?;
    Some(Device {
        id: id.to_string(),
        name: text(v, "name"),
        kind: text(v, "type").to_lowercase(),
        is_active: v["is_active"].as_bool().unwrap_or(false),
        is_this_device: this_device == Some(id),
        volume_percent: v["volume_percent"].as_u64().map(|n| n as u32),
    })
}

/// Turns the account's own collection URI back into the UI's Liked Songs one.
pub fn context_uri(uri: &str) -> String {
    if uri.starts_with("spotify:user:") && uri.ends_with(":collection") {
        LIKED_CONTEXT.to_string()
    } else {
        uri.to_string()
    }
}

/// An ad or anything else Spotify sends without an item.
fn unknown_item() -> Track {
    Track {
        uri: "spotify:unknown".into(),
        title: "Something Anacrusis cannot show".into(),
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

/// `/me/player`: `None` when no device is playing anything.
pub fn remote(v: &Value, this_device: Option<&str>) -> Option<Remote> {
    Some(Remote {
        track: track(&v["item"]).unwrap_or_else(unknown_item),
        device: device(&v["device"], this_device)?,
        context_uri: v["context"]["uri"].as_str().map(context_uri),
        playing: v["is_playing"].as_bool().unwrap_or(false),
        progress_ms: v["progress_ms"].as_u64().unwrap_or(0),
        shuffle: v["shuffle_state"].as_bool().unwrap_or(false),
        repeat: match v["repeat_state"].as_str() {
            Some("track") => RepeatMode::Track,
            Some("context") => RepeatMode::Context,
            _ => RepeatMode::Off,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "uri": "spotify:track:t", "name": "Song", "duration_ms": 1000, "explicit": true,
            "artists": [{"uri": "spotify:artist:a", "name": "A"}],
            "album": {"uri": "spotify:album:b", "name": "B", "images": [{"url": "big"}, {"url": "small"}]}
        })
    }

    #[test]
    fn a_track_keeps_artists_album_and_the_largest_cover() {
        let t = track(&sample()).unwrap();
        assert_eq!(
            (t.title.as_str(), t.duration_ms, t.explicit),
            ("Song", 1000, true)
        );
        assert_eq!(t.artists[0].name, "A");
        assert_eq!(t.album.uri, "spotify:album:b");
        assert_eq!(t.cover_url.as_deref(), Some("big"));
        assert!(t.playable);
    }

    #[test]
    fn local_files_and_episodes_stay_in_the_list_but_cannot_be_played() {
        for uri in ["spotify:local:x:y:z:1", "spotify:episode:e"] {
            let t = entry(&json!({"item": {"uri": uri, "name": "x"}})).unwrap();
            assert!(!t.playable, "{uri}");
        }
    }

    #[test]
    fn an_entry_reads_either_shape_and_when_it_was_added() {
        for key in ["track", "item"] {
            let t = entry(&json!({"added_at": "2026-01-01T00:00:00Z", key: sample()})).unwrap();
            assert_eq!(t.added_at.as_deref(), Some("2026-01-01T00:00:00Z"));
        }
        assert_eq!(entry(&json!({"track": null})), None);
    }

    #[test]
    fn a_playlist_is_editable_by_its_owner_and_counts_items_under_either_name() {
        let v = json!({"uri": "spotify:playlist:p", "name": "P", "description": "Rock &amp; roll &#x27;n",
            "owner": {"id": "me", "display_name": "Sam"}, "items": {"total": 3}});
        let p = playlist(&v, "me", true, true).unwrap();
        assert_eq!((p.track_count, p.editable, p.pinned), (3, true, true));
        assert_eq!(p.description, "Rock & roll 'n");
        assert_eq!(p.owner, "Sam");
        let old =
            json!({"uri": "spotify:playlist:p", "owner": {"id": "other"}, "tracks": {"total": 7}});
        let p = playlist(&old, "me", true, false).unwrap();
        assert_eq!(
            (p.track_count, p.editable, p.owner.as_str()),
            (7, false, "other")
        );
    }

    #[test]
    fn an_album_takes_its_year_from_the_release_date() {
        let v = json!({"uri": "spotify:album:b", "name": "B", "release_date": "1999-03", "total_tracks": 9});
        let a = album(&v).unwrap();
        assert_eq!((a.year, a.track_count), (Some(1999), Some(9)));
    }

    #[test]
    fn remote_playback_knows_this_device_and_maps_liked_songs_back() {
        let v = json!({"item": sample(), "is_playing": true, "progress_ms": 50, "shuffle_state": true,
            "repeat_state": "track", "context": {"uri": "spotify:user:u:collection"},
            "device": {"id": "d", "name": "Phone", "type": "Smartphone", "is_active": true, "volume_percent": 20}});
        let r = remote(&v, Some("d")).unwrap();
        assert!(r.device.is_this_device);
        assert_eq!(r.device.kind, "smartphone");
        assert_eq!(r.context_uri.as_deref(), Some(LIKED_CONTEXT));
        assert_eq!(r.repeat, RepeatMode::Track);
        assert_eq!(remote(&Value::Null, None), None);
        let ad = json!({"item": null, "is_playing": true, "device": {"id": "d"}});
        assert!(!remote(&ad, None).unwrap().track.playable);
    }
}
