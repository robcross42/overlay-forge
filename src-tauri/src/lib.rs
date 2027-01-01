mod admin_integrations;
mod secret_store;
mod status_watch;
mod ai_hub;
mod chatgpt;
mod commands;
mod computer_session;
mod db;
mod ui_preferences;
mod integrated_media;
mod hockey_inventory;
mod hockey_physical;
mod hockey_catalog_index;
mod hockey_sync;
mod hockey_sync_job;
#[cfg(all(target_os = "linux", debug_assertions))]
mod hockey_sales_trial;
#[cfg(target_os = "linux")]
mod hockey_remote_sync;
mod hockey_search;
mod hockey_watch;
mod hub_commands;
mod windows;
mod browser_auth;
mod google_oauth;
mod google_client;
mod google_session;
#[cfg(target_os = "linux")]
mod comc_credentials;
#[cfg(target_os = "linux")]
mod comc_pacing;
mod profiles;
mod projects;
use commands::{launch_product, list_products, shutdown_app};
use db::HostDatabase;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use windows::{WindowKind, WindowManager};

pub struct AppState {
    profiles: Mutex<profiles::ProfileService>,
    database: HostDatabase,
    hub: Mutex<ai_hub::AiHub>,
    windows: WindowManager,
    chatgpt: chatgpt::ChatgptService,
}
fn report(app: &tauri::AppHandle, result: Result<(), String>) {
    if let Err(error) = result {
        if let Ok(mut hub) = app.state::<AppState>().hub.lock() {
            hub.startup_message(error);
        }
        let _ = app.emit("hub-changed", ());
        let _ = app.state::<AppState>().windows.show(app, WindowKind::Main);
    }
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app,args,_| {
            // A second invocation retains typed target dispatch without starting another hub.
            report(app, commands::launch_from_arguments(app.state::<AppState>().inner(), args.into_iter().skip(1), app));
            report(app, app.state::<AppState>().windows.show(app,WindowKind::Main));
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            std::fs::create_dir_all(&root)?;
            app.manage(AppState { profiles: Mutex::new(profiles::ProfileService::new(&root).map_err(std::io::Error::other)?), database: HostDatabase::new(root.join("overlay-forge-host.sqlite3"))?, hub: Mutex::new(ai_hub::AiHub::default()), windows: WindowManager::default(), chatgpt: chatgpt::ChatgptService::new().map_err(std::io::Error::other)? });
            let state = app.state::<AppState>();
            if integrated_media::initialize(app.handle(), &root).is_err() {
                if let Ok(mut hub) = state.hub.lock() {
                    hub.startup_message("Media data could not be opened. The host remains available.".into());
                }
            }
            hockey_inventory::initialize(app.handle(), &root);
            app.manage(hockey_sync_job::HockeySyncJob::default());
            app.manage(hockey_physical::PhysicalPriceJob::default());
            hockey_watch::initialize(app.handle(), &root);
            #[cfg(target_os = "linux")]
            hockey_remote_sync::initialize(app.handle());
            admin_integrations::initialize(app.handle());
            status_watch::start(app.handle().clone());
            report(app.handle(),state.chatgpt.restore(&state.database));
            state.windows.preload(app.handle()).map_err(std::io::Error::other)?;
            report(app.handle(), app.global_shortcut().on_shortcut("Ctrl+Alt+Space", |app,_,event| {
                if event.state == ShortcutState::Pressed { report(app,app.state::<AppState>().windows.show(app,WindowKind::QuickPrompt)); }
            }).map_err(|e|format!("Ctrl+Alt+Space unavailable: {e}. Use Open quick prompt in the main app.")));
            let open = MenuItem::with_id(app,"open","Open Overlay Forge",true,None::<&str>)?;
            let quick = MenuItem::with_id(app,"quick","Quick prompt",true,None::<&str>)?;
            let quit = MenuItem::with_id(app,"quit","Quit Overlay Forge",true,None::<&str>)?;
            let menu = Menu::with_items(app,&[&open,&quick,&quit])?;
            let mut tray = TrayIconBuilder::new().tooltip("Overlay Forge — resident AI hub").menu(&menu).on_menu_event(|app,event| {
                let state = app.state::<AppState>();
                match event.id.as_ref() {
                    "open" => report(app,state.windows.show(app,WindowKind::Main)),
                    "quick" => report(app,state.windows.show(app,WindowKind::QuickPrompt)),
                    "quit" => report(app,state.windows.quit(app)),
                    _ => (),
                }
            });
            if let Some(icon) = app.default_window_icon() { tray = tray.icon(icon.clone()); }
            tray.build(app)?;
            state.windows.show(app.handle(),WindowKind::Main).map_err(std::io::Error::other)?;
            profiles::ProfileService::restore_on_startup(app.handle());
            Ok(())
        })
        .on_window_event(|window,event| {
            if let tauri::WindowEvent::CloseRequested { api,.. } = event {
                let app = window.app_handle();
                if matches!(WindowKind::from_label(window.label()), Some(WindowKind::Main | WindowKind::QuickPrompt)) {
                    api.prevent_close();
                    if let Some(kind) = WindowKind::from_label(window.label()) {
                        report(app, app.state::<AppState>().windows.hide(app, kind));
                    }
                }
            }
        })
        .invoke_handler(integrated_media::handler(tauri::generate_handler![admin_integrations::native_github_query,admin_integrations::native_local_llm_chat,hockey_inventory::hockey_inventory_query,hockey_physical::hockey_physical,hockey_physical::hockey_physical_prices_status,hockey_physical::hockey_physical_prices_start,hockey_inventory::hockey_inventory_refresh,hockey_inventory::hockey_saved_availability,hockey_inventory::hockey_saved_market,hockey_inventory::hockey_saved_sales,hockey_inventory::hockey_read_recent_sales,hockey_catalog_index::hockey_catalog_index_progress,hockey_catalog_index::hockey_catalog_index_step,hockey_sync_job::hockey_sync_status,hockey_sync_job::hockey_sync_start,hockey_sync_job::hockey_sync_stop,hockey_sync_job::hockey_sync_end,hockey_search::hockey_watchlist,hockey_search::hockey_search_profiles,hockey_search::hockey_search_save,hockey_search::hockey_search_delete,hockey_search::hockey_search_collections,hockey_search::hockey_search_save_collection,hockey_search::hockey_search_delete_collection,hockey_search::hockey_search_parse,hockey_search::hockey_search_results,hockey_search::hockey_search_collection_results,hockey_search::hockey_browse_sets,hockey_search::hockey_browse_cards,hockey_watch::hockey_watch_status,hockey_watch::hockey_watch_connect,hockey_watch::hockey_comc_remember_password,hockey_watch::hockey_comc_forget_password,hockey_watch::hockey_watch_scan,hockey_watch::hockey_watch_set_enabled,hockey_watch::hockey_watch_digest,hockey_watch::hockey_watch_ack,projects::projects_list,projects::projects_save,projects::projects_archive,projects::projects_delete,projects::projects_open_web_link,ui_preferences::navigation_preference,ui_preferences::save_navigation_preference,profiles::identity_import_google_client,profiles::identity_snapshot,profiles::identity_sign_in,profiles::identity_cancel,profiles::identity_sign_out,list_products,launch_product,shutdown_app,hub_commands::hub_snapshot,hub_commands::hub_draft,hub_commands::hub_submit,hub_commands::hub_action,hub_commands::hub_stop_all,chatgpt::chatgpt_sign_in,chatgpt::chatgpt_verify,chatgpt::chatgpt_disconnect,windows::show_main,windows::show_quick_prompt,windows::hide_quick_prompt]))
        .run(tauri::generate_context!())
        .expect("error while running Overlay Forge");
}
