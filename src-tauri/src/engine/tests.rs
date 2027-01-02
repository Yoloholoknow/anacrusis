//! The engine wired up against a fake Spotify, without a player session.

use super::control::plan;
use super::web::tests::{serve, token, token_file};
use super::web::{Tokens, Web};
use super::*;
use serde_json::{Value, json};
use std::path::Path;

type Events = Arc<Mutex<Vec<(String, Value)>>>;

struct Rig {
    engine: Arc<Engine>,
    events: Events,
    requests: Arc<Mutex<Vec<String>>>,
    dir: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn rig(name: &str, signed_in: bool, answer: fn(&str) -> (u16, String)) -> Rig {
    let dir = std::env::temp_dir().join(format!(
        "anacrusis-test-engine-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (base, requests) = serve(answer);
    let tokens = Tokens::new(
        token_file(name, &token("t", "r", 3600)),
        Box::new(|_| Err("no".into())),
    );
    let events: Events = Arc::default();
    let seen = events.clone();
    let config: Config = toml::from_str("spotify_client_id = \"test\"").unwrap();
    let engine = Engine::new(
        Options {
            web: Web::new(base, tokens),
            settings_path: dir.join("app-settings.json"),
            config,
            config_path: dir.join("config.toml").display().to_string(),
            signed_in,
            lyrics: LyricsPipeline::new(None),
        },
        Arc::new(move |name: &str, value| lock(&seen).push((name.to_string(), value))),
    );
    Rig {
        engine,
        events,
        requests,
        dir,
    }
}

impl Rig {
    /// How often another device was asked what it is doing.
    fn asked(&self) -> usize {
        lock(&self.requests)
            .iter()
            .filter(|r| r.starts_with("GET /me/player?"))
            .count()
    }

    fn last(&self, event: &str) -> Option<Value> {
        lock(&self.events)
            .iter()
            .rev()
            .find(|(n, _)| n == event)
            .map(|(_, v)| v.clone())
    }
}

fn nothing(_: &str) -> (u16, String) {
    (204, String::new())
}

fn track_json() -> Value {
    json!({"uri": "spotify:track:t1", "name": "Far", "duration_ms": 200000,
        "artists": [{"uri": "spotify:artist:a1", "name": "A"}],
        "album": {"uri": "spotify:album:b1", "name": "B"}})
}

fn spotify(line: &str) -> (u16, String) {
    let body = if line.starts_with("GET /me/player?") || line == "GET /me/player" {
        json!({"item": track_json(), "is_playing": true, "progress_ms": 1000,
            "device": {"id": "phone", "name": "Phone", "type": "Smartphone", "is_active": true}})
    } else if line.starts_with("GET /me/library/contains") {
        json!([true])
    } else if line.starts_with("GET /me/tracks") {
        json!({"items": [{"added_at": "2026-01-01T00:00:00Z", "track": track_json()}], "total": 1})
    } else if line.starts_with("GET /me/player/queue") {
        json!({"queue": [{"uri": "spotify:episode:e1", "name": "Talk"}, track_json()]})
    } else {
        json!({"id": "me", "display_name": "Sam"})
    };
    (200, body.to_string())
}

fn request(context: &str) -> PlayRequest {
    PlayRequest {
        context_uri: Some(context.into()),
        uris: None,
        offset_uri: Some("spotify:track:t1".into()),
        offset_index: None,
        position_ms: None,
    }
}

#[test]
fn liked_songs_maps_to_the_accounts_collection() {
    let p = plan(request(LIKED_CONTEXT), Some("sam")).unwrap();
    assert_eq!(p.context.as_deref(), Some("spotify:user:sam:collection"));
    assert_eq!(
        p.web_body(),
        json!({"context_uri": "spotify:user:sam:collection", "offset": {"uri": "spotify:track:t1"}})
    );
    assert!(
        plan(request(LIKED_CONTEXT), None).is_err(),
        "account unknown"
    );
}

#[test]
fn a_track_list_plays_from_an_index_and_an_empty_request_is_refused() {
    let p = plan(
        PlayRequest {
            context_uri: None,
            uris: Some(vec!["spotify:track:a".into(), "spotify:track:b".into()]),
            offset_uri: None,
            offset_index: Some(1),
            position_ms: Some(5000),
        },
        None,
    )
    .unwrap();
    assert_eq!(
        p.web_body(),
        json!({"uris": ["spotify:track:a", "spotify:track:b"], "offset": {"position": 1}, "position_ms": 5000})
    );
    let empty = PlayRequest {
        context_uri: None,
        uris: Some(vec![]),
        offset_uri: None,
        offset_index: None,
        position_ms: None,
    };
    assert!(plan(empty, None).is_err());
}

#[test]
fn the_second_copy_of_a_listed_song_plays_from_its_own_row() {
    let p = plan(
        PlayRequest {
            context_uri: None,
            uris: Some(vec!["spotify:track:a".into(), "spotify:track:a".into()]),
            offset_uri: Some("spotify:track:a".into()),
            offset_index: Some(1),
            position_ms: None,
        },
        None,
    )
    .unwrap();
    assert_eq!(p.web_body()["offset"], json!({"position": 1}));
}

#[test]
fn a_load_carries_shuffle_and_repeat() {
    let p = plan(request("spotify:album:x"), None).unwrap();
    let load = p.load_request(ShuffleMode::On, RepeatMode::Track);
    match &load.context_options {
        Some(librespot_connect::LoadContextOptions::Options(o)) => {
            assert!(o.shuffle && o.repeat && o.repeat_track)
        }
        other => panic!("expected explicit options, got {other:?}"),
    }
    assert!(load.start_playing);
}

#[test]
fn a_uri_never_reaches_a_request_path_unchecked() {
    use super::library::id_of;
    assert_eq!(id_of("spotify:album:abc123", "album").unwrap(), "abc123");
    for bad in [
        "spotify:track:abc",
        "spotify:album:../me",
        "spotify:album:",
        "abc",
    ] {
        assert!(id_of(bad, "album").is_err(), "{bad}");
    }
}

#[tokio::test]
async fn signed_out_commands_say_so_without_calling_spotify() {
    let rig = rig("signedout", false, nothing);
    assert_eq!(
        rig.engine.pause().await.unwrap_err().code,
        ErrorCode::NotSignedIn
    );
    assert_eq!(
        rig.engine.get_home().await.unwrap_err().code,
        ErrorCode::NotSignedIn
    );
    assert_eq!(rig.engine.snapshot().auth.state, AuthState::SignedOut);
    assert!(lock(&rig.requests).is_empty());
}

#[tokio::test]
async fn before_the_session_connects_playback_reports_offline() {
    let rig = rig("offline", true, nothing);
    assert_eq!(
        rig.engine.next().await.unwrap_err().code,
        ErrorCode::Offline
    );
}

#[tokio::test]
async fn another_device_is_followed_and_controlled_through_the_web_api() {
    let rig = rig("remote", true, spotify);
    rig.engine.poll_remote().await;
    let playback = rig.last(event::PLAYBACK).unwrap();
    assert_eq!(playback["device"]["id"], "phone");
    assert_eq!(playback["track"]["title"], "Far");
    rig.engine.pause().await.unwrap();
    rig.engine.seek(999_999).await.unwrap();
    let requests = lock(&rig.requests).join("\n");
    assert!(requests.contains("PUT /me/player/pause"), "{requests}");
    assert!(
        requests.contains("PUT /me/player/seek?position_ms=200000"),
        "clamped to the track: {requests}"
    );
}

#[tokio::test]
async fn a_rate_limit_silences_background_requests() {
    let rig = rig("limited", true, |_| (429, String::new()));
    rig.engine.poll_remote().await;
    rig.engine.refresh_queue();
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    let requests = lock(&rig.requests).clone();
    assert_eq!(requests.len(), 1, "{requests:?}");
}

#[test]
fn polling_is_slow_when_idle_and_quick_as_a_song_ends() {
    let secs = std::time::Duration::from_secs;
    assert_eq!(poll_wait(None, false), secs(60));
    assert_eq!(poll_wait(Some(secs(200)), false), secs(10));
    assert_eq!(poll_wait(Some(secs(3)), false), secs(4));
    assert_eq!(poll_wait(Some(secs(0)), false), secs(2));
    assert_eq!(poll_wait(Some(secs(200)), true), secs(60));
    assert_eq!(poll_wait(Some(secs(3)), true), secs(4));
}

#[tokio::test]
async fn a_burst_of_connect_updates_asks_once() {
    let rig = rig("push", true, spotify);
    for _ in 0..5 {
        rig.engine.connect_changed(None);
    }
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert_eq!(rig.asked(), 1);
    assert_eq!(rig.last(event::PLAYBACK).unwrap()["device"]["id"], "phone");
}

#[tokio::test]
async fn an_answer_behind_connect_is_asked_for_again() {
    let rig = rig("lag", true, spotify);
    rig.engine.connect_changed(Some(super::push::Hint {
        uri: "spotify:track:newer".into(),
        playing: true,
    }));
    tokio::time::sleep(std::time::Duration::from_millis(4500)).await;
    assert_eq!(rig.asked(), 2);
}

#[tokio::test]
async fn liked_tracks_arrive_marked_liked_and_dated() {
    let rig = rig("liked", true, spotify);
    let page = rig.engine.get_liked_tracks(0, 50).await.unwrap();
    assert_eq!((page.total, page.items.len()), (1, 1));
    assert_eq!(page.items[0].liked, Some(true));
    assert!(page.items[0].added_at.is_some());
}

#[tokio::test]
async fn the_queue_is_announced_when_fetched() {
    let rig = rig("queue", true, spotify);
    let queue = rig.engine.get_queue().await.unwrap();
    assert_eq!(queue.items.len(), 2, "rows match Spotify's for skipping");
    assert_eq!(rig.last(event::QUEUE).unwrap()["items"][1]["title"], "Far");
}

#[tokio::test]
async fn settings_and_offsets_persist_and_are_announced() {
    let rig = rig("settings", false, nothing);
    let patch = SettingsPatch {
        volume: Some(33),
        last_view: Some(LastView {
            view: ViewName::Liked,
            uri: None,
        }),
        romanize: Some(true),
        levelling: None,
        lossless: None,
    };
    let settings = rig.engine.update_settings(patch).await.unwrap();
    assert_eq!((settings.volume, settings.romanize), (33, true));
    rig.engine.set_lyrics_offset("spotify:track:x".into(), -200);
    let saved = store::load(Path::new(&rig.dir.join("app-settings.json")));
    assert_eq!(saved.volume, 33);
    assert_eq!(saved.lyrics_offsets["spotify:track:x"], -200);
    assert_eq!(
        rig.last(event::SETTINGS).unwrap()["lyricsOffsets"]["spotify:track:x"],
        -200
    );
    rig.engine.set_lyrics_offset("spotify:track:x".into(), 0);
    assert!(rig.engine.settings().lyrics_offsets.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn lyrics_for_a_skipped_track_are_never_sent() {
    let rig = rig("stale", true, spotify);
    rig.engine.poll_remote().await;
    let generation = lock(&rig.engine.model).generation;
    lock(&rig.events).clear();
    rig.engine
        .lyrics_answer(generation - 1, Lyrics::Instrumental);
    assert_eq!(rig.last(event::LYRICS), None);
    rig.engine.lyrics_answer(generation, Lyrics::Instrumental);
    assert_eq!(
        rig.last(event::LYRICS).unwrap()["lyrics"]["kind"],
        "instrumental"
    );
}

#[tokio::test]
async fn a_vanished_login_signs_out_and_forgets_the_account() {
    let rig = rig("vanished", true, spotify);
    rig.engine.load_user();
    rig.engine.check_login();
    assert_eq!(rig.engine.snapshot().auth.state, AuthState::SignedIn);
    std::fs::remove_file(token_path("vanished")).unwrap();
    rig.engine.check_login();
    let auth = rig.engine.snapshot().auth;
    assert_eq!(auth.state, AuthState::SignedOut);
    assert!(auth.message.is_some());
    assert_eq!(*lock(&rig.engine.user), None);
}

fn token_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "anacrusis-test-token-{name}-{}.json",
        std::process::id()
    ))
}

#[test]
fn reconnect_backoff_doubles_up_to_ten_seconds() {
    use std::time::Duration;
    assert_eq!(
        session::next_backoff(Duration::from_millis(500)),
        Duration::from_secs(1)
    );
    assert_eq!(
        session::next_backoff(Duration::from_secs(8)),
        Duration::from_secs(10)
    );
}

#[test]
fn no_command_is_left_as_a_stub() {
    let commands = include_str!("../commands.rs");
    // Spelled in halves so a plain search of the sources finds no stub marker.
    for marker in [
        concat!("todo", "_command"),
        concat!("not_", "implemented"),
        concat!("to", "do!"),
        concat!("un", "implemented!"),
    ] {
        assert!(!commands.contains(marker), "{marker}");
    }
    let declared = commands.matches("#[tauri::command]").count();
    let delegating = commands.matches("engine.").count();
    assert!(delegating >= declared, "every command calls the engine");
}

const MIX: &str = "spotify:playlist:37i9dQZF1E39H1xSxc84VP";

fn mixes(line: &str) -> (u16, String) {
    let body = if line.contains("/recently-played") {
        json!({"items": [
            {"context": {"uri": format!("{MIX}?sessionId=1&mode=enhanced")}},
            {"context": {"uri": "spotify:playlist:751KjSwM5MwtFqHHRvn1FL"}},
            {"context": null},
        ]})
    } else if line.contains("/items") {
        return (404, "{}".into());
    } else if line.contains("/playlists/") {
        json!({"uri": MIX, "name": "Daily Mix 1", "owner": {"id": "spotify"}})
    } else {
        json!({"id": "me", "display_name": "Me", "items": []})
    };
    (200, body.to_string())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mix_that_was_played_is_listed_once_until_sign_out() {
    let rig = rig("mixes", true, mixes);
    rig.engine.remember_mix(&format!("{MIX}?sessionId=2"));
    rig.engine.remember_mix("spotify:album:x");
    assert_eq!(lock(&rig.engine.stored).mixes, [MIX]);
    let listed = rig.engine.get_mixes().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Daily Mix 1");
    assert!(!listed[0].editable);
    // The name and cover are not asked for again.
    rig.engine.get_mixes().await.unwrap();
    let asked = lock(&rig.requests)
        .iter()
        .filter(|r| r.contains("/playlists/37i9"))
        .count();
    assert_eq!(asked, 1);
    rig.engine.forget_account();
    assert!(lock(&rig.engine.stored).mixes.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_mix_still_opens_before_the_session_connects() {
    let rig = rig("refused-mix", true, mixes);
    let detail = rig.engine.get_playlist(MIX.into()).await.unwrap();
    assert_eq!(detail.playlist.name, "Daily Mix 1");
    assert!(detail.tracks.items.is_empty());
    let rows = rig.engine.get_playlist_tracks(MIX.into(), 0, 50).await;
    assert_eq!(rows.unwrap_err().code, ErrorCode::NotFound);
}

#[tokio::test(flavor = "multi_thread")]
async fn keys_entered_in_the_app_are_saved_and_never_read_back() {
    let rig = rig("keys", true, nothing);
    let file = || std::fs::read_to_string(rig.dir.join("config.toml")).unwrap_or_default();

    let refused = rig.engine.set_client_id("too short".into()).await;
    assert!(refused.is_err());
    assert!(rig.engine.set_spicy_key("two words".into()).await.is_err());
    assert_eq!(file(), "");

    let settings = rig
        .engine
        .set_spicy_key(" sl_sk_test ".into())
        .await
        .unwrap();
    assert!(settings.has_spicy_key);
    assert!(file().contains("spicy_lyrics_key = \"sl_sk_test\""));
    assert!(
        !serde_json::to_string(&settings)
            .unwrap()
            .contains("sl_sk_test")
    );
    let settings = rig.engine.set_spicy_key(String::new()).await.unwrap();
    assert!(!settings.has_spicy_key);
    assert!(!file().contains("sl_sk_test"));

    // Another app's ID cannot use this login.
    let id = "0123456789abcdef0123456789abcdef";
    let auth = rig.engine.set_client_id(id.into()).await.unwrap();
    assert_eq!(auth.state, AuthState::SignedOut);
    assert!(file().contains(id));
    assert_eq!(rig.engine.settings().client_id.as_deref(), Some(id));
}

fn with_soloist(path: &str) -> (u16, String) {
    if path.starts_with("GET /me/player/devices") {
        let body = json!({"devices": [
            {"id": "mac", "name": "Anacrusis", "type": "Computer", "is_active": true, "volume_percent": 100},
            {"id": "soloist", "name": "Anacrusis Player", "type": "Speaker", "is_active": false, "volume_percent": 100},
        ]});
        return (200, body.to_string());
    }
    (204, String::new())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_goes_to_the_lossless_player_when_it_is_up_and_listed() {
    use std::os::unix::fs::PermissionsExt;
    let rig = rig("lossless-route", true, with_soloist);
    let plan = plan(request("spotify:album:b1"), None).unwrap();
    // Not set up: the built-in player keeps it.
    assert!(!rig.engine.try_lossless(&plan).await);

    let root = rig.dir.join("soloist");
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::create_dir_all(root.join("data/credentials")).unwrap();
    std::fs::write(root.join("data/credentials/api_key"), "k").unwrap();
    let binary = root.join("bin/soloist");
    std::fs::write(&binary, "#!/bin/sh\nsleep 30\n").unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    rig.engine
        .backup
        .start(50, &rig.dir.join("soloist.log"))
        .unwrap();

    assert!(rig.engine.try_lossless(&plan).await);
    let sent = lock(&rig.requests).clone();
    assert!(
        sent.iter()
            .any(|r| r.starts_with("PUT /me/player/play?device_id=soloist")),
        "{sent:?}"
    );

    // Switched off, it is left alone.
    let off = SettingsPatch {
        lossless: Some(false),
        ..SettingsPatch::default()
    };
    rig.engine.update_settings(off).await.unwrap();
    assert!(!rig.engine.try_lossless(&plan).await);
    rig.engine.backup.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn lossless_is_wanted_until_switched_off_and_is_remembered() {
    let rig = rig("lossless", true, nothing);
    assert!(rig.engine.settings().lossless);
    let patch = SettingsPatch {
        lossless: Some(false),
        ..SettingsPatch::default()
    };
    assert!(!rig.engine.update_settings(patch).await.unwrap().lossless);
    assert!(!store::load(&rig.dir.join("app-settings.json")).lossless);
}

#[tokio::test(flavor = "multi_thread")]
async fn levelling_is_off_until_switched_on_and_is_remembered() {
    let rig = rig("levelling", true, nothing);
    assert!(!rig.engine.settings().levelling);
    let patch = SettingsPatch {
        levelling: Some(true),
        ..SettingsPatch::default()
    };
    assert!(rig.engine.update_settings(patch).await.unwrap().levelling);
    assert!(store::load(&rig.dir.join("app-settings.json")).levelling);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_claims_playback_only_when_no_device_holds_it() {
    let idle = rig("claim-idle", true, |_| (204, String::new()));
    assert!(idle.engine.nobody_holds_playback().await);

    let phone = rig("claim-phone", true, |_| {
        let body = json!({"is_playing": false, "device": {"id": "phone", "is_active": true}});
        (200, body.to_string())
    });
    assert!(!phone.engine.nobody_holds_playback().await);

    let down = rig("claim-down", true, |_| (500, String::new()));
    assert!(!down.engine.nobody_holds_playback().await);
}
