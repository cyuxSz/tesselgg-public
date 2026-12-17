use anyhow::Result;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutputDevice { pub id: String, pub name: String, pub is_virtual_sink: bool }
pub fn is_protected_voice_process(exe: &str) -> bool { matches!(exe.trim().to_lowercase().as_str(), "discord.exe" | "discordptb.exe" | "discordcanary.exe" | "vesktop.exe" | "teamspeak3.exe") }
pub fn is_virtual_audio_sink_name(name: &str) -> bool { let l = name.to_lowercase(); ["vb-audio", "cable input", "steam streaming speakers", "voicemeeter", "virtual audio"].iter().any(|p| l.contains(p)) }
#[cfg(windows)]
pub fn set_process_audio_level(target_pid: u32, volume_scalar: f32, mute: bool) -> Result<usize> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{eConsole, eRender, IAudioSessionControl, IAudioSessionControl2, IAudioSessionEnumerator, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
    let vol_c = volume_scalar.clamp(0.0, 1.0);
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let res = (|| -> Result<usize> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let mgr: IAudioSessionManager2 = en.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
            let se: IAudioSessionEnumerator = mgr.GetSessionEnumerator()?;
            let mut n = 0;
            for i in 0..se.GetCount()? {
                let c: IAudioSessionControl = se.GetSession(i)?;
                if let Ok(c2) = c.cast::<IAudioSessionControl2>() {
                    if c2.GetProcessId().ok() == Some(target_pid) {
                        if let Ok(v) = c.cast::<ISimpleAudioVolume>() {
                            let _ = v.SetMasterVolume(vol_c, std::ptr::null());
                            if v.SetMute(mute, std::ptr::null()).is_ok() { n += 1; }
                        }
                    }
                }
            }
            Ok(n)
        })();
        if init { CoUninitialize(); }
        res
    }
}
#[cfg(not(windows))]
pub fn set_process_audio_level(_pid: u32, _v: f32, _m: bool) -> Result<usize> { Ok(0) }
#[cfg(windows)]
pub fn enumerate_render_devices() -> Vec<AudioOutputDevice> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};
    let mut list = Vec::new();
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        if let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            if let Ok(col) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                for i in 0..col.GetCount().unwrap_or(0) {
                    if let Ok(dev) = col.Item(i) {
                        let id = dev.GetId().ok().map(|pw| { let s = pw.to_string().unwrap_or_default(); CoTaskMemFree(Some(pw.0 as *const _)); s }).unwrap_or_default();
                        let name = dev.OpenPropertyStore(STGM_READ).ok().and_then(|st| st.GetValue(&PKEY_Device_FriendlyName).ok()).and_then(|pv| PropVariantToStringAlloc(&pv).ok().map(|pw| { let s = pw.to_string().unwrap_or_default(); CoTaskMemFree(Some(pw.0 as *const _)); s })).unwrap_or_else(|| format!("Salida #{}", i + 1));
                        let is_virtual_sink = is_virtual_audio_sink_name(&name);
                        list.push(AudioOutputDevice { id, name, is_virtual_sink });
                    }
                }
            }
        }
        if init { CoUninitialize(); }
    }
    list
}
#[cfg(not(windows))]
pub fn enumerate_render_devices() -> Vec<AudioOutputDevice> { Vec::new() }
