//! The same fixtures are checked by desktop/tests/contract.test.ts and
//! tauri.test.ts. Each must survive a round trip through the Rust types
//! unchanged, so no field is dropped, added or retyped.

use anacrusis_lib::contract::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

fn fixture(name: &str) -> Value {
    let path = format!(
        "{}/../fixtures/contract/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn round_trips<T: Serialize + DeserializeOwned>(what: &str, value: &Value) {
    let typed: T = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(&serde_json::to_value(typed).unwrap(), value, "{what}");
}

#[test]
fn fixtures_round_trip() {
    round_trips::<AuthStatus>("auth", &fixture("auth"));
    round_trips::<ConnectionStatus>("connection", &fixture("connection"));
    round_trips::<PlaybackState>("playback", &fixture("playback"));
    round_trips::<PositionUpdate>("position", &fixture("position"));
    round_trips::<Queue>("queue", &fixture("queue"));
    round_trips::<Vec<Device>>("devices", &fixture("devices"));
    round_trips::<HomeData>("home", &fixture("home"));
    round_trips::<SearchResults>("search", &fixture("search"));
    round_trips::<Vec<LyricsState>>("lyrics", &fixture("lyrics"));
    round_trips::<Settings>("settings", &fixture("settings"));
    round_trips::<Snapshot>("snapshot", &fixture("snapshot"));
    round_trips::<Vec<PlayRequest>>("play_request", &fixture("play_request"));
    let pages = fixture("pages");
    round_trips::<Page<Track>>("pages.tracks", &pages["tracks"]);
    round_trips::<Page<Album>>("pages.albums", &pages["albums"]);
    round_trips::<Page<Artist>>("pages.artists", &pages["artists"]);
    round_trips::<Page<Playlist>>("pages.playlists", &pages["playlists"]);
    let details = fixture("details");
    round_trips::<PlaylistDetail>("details.playlist", &details["playlist"]);
    round_trips::<AlbumDetail>("details.album", &details["album"]);
    round_trips::<ArtistDetail>("details.artist", &details["artist"]);
    let events = fixture("events");
    round_trips::<Vec<LibraryChange>>("events.libraryChanged", &events["libraryChanged"]);
    round_trips::<BackendError>("events.error", &events["error"]);
}

#[test]
fn settings_patches_parse_with_omitted_fields() {
    let patches: Vec<SettingsPatch> = serde_json::from_value(fixture("settings_patch")).unwrap();
    assert_eq!(patches[0].volume, Some(10));
    assert_eq!(patches[2].levelling, Some(true));
    assert_eq!(patches[3].lossless, Some(false));
    assert_eq!(patches[5], SettingsPatch::default());
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// Every command the UI invokes exists with the same argument names and is
/// registered with Tauri.
#[test]
fn commands_match_the_contract() {
    let source = include_str!("../src/commands.rs");
    let registry = include_str!("../src/lib.rs");
    let commands = fixture("commands");
    for (method, args) in commands.as_object().unwrap() {
        let name = snake(method);
        let start = source
            .find(&format!("fn {name}("))
            .unwrap_or_else(|| panic!("missing command {name}"));
        let params = &source[start + name.len() + 4..];
        let params = &params[..params.find(')').unwrap()];
        let found: Vec<&str> = params
            .split(',')
            .filter_map(|p| p.split_once(':'))
            // Tauri injects `State`; the UI does not send it.
            .filter(|(_, ty)| !ty.trim_start().starts_with("State<"))
            .map(|(n, _)| n.trim())
            .collect();
        let expected: Vec<String> = args
            .as_array()
            .unwrap()
            .iter()
            .map(|a| snake(a.as_str().unwrap()))
            .collect();
        assert_eq!(found, expected, "{name}");
        assert!(
            registry.contains(&format!("commands::{name},")),
            "{name} is not registered"
        );
    }
}
