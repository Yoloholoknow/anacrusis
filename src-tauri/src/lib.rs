pub mod commands;
pub mod contract;
pub mod engine;

use std::sync::Arc;
use tauri::{Emitter, Manager, RunEvent};

pub fn run() {
    engine::logging::init();
    // Before anything reads the settings or a login.
    anacrusis_core::migrate::from_spot_tui();
    let app = tauri::Builder::default()
        // Window size and position, restored at the next launch. The default
        // macOS menu (with Edit, so copy and paste work) is left in place.
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            let window = app.handle().clone();
            let engine = engine::Engine::new(
                engine::Options::real(),
                Arc::new(move |event: &str, payload| {
                    if let Err(e) = window.emit(event, payload) {
                        log::warn!("could not send {event}: {e}");
                    }
                }),
            );
            // Setup runs on the main thread, which delivers media keys.
            if anacrusis_core::config::load().media_controls {
                engine.attach_media(anacrusis_core::media::MediaSession::new());
            }
            app.manage(engine.clone());
            tauri::async_runtime::spawn(engine.run());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::get_auth_status,
            commands::sign_in,
            commands::sign_out,
            commands::play,
            commands::pause,
            commands::resume,
            commands::next,
            commands::previous,
            commands::seek,
            commands::set_volume,
            commands::set_shuffle,
            commands::set_repeat,
            commands::get_home,
            commands::get_liked_tracks,
            commands::get_saved_albums,
            commands::get_followed_artists,
            commands::get_playlists,
            commands::get_mixes,
            commands::get_playlist,
            commands::get_playlist_tracks,
            commands::get_album,
            commands::get_artist,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::reorder_playlist,
            commands::set_liked,
            commands::set_album_saved,
            commands::set_artist_followed,
            commands::set_playlist_followed,
            commands::set_pinned,
            commands::search,
            commands::get_queue,
            commands::add_to_queue,
            commands::skip_to_queue_index,
            commands::get_devices,
            commands::transfer_playback,
            commands::get_lyrics,
            commands::reload_lyrics,
            commands::set_lyrics_offset,
            commands::get_canvas,
            commands::get_backup,
            commands::install_backup,
            commands::set_backup_key,
            commands::start_backup,
            commands::remove_backup,
            commands::get_settings,
            commands::update_settings,
            commands::set_client_id,
            commands::set_spicy_key,
            commands::open_link,
            commands::show_config,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Anacrusis");
    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            let engine = handle.state::<Arc<engine::Engine>>();
            tauri::async_runtime::block_on(engine.shutdown());
        }
    });
}
