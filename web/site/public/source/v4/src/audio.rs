//! Windows Core Audio playback detection (read-only): peak level of the default render endpoint.
//! Mirrors v3/app/audio.py: return true when the default playback device is producing sound.

use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};

/// Peak value 0.0..=1.0 of the default render endpoint; None when the device/COM fails.
pub fn peak_value() -> Option<f32> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let initialized = hr.0 >= 0;
        let res = (|| -> windows::core::Result<f32> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None)?;
            meter.GetPeakValue()
        })();
        if initialized {
            CoUninitialize();
        }
        res.ok()
    }
}

/// True when the default playback endpoint is producing sound above the v3 threshold.
pub fn is_audio_playing() -> bool {
    peak_value().map(|p| p > 0.0005).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_never_panics() {
        // May be Some (real audio endpoint on the machine) or None (headless/no device).
        let p = peak_value();
        if let Some(v) = p {
            assert!(v.is_finite());
            assert!((0.0..=1.5).contains(&v));
        }
        let _ = is_audio_playing();
        let _ = is_audio_playing();
    }
}