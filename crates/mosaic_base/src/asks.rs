//! What the system asks the person about before a program gets it, and where a program says why it wants it.
//!
//! The compiler sees that a program uses such a service: it reaches an intrinsic function whose name begins with that of the service.
//! Only the reason is written, as a setting of the `app`.

use std::fmt;

/// Something that people are asked for with a reason.
#[derive(PartialEq, Eq)]
pub struct Ask {
    /// The service, which is also how the names of its intrinsic functions begin.
    pub service: &'static str,
    /// The setting of an `app` that says why.
    pub setting: &'static str,
    /// What a reason can sound like.
    pub example: &'static str,
    /// The entries of `Info.plist` with the reason, on iOS and macOS.
    pub plist: &'static [&'static str],
    /// The right that a program with the hardened runtime needs on macOS, after `com.apple.security.`.
    pub right: &'static str,
    /// The permissions on Android, after `android.permission.`.
    pub android: &'static [&'static str],
    /// The parts of a device, after `android.hardware.`, without which Android wouldn't offer the program at all.
    pub parts: &'static [&'static str],
}

/// All there are, in the order of their names.
pub static ASKS: [Ask; 3] = [
    Ask {
        service: "camera",
        setting: "camera_reason",
        example: "To scan the codes of parcels.",
        plist: &["NSCameraUsageDescription"],
        right: "device.camera",
        android: &["CAMERA"],
        parts: &["camera", "camera.autofocus"],
    },
    Ask {
        service: "location",
        setting: "location_reason",
        example: "To show the weather where you are.",
        plist: &[
            "NSLocationWhenInUseUsageDescription",
            "NSLocationUsageDescription",
        ],
        right: "personal-information.location",
        android: &["ACCESS_COARSE_LOCATION", "ACCESS_FINE_LOCATION"],
        parts: &["location"],
    },
    Ask {
        service: "microphone",
        setting: "microphone_reason",
        example: "To record what you say in a note.",
        plist: &["NSMicrophoneUsageDescription"],
        right: "device.audio-input",
        android: &["RECORD_AUDIO"],
        parts: &["microphone"],
    },
];

impl Ask {
    /// That of a service.
    pub fn of_service(name: &str) -> Option<&'static Self> {
        ASKS.iter().find(|ask| ask.service == name)
    }

    /// The one whose reason this setting is.
    pub fn of_setting(name: &str) -> Option<&'static Self> {
        ASKS.iter().find(|ask| ask.setting == name)
    }

    /// Whether an intrinsic function belongs to the service.
    pub fn has(&self, intrinsic: &str) -> bool {
        let rest = intrinsic.strip_prefix(self.service);
        rest.is_some_and(|rest| rest.starts_with('.'))
    }
}

impl fmt::Debug for Ask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.service)
    }
}

#[cfg(test)]
mod tests {
    use super::{ASKS, Ask};

    #[test]
    fn names_fit_together() {
        for ask in &ASKS {
            assert_eq!(ask.setting, format!("{}_reason", ask.service));
            assert_eq!(Ask::of_service(ask.service), Some(ask));
            assert_eq!(Ask::of_setting(ask.setting), Some(ask));
            assert!(ask.has(&format!("{}.now", ask.service)));
            assert!(!ask.has(&format!("{}s.now", ask.service)) && !ask.has(ask.service));
        }
        assert!(ASKS.is_sorted_by_key(|ask| ask.service));
    }
}
