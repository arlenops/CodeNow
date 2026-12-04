fn main() {
    tauri_build::build();
    codenow_build_env();

    // Windows: Embed Common Controls v6 manifest for test binaries
    //
    // When running `cargo test`, the generated test executables don't include
    // the standard Tauri application manifest. Without Common Controls v6,
    // `tauri::test` calls fail with STATUS_ENTRYPOINT_NOT_FOUND.
    //
    // This workaround:
    // 1. Embeds the manifest into test binaries via /MANIFEST:EMBED
    // 2. Uses /MANIFEST:NO for the main binary to avoid duplicate resources
    //    (Tauri already handles manifest embedding for the app binary)
    #[cfg(target_os = "windows")]
    {
        let manifest_path = std::path::PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("missing CARGO_MANIFEST_DIR"),
        )
        .join("common-controls.manifest");
        let manifest_arg = format!("/MANIFESTINPUT:{}", manifest_path.display());

        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg={}", manifest_arg);
        // Avoid duplicate manifest resources in binary builds.
        println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
        println!("cargo:rerun-if-changed={}", manifest_path.display());
    }
}

/// CodeNow: per-site build values, derived from the site-build variables (docs/codenow/BUILD.md).
///
/// - `CODENOW_APP_NAME`: shown in the tray and used for the login item (default "CodeNow").
/// - `CODENOW_APP_DIR_NAME`: data directory under $HOME, `.codenow` or `.codenow-<site>` so
///   clients for different sites on one computer never share state.
/// - `CODENOW_DEEPLINK_SCHEME`: browser-login callback scheme, `codenow` or `codenow-<site>`;
///   must match `plugins.deep-link.desktop.schemes` (scripts/codenow-build.mjs sets both).
/// - cfg `codenow_multi`: `VITE_CODENOW_MODE=off` builds keep the full CC Switch tray menu.
fn codenow_build_env() {
    for var in [
        "CODENOW_SITE_ID",
        "CODENOW_APP_NAME",
        "CODENOW_DEEPLINK_SCHEME",
        "VITE_CODENOW_MODE",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let site = std::env::var("CODENOW_SITE_ID")
        .ok()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    let app_name = std::env::var("CODENOW_APP_NAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "CodeNow".to_string());
    let (dir, scheme) = match &site {
        Some(site) => (format!(".codenow-{site}"), format!("codenow-{site}")),
        None => (".codenow".to_string(), "codenow".to_string()),
    };
    let scheme = std::env::var("CODENOW_DEEPLINK_SCHEME")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or(scheme);
    println!("cargo:rustc-env=CODENOW_APP_NAME={app_name}");
    println!("cargo:rustc-env=CODENOW_APP_DIR_NAME={dir}");
    println!("cargo:rustc-env=CODENOW_DEEPLINK_SCHEME={scheme}");
    println!("cargo::rustc-check-cfg=cfg(codenow_multi)");
    if std::env::var("VITE_CODENOW_MODE").as_deref() == Ok("off") {
        println!("cargo:rustc-cfg=codenow_multi");
    }
}
