fn main() {
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/sys/module/nvidia").is_dir() {
        // Set these before Tauri starts any WebKit processes. A per-view setting
        // cannot stop the NVIDIA crash in WebKit's Skia GPU painting worker.
        if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
            std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        }
        if std::env::var_os("WEBKIT_SKIA_GPU_PAINTING_THREADS").is_none() {
            std::env::set_var("WEBKIT_SKIA_GPU_PAINTING_THREADS", "0");
        }
    }
    overlay_forge_lib::run();
}
