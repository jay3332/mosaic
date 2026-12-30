//! What the parts of CoreAudio have in common.

use std::ffi::c_void;

#[cfg(any(feature = "camera", feature = "record"))]
use objc2::{class, msg_send_id, rc::Retained, runtime::AnyObject};
#[cfg(any(feature = "camera", feature = "record"))]
use objc2_foundation::NSString;

/// 0 if it worked.
pub(crate) type Status = i32;

/// Four letters, as CoreAudio names things.
pub(crate) const fn code(letters: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*letters)
}

/// What is missing if the bundle of the program doesn't say why it wants something: the system ends such a program as soon as it asks the person. For one
/// that isn't in a bundle, as while it is written, the terminal has said it.
#[cfg(any(feature = "camera", feature = "record"))]
pub(crate) fn unsaid(key: &str) -> Option<String> {
    let name = NSString::from_str(key);
    // SAFETY: plain queries with the documented types.
    let (is_bundle, is_said) = unsafe {
        let bundle: Retained<AnyObject> = msg_send_id![class!(NSBundle), mainBundle];
        let id: Option<Retained<AnyObject>> = msg_send_id![&bundle, bundleIdentifier];
        let text: Option<Retained<AnyObject>> =
            msg_send_id![&bundle, objectForInfoDictionaryKey: &*name];
        (id.is_some(), text.is_some())
    };
    (is_bundle && !is_said).then(|| format!("the Info.plist of the app has no {key}"))
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct StreamDescription {
    pub rate: f64,
    pub format: u32,
    pub flags: u32,
    pub bytes_per_packet: u32,
    pub frames_per_packet: u32,
    pub bytes_per_frame: u32,
    pub channels: u32,
    pub bits: u32,
    pub reserved: u32,
}

#[repr(C)]
pub(crate) struct Buffer {
    pub channels: u32,
    pub size: u32,
    pub place: *mut c_void,
}

#[repr(C)]
pub(crate) struct BufferList {
    pub count: u32,
    pub first: Buffer,
}

const _: () = assert!(size_of::<StreamDescription>() == 40);

/// Floats in the order of this machine, without gaps.
const FLOAT: u32 = 1 | 8;

impl StreamDescription {
    /// Floats of all channels, one after the other.
    pub fn floats(rate: u32, channels: u32) -> Self {
        let size = channels * size_of::<f32>() as u32;
        Self {
            rate: f64::from(rate),
            format: code(b"lpcm"),
            flags: FLOAT,
            bytes_per_packet: size,
            frames_per_packet: 1,
            bytes_per_frame: size,
            channels,
            bits: 32,
            reserved: 0,
        }
    }
}

#[cfg(all(test, target_os = "macos", feature = "camera", feature = "record"))]
mod tests {
    use std::process::Command;

    use super::unsaid;

    const CAMERA: &str = "NSCameraUsageDescription";

    /// Only started below, in a bundle.
    #[test]
    #[ignore = "it runs in a bundle"]
    fn says_what_is_missing() {
        println!("camera: {:?}", unsaid(CAMERA));
        println!("microphone: {:?}", unsaid("NSMicrophoneUsageDescription"));
    }

    #[test]
    fn a_bundle_without_a_reason_is_known_before_the_system_ends_it() {
        assert_eq!(unsaid(CAMERA), None);
        let app = std::env::temp_dir().join(format!("mosaic-reasons-{}.app", std::process::id()));
        let program = app.join("Contents/MacOS/reasons");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        let info = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
             <key>CFBundleIdentifier</key><string>org.mosaic.reasons</string>\
             <key>CFBundleExecutable</key><string>reasons</string>\
             <key>{CAMERA}</key><string>To scan.</string></dict></plist>\n"
        );
        std::fs::write(app.join("Contents/Info.plist"), info).unwrap();
        let mut run = Command::new(&program);
        run.args(["--ignored", "--nocapture", "says_what_is_missing"]);
        let said = run.output().unwrap().stdout;
        std::fs::remove_dir_all(&app).unwrap();
        let said = String::from_utf8_lossy(&said);
        assert!(said.contains("camera: None"), "{said}");
        let missing =
            "microphone: Some(\"the Info.plist of the app has no NSMicrophoneUsageDescription\")";
        assert!(said.contains(missing), "{said}");
    }
}
