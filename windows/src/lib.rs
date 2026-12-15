//! In-process Windows text service. All candidate generation lives in hoho-core.
#[cfg(any(windows, test))]
mod candidate;
#[cfg(windows)]
mod edit;
#[cfg(windows)]
mod registration;
#[cfg(windows)]
mod tsf;

#[cfg(all(test, not(windows)))]
#[path = "tsf/keys.rs"]
mod key_tests;

#[cfg(any(test, windows))]
fn profile(file: Option<&std::path::Path>) -> hoho_core::Settings {
    use hoho_core::Settings;
    if let Some(path) = file.filter(|path| {
        !matches!(path.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    }) {
        return Settings::load(path);
    }
    let mut settings = Settings::default();
    settings
        .apply_json(&serde_json::json!({
            "left_shift": "english",
            "right_shift": "english",
            "auto_punctuation": true,
        }))
        .expect("valid startup options");
    settings
}

#[cfg(windows)]
fn open_engine() -> windows_core::Result<hoho_core::Engine> {
    use hoho_core::{Engine, Learning, Lexicon, Reading, SETTINGS_FILE};
    use windows::Win32::{
        Foundation::E_FAIL,
        System::{
            SystemServices::{TIME_ZONE_ID_DAYLIGHT, TIME_ZONE_ID_STANDARD},
            Time::{GetTimeZoneInformation, TIME_ZONE_ID_INVALID, TIME_ZONE_INFORMATION},
        },
    };
    let module = registration::module_path()?;
    let root = module.parent().ok_or(E_FAIL)?;
    let lexicon = Lexicon::open_dir(root.join("dict")).map_err(|_| E_FAIL)?;
    if lexicon.dict(Reading::Quick).is_none() {
        return Err(E_FAIL.into());
    }
    // A TSF DLL runs in the client process. Do not share a writable learning
    // file or create a profile in a host's current directory.
    let path = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("hoho type").join(SETTINGS_FILE));
    let mut settings = profile(path.as_deref());
    let mut zone = TIME_ZONE_INFORMATION::default();
    let state = unsafe { GetTimeZoneInformation(&mut zone) };
    if state != TIME_ZONE_ID_INVALID {
        let extra = match state {
            TIME_ZONE_ID_DAYLIGHT => zone.DaylightBias,
            TIME_ZONE_ID_STANDARD => zone.StandardBias,
            _ => 0,
        };
        settings.utc_offset_minutes = -zone.Bias - extra;
    }
    Ok(Engine::new(lexicon, Learning::in_memory(), settings))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unreadable_profile_is_not_first_run() {
        let directory = std::env::temp_dir();
        assert!(!profile(Some(&directory)).learning);
        let missing = directory.join(format!("missing-hoho-{}.json", std::process::id()));
        assert!(profile(Some(&missing)).auto_punctuation);
    }

    #[test]
    fn first_run_and_existing_profiles_are_distinct() {
        let first = profile(None);
        assert!(first.auto_punctuation);
        assert_eq!(first.to_json()["left_shift"], "english");
        assert_eq!(first.to_json()["right_shift"], "english");
        let tmp = std::env::temp_dir().join(format!("hoho-win-test-{}.json", std::process::id()));
        std::fs::write(
            &tmp,
            r#"{"version":2,"primary":"quick","right_shift":"none"}"#,
        )
        .unwrap();
        let custom = profile(Some(&tmp));
        std::fs::remove_file(&tmp).unwrap();
        assert_eq!(custom.to_json()["primary"], "quick");
        assert_eq!(custom.to_json()["right_shift"], "none");
        assert!(!custom.auto_punctuation);
    }
}
