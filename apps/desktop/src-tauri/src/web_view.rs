//! What shows Grev's pages: WebView2, which is a part of Windows.

use std::path::Path;
use std::sync::mpsc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Environment,
    ICoreWebView2EnvironmentOptions,
};
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler, Error,
};
use windows::Win32::Globalization::{
    GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, MAX_LOCALE_NAME,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::core::{HSTRING, PCWSTR};

/// Tauri's own choice. The last of them keeps Microsoft from being asked whether a page is safe.
const ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

/// WebView2 as Tauri asks for it, but for its crashes: see [`options`]. It keeps what it has to
/// keep in `folder`. This has to be asked for on the thread that the window is made on.
pub(crate) fn environment(folder: &Path) -> Result<ICoreWebView2Environment, Error> {
    // SAFETY: this may be asked for any number of times. Tauri does so too, but later than this.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let folder = HSTRING::from(folder);
    let options = options();
    let (give, given) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| {
            // SAFETY: the words are copied, and the objects counted, before this comes back.
            unsafe {
                CreateCoreWebView2EnvironmentWithOptions(
                    PCWSTR::null(),
                    &folder,
                    &options,
                    &handler,
                )
            }
            .map_err(Error::WindowsError)
        }),
        Box::new(move |outcome, environment| {
            outcome?;
            let _ = give.send(environment);
            Ok(())
        }),
    )?;
    given.recv().ok().flatten().ok_or(Error::TaskCanceled)
}

/// If a part of WebView2 crashes, the report on it stays on this computer. It would go to Microsoft
/// otherwise, and it holds pieces of what was in the memory, and so perhaps of the book.
fn options() -> ICoreWebView2EnvironmentOptions {
    let options = CoreWebView2EnvironmentOptions::default();
    // SAFETY: nothing else has the options yet.
    unsafe {
        options.set_additional_browser_arguments(ARGUMENTS.to_owned());
        options.set_language(language());
        options.set_is_custom_crash_reporting_enabled(true);
    }
    options.into()
}

/// The language that Windows itself is shown in, such as `en-GB`. Dates and numbers are written its
/// way.
fn language() -> String {
    let mut name = [0; MAX_LOCALE_NAME as usize];
    // SAFETY: Windows is told how long `name` is.
    let length = unsafe {
        let language = u32::from(GetUserDefaultUILanguage());
        LCIDToLocaleName(language, Some(&mut name), LOCALE_ALLOW_NEUTRAL_NAMES)
    };
    // The length counts the zero at the end.
    let length = usize::try_from(length).unwrap_or(0).saturating_sub(1);
    String::from_utf16_lossy(&name[..length])
}

#[cfg(test)]
mod tests {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2EnvironmentOptions3;
    use windows::core::{BOOL, Interface};

    use super::*;

    #[test]
    fn web_view2_takes_what_it_is_asked_for() {
        if tauri::webview_version().is_err() {
            eprintln!("This computer has no WebView2, so there is nothing to ask.");
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        environment(folder.path()).unwrap();
    }

    #[test]
    fn the_report_of_a_crash_stays_on_this_computer() {
        let options: ICoreWebView2EnvironmentOptions3 = options().cast().unwrap();
        let mut stays = BOOL::from(false);
        // SAFETY: `stays` is there for as long as this takes.
        unsafe { options.IsCustomCrashReportingEnabled(&mut stays) }.unwrap();
        assert!(stays.as_bool());
    }

    #[test]
    fn the_language_is_one_that_a_page_understands() {
        let language = language();
        assert!(language.len() >= 2, "{language:?}");
        assert!(
            language
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '-'),
            "{language:?}"
        );
    }
}
