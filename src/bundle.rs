//! Mitgelieferte GStreamer-Laufzeit finden (macOS-App, Windows-Installer).
//!
//! Die Installer legen GStreamer neben das Programm, damit niemand vorher etwas
//! installieren muss:
//!
//! - macOS: `LZ Streamer.app/Contents/Frameworks/GStreamer` mit `lib`, Plugins in `lib/gst-plugins`,
//!   Scanner in `libexec/gst` (Ordner ohne Punkt: codesign hielte `gstreamer-1.0` für ein Bündel);
//!   Programm in `Contents/MacOS`, Zertifikate in `Contents/Resources/gstreamer`
//! - Windows: `<Installationsordner>\bin\lz-streamer.exe` mit den DLLs daneben,
//!   Plugins in `lib\gstreamer-1.0`, Scanner in `libexec\gstreamer-1.0`
//!
//! Gibt es diesen Ordner nicht (Entwicklung, Linux-Paket mit System-GStreamer),
//! bleibt die Umgebung unverändert.

use std::path::{Path, PathBuf};

/// Plugin-Ordner und Scanner relativ zur Wurzel der mitgelieferten Laufzeit.
fn layout() -> (&'static str, &'static str) {
    if cfg!(target_os = "macos") { ("lib/gst-plugins", "libexec/gst") } else { ("lib/gstreamer-1.0", "libexec/gstreamer-1.0") }
}

/// Wurzel der mitgelieferten GStreamer-Laufzeit für das Programm `exe`.
pub fn root_for(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let root = if cfg!(target_os = "macos") {
        dir.join("../Frameworks/GStreamer")
    } else if cfg!(windows) {
        dir.join("..")
    } else {
        return None;
    };
    root.join(layout().0).is_dir().then_some(root)
}

/// Umgebungsvariablen für die mitgelieferte Laufzeit, ohne sie zu setzen.
pub fn environment(exe: &Path, root: &Path, cache: &Path) -> Vec<(&'static str, String)> {
    let s = |p: PathBuf| p.to_string_lossy().into_owned();
    let (plugins, libexec) = layout();
    let scanner = root.join(libexec).join(if cfg!(windows) { "gst-plugin-scanner.exe" } else { "gst-plugin-scanner" });
    let arch = std::env::consts::ARCH;
    let mut env = vec![
        // Nur die eigenen Plugins: keine Mischung mit Homebrew oder einer anderen GStreamer-Installation.
        ("GST_PLUGIN_SYSTEM_PATH_1_0", s(root.join(plugins))),
        ("GST_PLUGIN_SYSTEM_PATH", s(root.join(plugins))),
        ("GST_PLUGIN_SCANNER_1_0", s(scanner.clone())),
        ("GST_PLUGIN_SCANNER", s(scanner)),
        ("GST_REGISTRY_1_0", s(cache.join(format!("gst-registry-{}-{arch}.bin", env!("CARGO_PKG_VERSION"))))),
        ("GIO_EXTRA_MODULES", s(root.join("lib").join("gio").join("modules"))),
    ];
    // TLS (RTMPS, HTTPS-Quellen): Zertifikatsliste der Laufzeit
    let certs = [root.join("etc/ssl/certs/ca-certificates.crt"), root.join("../../Resources/gstreamer/ca-certificates.crt")]
        .into_iter()
        .find(|p| p.is_file());
    if let Some(certs) = certs && std::env::var_os("SSL_CERT_FILE").is_none() {
        env.push(("SSL_CERT_FILE", s(certs)));
    }
    // Mitgelieferte Hilfsprogramme (avmenc, avmdec) liegen neben dem Programm.
    if let Some(dir) = exe.parent() {
        let mut paths = vec![dir.to_path_buf()];
        paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
        if let Ok(p) = std::env::join_paths(paths) {
            env.push(("PATH", p.to_string_lossy().into_owned()));
        }
    }
    env
}

/// Vor allem anderen in `main` aufrufen, solange nur ein Thread läuft.
pub fn prepare() {
    let Ok(exe) = std::env::current_exe().and_then(|e| e.canonicalize()) else { return };
    let Some(root) = root_for(&exe) else { return };
    let cache = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("lz-streamer");
    let _ = std::fs::create_dir_all(&cache);
    for (k, v) in environment(&exe, &root, &cache) {
        // SAFETY: wird am Anfang von main aufgerufen, bevor Threads entstehen.
        unsafe { std::env::set_var(k, v) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_bundle_nothing_changes() {
        let dir = std::env::temp_dir().join(format!("lz-bundle-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(root_for(&dir.join("lz-streamer")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn bundle_layout_sets_only_own_plugins() {
        let base = std::env::temp_dir().join(format!("lz-bundle-{}", std::process::id()));
        let (exe_dir, root) = if cfg!(target_os = "macos") {
            let c = base.join("LZ Streamer.app/Contents");
            (c.join("MacOS"), c.join("Frameworks/GStreamer"))
        } else {
            (base.join("bin"), base.clone())
        };
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(root.join(layout().0)).unwrap();
        let exe = exe_dir.join("lz-streamer");
        let found = root_for(&exe).expect("Laufzeit gefunden");
        let env = environment(&exe, &found, &base.join("cache"));
        let get = |k: &str| env.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap();
        assert!(get("GST_PLUGIN_SYSTEM_PATH_1_0").ends_with(if cfg!(target_os = "macos") { "gst-plugins" } else { "gstreamer-1.0" }));
        assert!(get("GST_PLUGIN_SCANNER_1_0").contains("gst-plugin-scanner"));
        assert!(get("GST_REGISTRY_1_0").starts_with(&*base.join("cache").to_string_lossy()));
        assert!(get("PATH").starts_with(&*exe_dir.to_string_lossy()));
        let _ = std::fs::remove_dir_all(&base);
    }
}
