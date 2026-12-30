mod aurora;
mod backup;
mod bands;
mod callsign;
mod cloud;
mod cluster;
mod clublog;
mod commands;
mod conditions;
mod confirm;
mod contest;
mod cw;
mod db;
mod device;
mod diag;
mod dxcc;
mod dxped;
mod eqsl;
mod export;
mod field_share;
mod geo;
mod gps;
mod handoff;
mod handoff_net;
mod lists;
mod here;
mod heard;
mod http;
mod import;
mod keyer;
mod lock;
mod lotw;
mod mainwindow;
mod migrate;
mod mirror;
mod model;
mod n1mm;
mod netlog;
#[cfg(test)]
mod perf_tests;
mod modes;
mod open_file;
mod qrz;
mod hamqth;
mod rig;
mod parks;
mod protect;
mod pota_upload;
mod rotator;
mod antenna;
mod scp;
mod share;
mod shared;
mod weather;
mod settings;
mod settings_backup;
mod store;
mod strikes;
mod summits;
mod tts;
mod wsjtx;

use crate::lock::LockExt;
use commands::AppState;
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    diag::STARTED.get_or_init(std::time::Instant::now);
    let builder = tauri::Builder::default();
    // Must come first: a second launch (e.g. double-clicking a log while
    // QSOXchange is open) hands its arguments here and exits.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
        match open_file::log_path_in(argv.into_iter().skip(1)) {
            Some(path) => open_file::deliver(app, path),
            None => open_file::focus(app),
        }
    }));
    // Reopen the window at the size and place it was closed at.
    // Not its frame, though: the main window has none (the page draws its title bar), and
    // a state saved before that would otherwise bring the frame back.
    #[cfg(desktop)]
    let builder = builder.plugin(
        tauri_plugin_window_state::Builder::default()
            .with_state_flags(
                tauri_plugin_window_state::StateFlags::all() & !tauri_plugin_window_state::StateFlags::DECORATIONS,
            )
            .build(),
    );
    // Updates: found and installed from the page, which then restarts the app.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(share::init())
        .plugin(device::init())
        .plugin(rig::ble::init())
        .plugin(rig::usb::init())
        // Closing the main window quits QSOXchange, popped-out panels and mission control with
        // it: they'd otherwise keep it running, with no way back to the log (and an uninstaller
        // would find it still running).
        .on_window_event(|window, event| {
            // A contact typed but not logged: ask first (the page does), as N1MM+ does.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                api.prevent_close();
                // Quit with the windows still there, rather than taking the main one down first: on macOS, WebKit
                // could crash drawing a page it had just closed, and the crash showed as QSOXchange starting again.
                if !commands::hold_for_unlogged(window.app_handle()) {
                    window.app_handle().exit(0);
                }
            }
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        // Chat messages, when the chat isn't in sight.
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let _ = share::APP.set(app.handle().clone());
            // The title bar shows which version is running.
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.set_title(&format!("QSOXchange {}", app.package_info().version));
                // Restored where it was: on a screen since unplugged, it'd open out of sight.
                mainwindow::keep_on_screen(&main);
            }
            let config_dir = app.path().app_config_dir()?;
            // From here on, messages and any crash are kept for the diagnostics report.
            diag::init(&config_dir);
            if migrate::from_openvkcl(&config_dir) {
                eprintln!("copied settings from OpenVKCL into {}", config_dir.display());
            }
            let documents = app.path().document_dir().unwrap_or_else(|_| config_dir.clone());
            let state = AppState::new(&config_dir, &documents);
            for e in state.contest_errors.guard().iter() {
                eprintln!("contest definition error: {e}");
            }
            let rig = state.settings.guard().rig.clone();
            // Windows and Linux pass a double-clicked log as an argument.
            *state.pending_open.guard() = open_file::log_path_in(std::env::args().skip(1));
            app.manage(state);
            app.state::<AppState>().rig.start(app.handle().clone(), rig);
            let rotator = app.state::<AppState>().settings.guard().rotator.clone();
            app.state::<AppState>().rotator.start(app.handle().clone(), rotator);
            let antenna = app.state::<AppState>().settings.guard().antenna.clone();
            app.state::<AppState>().antenna.start(app.handle().clone(), antenna);
            let wsjtx = app.state::<AppState>().settings.guard().wsjtx.clone();
            app.state::<AppState>().wsjtx.start(app.handle().clone(), wsjtx);
            // Log in to QRZ.com now, so the first call typed only waits for its lookup.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                let cfg = state.settings.guard().qrz.clone();
                state.qrz.warm_up(&cfg, &commands::qrz_agent()).await;
            });
            // Keep the DXpedition list and the conditions fresh: now if old, then as they age.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                loop {
                    if commands::dxped_stale(&state)
                        && let Err(e) = commands::refresh_dxpeditions(&state).await
                    {
                        eprintln!("{e}");
                    }
                    if commands::conditions_stale(&state)
                        && let Err(e) = commands::refresh_conditions(&state).await
                    {
                        eprintln!("{e}");
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                    // A backup each hour the database is open, if it has changed.
                    state.back_up_soon(false);
                }
            });
            // ADIF backups: look every couple of seconds for something to write.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let emitter = handle.clone();
                let on_error: mirror::OnError = std::sync::Arc::new(move |e: String| {
                    eprintln!("{e}");
                    let _ = emitter.emit(commands::ADIF_BACKUP_ERROR_EVENT, e);
                });
                let mut watch = commands::AdifWatch::default();
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    handle.state::<AppState>().write_adif_backups(&mut watch, &on_error);
                }
            });
            let (cluster, login) = {
                let s = app.state::<AppState>().settings.guard().clone();
                (s.cluster.clone(), commands::cluster_login(&s))
            };
            app.state::<AppState>().heard.start(app.handle().clone(), &cluster, &login);
            app.state::<AppState>().cluster.start(app.handle().clone(), cluster, login);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            mainwindow::show_main_window,
            commands::list_contests,
            commands::startup_mark,
            commands::get_settings,
            commands::save_settings,
            commands::database_status,
            commands::database_open,
            commands::database_folder,
            commands::log_create,
            commands::log_rename,
            commands::log_pin,
            commands::log_delete,
            commands::log_import,
            commands::log_import_adif,
            commands::log_import_n1mm,
            commands::qtc_offer,
            commands::qtc_send,
            commands::qtc_speak,
            shared::share_status,
            shared::share_start,
            shared::share_stop,
            commands::log_open,
            commands::take_pending_open,
            commands::set_unlogged,
            commands::quit_now,
            commands::close_log,
            commands::get_log,
            commands::update_setup,
            commands::check_qso,
            commands::spot_status,
            commands::log_qso,
            commands::update_qso,
            commands::delete_qso,
            commands::delete_qsos,
            commands::cabrillo_text,
            commands::cabrillo_check,
            commands::connection_log,
            commands::diagnostics,
            commands::issue_context,
            commands::diagnostics_save,
            commands::diagnostics_share,
            commands::share_path,
            commands::share_files,
            commands::save_to_downloads,
            commands::save_as,
            commands::app_to_back,
            commands::latest_version,
            commands::copy_in,
            commands::connection_log_note,
            commands::export_cabrillo,
            commands::export_pota,
            commands::share_log,
            commands::keep_awake,
            commands::font_scale,
            commands::ble_scan,
            commands::usb_list,
            commands::rig_traffic,
            commands::ble_forget,
            commands::park_lookup,
            commands::parks_near,
            commands::ausparks_status,
            commands::ausparks_load,
            commands::park_contacts_total,
            commands::contest_missing,
            commands::contest_mult_trace,
            commands::contest_history,
            commands::contest_worked,
            commands::parks_checkable,
            commands::gps_fix,
            commands::device_location,
            commands::locator_of,
            commands::park_prepare,
            commands::park_map,
            commands::park_spot,
            commands::pota_upload,
            commands::pota_test,
            commands::pota_jobs,
            commands::park_spots,
            commands::park_spottable,
            commands::my_spots,
            commands::weather_at,
            commands::weather_watch,
            commands::lightning_near,
            commands::protect_plug_read,
            commands::protect_plug_switch,
            commands::protect_genius_read,
            commands::protect_genius_switch,
            commands::protect_ultima_read,
            commands::park_twins,
            commands::map_at,
            commands::area_map,
            commands::summits_status,
            commands::summits_download,
            commands::summits_near,
            commands::summit_lookup,
            commands::pota_list_status,
            commands::pota_list_download,
            commands::export_adif,
            commands::import_adif,
            commands::device_status,
            commands::device_pairing_file,
            commands::device_pair_from_file,
            commands::device_unpair,
            commands::handoff_write,
            commands::field_share_write,
            commands::field_share_inspect,
            commands::field_share_receive,
            commands::handoff_inspect,
            commands::handoff_receive,
            commands::handoff_send,
            commands::handoff_listen_status,
            commands::handoff_set_listening,
            commands::handoff_pair_answer,
            commands::handoff_find,
            commands::handoff_pair_start,
            commands::handoff_pair_finish,
            commands::handoff_check,
            commands::handoff_history,
            commands::export_score_sheet,
            commands::rig_connect,
            commands::rig_disconnect,
            commands::rig_tune,
            commands::rig_status,
            commands::keyer_info,
            commands::keyer_play,
            commands::keyer_stop,
            commands::keyer_send_cw,
            commands::wsjtx_status,
            commands::backup_now,
            commands::backup_share,
            commands::cloud_status,
            commands::settings_export,
            commands::settings_import,
            commands::cloud_connect,
            commands::cloud_disconnect,
            commands::cloud_sync_now,
            commands::backup_status,
            commands::adif_backup_status,
            commands::worked_all,
            commands::chase_get,
            commands::grids_worked,
            commands::chase_set,
            commands::bands_worked,
            commands::chat_key,
            commands::chat_key_set,
            commands::lotw_tqsl,
            commands::lotw_sync,
            commands::eqsl_test,
            commands::eqsl_upload,
            commands::eqsl_sync,
            commands::lotw_upload,
            commands::keyer_record,
            commands::rig_models,
            commands::rotator_models,
            commands::rotator_connect,
            commands::rotator_status,
            commands::rotator_turn,
            commands::rotator_turn_exact,
            commands::rotator_stop,
            commands::antenna_connect,
            commands::antenna_status,
            commands::antenna_tune,
            commands::antenna_direction,
            commands::antenna_retract,
            commands::antenna_calibrate,
            commands::flex_discover,
            commands::serial_ports,
            commands::app_version,
            commands::scp_status,
            commands::scp_download,
            commands::scp_import,
            commands::scp_lookup,
            commands::cty_status,
            commands::cty_download,
            commands::cty_import,
            commands::code_lists,
            commands::code_list_download,
            commands::code_list_import,
            commands::qrz_test,
            commands::qrz_lookup,
            commands::hamqth_test,
            commands::call_note,
            commands::set_call_note,
            commands::call_place,
            commands::dxcc_coords,
            commands::dxcc_entities,
            commands::call_places,
            commands::save_png,
            commands::save_html,
            commands::save_video,
            commands::aurora,
            commands::qrz_sync,
            commands::clublog_upload,
            commands::qrz_upload,
            commands::clublog_sync,
            commands::clublog_test,
            commands::import_confirmations,
            commands::dxped_status,
            commands::dxped_download,
            commands::conditions_status,
            commands::conditions_download,
            commands::cluster_connect,
            commands::cluster_status,
            commands::cluster_spots,
            commands::heard_reports,
            commands::heard_status,
            commands::rbn_heard,
            commands::cluster_spot,
            commands::cluster_refresh,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // macOS hands over double-clicked logs as an event, at launch or later.
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            if let tauri::RunEvent::Opened { urls } = &event {
                let paths = urls.iter().filter_map(|u| u.to_file_path().ok()).map(|p| p.display().to_string());
                if let Some(path) = open_file::log_path_in(paths) {
                    open_file::deliver(app, path);
                }
            }
            // The Dock icon clicked: the main window back in front, even minimised, hidden or off every screen.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = &event {
                mainwindow::bring_back(app);
            }
            // Quitting from the menu (⌘Q) doesn't close the window first: ask here too. An exit the app makes
            // itself (closing the window, or after asking) has a code, and goes ahead.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
                if code.is_none() && commands::hold_for_unlogged(app) {
                    api.prevent_exit();
                } else {
                    // Going: every window out of sight at once (the chat or a panel popped out stayed up while the
                    // last backup ran). Hidden, not closed: closing a page as it goes is what crashed WebKit on macOS.
                    for w in app.webview_windows().values() {
                        let _ = w.hide();
                    }
                }
            }
            if let tauri::RunEvent::Exit = event {
                let state = app.state::<AppState>();
                // Quitting during a message: unkey the radio while the connection is still there, as the message's own
                // PTT-off won't get to run. Only then: another program may be transmitting through the same radio.
                if state.keyer.status().playing.is_some() {
                    tauri::async_runtime::block_on(async {
                        let _ = tokio::time::timeout(std::time::Duration::from_secs(1), state.rig.ptt(false)).await;
                    });
                }
                state.keyer.stop();
                state.keyer.winkeyer.close();
                state.rig.shutdown();
                state.rotator.shutdown();
                // What was logged in the last moment before closing goes to the ADIF backups too.
                state.finish_adif_backups();
                // A last backup on the way out, if the database has changed: waited for here.
                let db = state.database.guard().as_ref().map(|d| d.path().to_path_buf());
                if let Some(path) = db {
                    let cfg = state.settings.guard().backup.clone();
                    if let Err(e) = backup::back_up(&cfg, &path, false) {
                        eprintln!("{e}");
                    }
                }
            }
        });
}
