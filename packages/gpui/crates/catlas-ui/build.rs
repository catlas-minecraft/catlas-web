fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        let icons = std::env::var("DEP_GPUI_KIT_DEFAULT_ICONS_ICONS_DIR")
            .expect("gpui-kit-assets must expose its icon directory");
        println!("cargo:rustc-env=CATLAS_ICONS_DIR={icons}");
    }
}
