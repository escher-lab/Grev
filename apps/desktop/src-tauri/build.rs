/// Asks Windows for its newer controls, in the words of a program's manifest.
const NEWER_CONTROLS: &str = "type='win32' name='Microsoft.Windows.Common-Controls' \
     version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'";

fn main() {
    // A program with one of the newer controls in it does not start without a manifest that asks for
    // them. The app has one from Tauri. The programs in `tests` get theirs here.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo::rustc-link-arg-tests=/MANIFEST:EMBED");
        println!("cargo::rustc-link-arg-tests=/MANIFESTDEPENDENCY:{NEWER_CONTROLS}");
    }
    tauri_build::build()
}
