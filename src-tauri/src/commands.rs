//! The commands the UI invokes (`Backend` in types.ts). Thin wrappers over
//! `engine::Engine`.

use crate::contract::*;
use crate::engine::Engine;
use std::sync::Arc;
use tauri::State;

type Reply<T> = Result<T, BackendError>;

#[tauri::command]
pub async fn get_snapshot(engine: State<'_, Arc<Engine>>) -> Reply<Snapshot> {
    Ok(engine.snapshot())
}

#[tauri::command]
pub async fn get_auth_status(engine: State<'_, Arc<Engine>>) -> Reply<AuthStatus> {
    Ok(engine.auth_status())
}

#[tauri::command]
pub async fn sign_in(engine: State<'_, Arc<Engine>>) -> Reply<()> {
    engine.sign_in().await
}

#[tauri::command]
pub async fn sign_out(engine: State<'_, Arc<Engine>>) -> Reply<()> {
    engine.sign_out().await
}

#[tauri::command]
pub async fn play(engine: State<'_, Arc<Engine>>, request: PlayRequest) -> Reply<()> {
    engine.play(request).await
}

#[tauri::command]
pub async fn pause(engine: State<'_, Arc<Engine>>) -> Reply<()> {
    engine.pause().await
}

#[tauri::command]
pub async fn resume(engine: State<'_, Arc<Engine>>) -> Reply<()> {
    engine.resume().await
}

#[tauri::command]
pub async fn next(engine: State<'_, Arc<Engine>>) -> Reply<()> {
    engine.next().await
}

#[tauri::command]
pub async fn previous(engine: State<'_, Arc<Engine>>) -> Reply<()> {
    engine.previous().await
}

#[tauri::command]
pub async fn seek(engine: State<'_, Arc<Engine>>, position_ms: u64) -> Reply<()> {
    engine.seek(position_ms).await
}

#[tauri::command]
pub async fn set_volume(engine: State<'_, Arc<Engine>>, percent: u8) -> Reply<()> {
    engine.set_volume(percent).await
}

#[tauri::command]
pub async fn set_shuffle(engine: State<'_, Arc<Engine>>, mode: ShuffleMode) -> Reply<()> {
    engine.set_shuffle(mode).await
}

#[tauri::command]
pub async fn set_repeat(engine: State<'_, Arc<Engine>>, mode: RepeatMode) -> Reply<()> {
    engine.set_repeat(mode).await
}

#[tauri::command]
pub async fn get_home(engine: State<'_, Arc<Engine>>) -> Reply<HomeData> {
    engine.get_home().await
}

#[tauri::command]
pub async fn get_liked_tracks(
    engine: State<'_, Arc<Engine>>,
    offset: u32,
    limit: u32,
) -> Reply<Page<Track>> {
    engine.get_liked_tracks(offset, limit).await
}

#[tauri::command]
pub async fn get_saved_albums(
    engine: State<'_, Arc<Engine>>,
    offset: u32,
    limit: u32,
) -> Reply<Page<Album>> {
    engine.get_saved_albums(offset, limit).await
}

#[tauri::command]
pub async fn get_followed_artists(
    engine: State<'_, Arc<Engine>>,
    offset: u32,
    limit: u32,
) -> Reply<Page<Artist>> {
    engine.get_followed_artists(offset, limit).await
}

#[tauri::command]
pub async fn get_playlists(
    engine: State<'_, Arc<Engine>>,
    offset: u32,
    limit: u32,
) -> Reply<Page<Playlist>> {
    engine.get_playlists(offset, limit).await
}

#[tauri::command]
pub async fn get_mixes(engine: State<'_, Arc<Engine>>) -> Reply<Vec<Playlist>> {
    engine.get_mixes().await
}

#[tauri::command]
pub async fn get_playlist(engine: State<'_, Arc<Engine>>, uri: String) -> Reply<PlaylistDetail> {
    engine.get_playlist(uri).await
}

#[tauri::command]
pub async fn get_playlist_tracks(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    offset: u32,
    limit: u32,
) -> Reply<Page<Track>> {
    engine.get_playlist_tracks(uri, offset, limit).await
}

#[tauri::command]
pub async fn get_album(engine: State<'_, Arc<Engine>>, uri: String) -> Reply<AlbumDetail> {
    engine.get_album(uri).await
}

#[tauri::command]
pub async fn get_artist(engine: State<'_, Arc<Engine>>, uri: String) -> Reply<ArtistDetail> {
    engine.get_artist(uri).await
}

#[tauri::command]
pub async fn create_playlist(engine: State<'_, Arc<Engine>>, name: String) -> Reply<Playlist> {
    engine.create_playlist(name).await
}

#[tauri::command]
pub async fn rename_playlist(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    name: String,
) -> Reply<()> {
    engine.rename_playlist(uri, name).await
}

#[tauri::command]
pub async fn delete_playlist(engine: State<'_, Arc<Engine>>, uri: String) -> Reply<()> {
    engine.delete_playlist(uri).await
}

#[tauri::command]
pub async fn add_to_playlist(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    track_uris: Vec<String>,
) -> Reply<()> {
    engine.add_to_playlist(uri, track_uris).await
}

#[tauri::command]
pub async fn remove_from_playlist(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    track_uris: Vec<String>,
) -> Reply<()> {
    engine.remove_from_playlist(uri, track_uris).await
}

#[tauri::command]
pub async fn reorder_playlist(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    from: u32,
    to: u32,
) -> Reply<()> {
    engine.reorder_playlist(uri, from, to).await
}

#[tauri::command]
pub async fn set_liked(engine: State<'_, Arc<Engine>>, uri: String, liked: bool) -> Reply<()> {
    engine.set_liked(uri, liked).await
}

#[tauri::command]
pub async fn set_album_saved(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    saved: bool,
) -> Reply<()> {
    engine.set_album_saved(uri, saved).await
}

#[tauri::command]
pub async fn set_artist_followed(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    followed: bool,
) -> Reply<()> {
    engine.set_artist_followed(uri, followed).await
}

#[tauri::command]
pub async fn set_playlist_followed(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    followed: bool,
) -> Reply<()> {
    engine.set_playlist_followed(uri, followed).await
}

#[tauri::command]
pub async fn set_pinned(
    engine: State<'_, Arc<Engine>>,
    kind: PinKind,
    uri: String,
    pinned: bool,
) -> Reply<()> {
    engine.set_pinned(kind, uri, pinned);
    Ok(())
}

#[tauri::command]
pub async fn search(engine: State<'_, Arc<Engine>>, query: String) -> Reply<SearchResults> {
    engine.search(query).await
}

#[tauri::command]
pub async fn get_queue(engine: State<'_, Arc<Engine>>) -> Reply<Queue> {
    engine.get_queue().await
}

#[tauri::command]
pub async fn add_to_queue(engine: State<'_, Arc<Engine>>, uri: String) -> Reply<()> {
    engine.add_to_queue(uri).await
}

#[tauri::command]
pub async fn skip_to_queue_index(engine: State<'_, Arc<Engine>>, index: u32) -> Reply<()> {
    engine.skip_to_queue_index(index).await
}

#[tauri::command]
pub async fn get_devices(engine: State<'_, Arc<Engine>>) -> Reply<Vec<Device>> {
    engine.get_devices().await
}

#[tauri::command]
pub async fn transfer_playback(engine: State<'_, Arc<Engine>>, device_id: String) -> Reply<()> {
    engine.transfer_playback(device_id).await
}

#[tauri::command]
pub async fn get_lyrics(engine: State<'_, Arc<Engine>>) -> Reply<LyricsState> {
    Ok(engine.snapshot().lyrics)
}

#[tauri::command]
pub async fn reload_lyrics(engine: State<'_, Arc<Engine>>) -> Reply<()> {
    engine.reload_lyrics().await
}

#[tauri::command]
pub async fn set_lyrics_offset(
    engine: State<'_, Arc<Engine>>,
    uri: String,
    offset_ms: i64,
) -> Reply<()> {
    engine.set_lyrics_offset(uri, offset_ms);
    Ok(())
}

#[tauri::command]
pub async fn get_canvas(engine: State<'_, Arc<Engine>>, uri: String) -> Reply<Option<Canvas>> {
    engine.get_canvas(uri).await
}

#[tauri::command]
pub async fn get_settings(engine: State<'_, Arc<Engine>>) -> Reply<Settings> {
    Ok(engine.settings())
}

#[tauri::command]
pub async fn set_client_id(engine: State<'_, Arc<Engine>>, id: String) -> Reply<AuthStatus> {
    engine.set_client_id(id).await
}

#[tauri::command]
pub async fn set_spicy_key(engine: State<'_, Arc<Engine>>, key: String) -> Reply<Settings> {
    engine.set_spicy_key(key).await
}

#[tauri::command]
pub async fn update_settings(
    engine: State<'_, Arc<Engine>>,
    patch: SettingsPatch,
) -> Reply<Settings> {
    engine.update_settings(patch).await
}

#[tauri::command]
pub async fn get_backup(engine: State<'_, Arc<Engine>>) -> Reply<BackupStatus> {
    engine.backup_status().await
}

#[tauri::command]
pub async fn install_backup(engine: State<'_, Arc<Engine>>) -> Reply<BackupStatus> {
    engine.install_backup().await
}

#[tauri::command]
pub async fn set_backup_key(engine: State<'_, Arc<Engine>>, key: String) -> Reply<BackupStatus> {
    engine.set_backup_key(key).await
}

#[tauri::command]
pub async fn start_backup(engine: State<'_, Arc<Engine>>) -> Reply<BackupStatus> {
    engine.start_backup().await?;
    engine.backup_status().await
}

#[tauri::command]
pub async fn remove_backup(engine: State<'_, Arc<Engine>>) -> Reply<BackupStatus> {
    engine.remove_backup().await
}

#[tauri::command]
pub async fn open_link(engine: State<'_, Arc<Engine>>, url: String) -> Reply<()> {
    engine.open_link(&url)
}

#[tauri::command]
pub async fn show_config(engine: State<'_, Arc<Engine>>) -> Reply<()> {
    engine.show_config()
}
