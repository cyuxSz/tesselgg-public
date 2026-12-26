//! El sonido de un solo programa, y cómo hacer sonar lo que llega de otro equipo.
//!
//! Solo se toma el del programa elegido y los que él abrió: una llamada o la música de quien invita no se
//! comparten. Siempre son 48 000 muestras por segundo, dos canales de 16 bits.

#[cfg(not(windows))]
use std::io;

pub const RATE: u32 = 48_000;
/// Bytes de una muestra de los dos canales.
pub const FRAME: usize = 4;

#[cfg(windows)]
mod native {
    use std::{io, mem::ManuallyDrop, sync::mpsc, time::Duration};

    use windows::{
        Win32::{
            Media::Audio::*,
            System::{
                Com::{
                    BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
                    StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0},
                },
                Variant::VT_BLOB,
            },
        },
        core::{Interface, Ref, implement},
    };

    use super::{FRAME, RATE};

    struct Com;
    impl Com {
        fn start() -> windows::core::Result<Self> {
            // SAFETY: si se logra, se cierra en `drop`, en el mismo hilo.
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
            Ok(Self)
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: cierra lo que abrió `start`.
            unsafe { CoUninitialize() };
        }
    }

    fn format() -> WAVEFORMATEX {
        WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * FRAME as u32,
            nBlockAlign: FRAME as u16,
            wBitsPerSample: 16,
            cbSize: 0,
        }
    }

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct Done(mpsc::Sender<()>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
        fn ActivateCompleted(&self, _operation: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
            let _ = self.0.send(());
            Ok(())
        }
    }

    /// Se queda en el hilo que lo abrió.
    pub struct Listener {
        client: IAudioClient,
        packets: IAudioCaptureClient,
        _com: Com,
    }

    impl Listener {
        /// Lo que suene en ese programa y en los que abrió.
        pub fn open(pid: u32) -> io::Result<Self> {
            Ok(Self::create(pid)?)
        }

        fn create(pid: u32) -> windows::core::Result<Self> {
            let com = Com::start()?;
            let mut wanted = AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                        TargetProcessId: pid,
                        ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                    },
                },
            };
            // Apunta a `wanted`: no se suelta, porque Windows intentaría liberar esa memoria.
            let params = ManuallyDrop::new(PROPVARIANT {
                Anonymous: PROPVARIANT_0 {
                    Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                        vt: VT_BLOB,
                        wReserved1: 0,
                        wReserved2: 0,
                        wReserved3: 0,
                        Anonymous: PROPVARIANT_0_0_0 {
                            blob: BLOB {
                                cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                                pBlobData: (&raw mut wanted).cast(),
                            },
                        },
                    }),
                },
            });
            let (tx, done) = mpsc::channel();
            let handler: IActivateAudioInterfaceCompletionHandler = Done(tx).into();
            // SAFETY: los parámetros viven hasta que la operación termina o se abandona; Windows los copia
            // al empezar. El formato vive durante `Initialize`.
            unsafe {
                let operation = ActivateAudioInterfaceAsync(
                    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*params), &handler,
                )?;
                if done.recv_timeout(Duration::from_secs(5)).is_err() {
                    return Err(windows::Win32::Foundation::E_ABORT.into());
                }
                let (mut result, mut client) = (windows::core::HRESULT(0), None);
                operation.GetActivateResult(&mut result, &mut client)?;
                result.ok()?;
                let client: IAudioClient = client.ok_or_else(windows::core::Error::empty)?.cast()?;
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, &format(), None)?;
                let packets = client.GetService()?;
                client.Start()?;
                Ok(Self { client, packets, _com: com })
            }
        }

        /// Añade a `out` lo que haya sonado desde la última vez. No espera.
        pub fn read(&mut self, out: &mut Vec<u8>) -> io::Result<()> {
            Ok(self.take(out)?)
        }

        fn take(&mut self, out: &mut Vec<u8>) -> windows::core::Result<()> {
            // SAFETY: cada paquete se lee entero mientras está sujeto y se devuelve una vez.
            unsafe {
                while self.packets.GetNextPacketSize()? > 0 {
                    let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                    self.packets.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let len = frames as usize * FRAME;
                    if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                        out.resize(out.len() + len, 0);
                    } else {
                        out.extend_from_slice(std::slice::from_raw_parts(data, len));
                    }
                    self.packets.ReleaseBuffer(frames)?;
                }
            }
            Ok(())
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            // SAFETY: el cliente sigue vivo.
            let _ = unsafe { self.client.Stop() };
        }
    }

    /// Los altavoces de este equipo. Se queda en el hilo que lo abrió.
    pub struct Speaker {
        client: IAudioClient,
        buffer: IAudioRenderClient,
        size: u32,
        _com: Com,
    }

    impl Speaker {
        pub fn open() -> io::Result<Self> {
            Ok(Self::create()?)
        }

        fn create() -> windows::core::Result<Self> {
            let com = Com::start()?;
            // SAFETY: las interfaces se piden con su tipo; el formato vive durante `Initialize`.
            unsafe {
                let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let client: IAudioClient = devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
                let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &format(), None)?;
                let (size, buffer) = (client.GetBufferSize()?, client.GetService()?);
                client.Start()?;
                Ok(Self { client, buffer, size, _com: com })
            }
        }

        /// Hace sonar lo que quepa y dice cuántos bytes tomó. Lo que sobre llegó tarde: esperarlo
        /// atrasaría el sonido para siempre.
        pub fn play(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(self.put(data)?)
        }

        fn put(&mut self, data: &[u8]) -> windows::core::Result<usize> {
            // SAFETY: se escriben solo los huecos que Windows acaba de dar.
            unsafe {
                let free = self.size.saturating_sub(self.client.GetCurrentPadding()?);
                let frames = (data.len() / FRAME).min(free as usize);
                if frames == 0 {
                    return Ok(0);
                }
                let to = self.buffer.GetBuffer(frames as u32)?;
                std::ptr::copy_nonoverlapping(data.as_ptr(), to, frames * FRAME);
                self.buffer.ReleaseBuffer(frames as u32, 0)?;
                Ok(frames * FRAME)
            }
        }
    }

    impl Drop for Speaker {
        fn drop(&mut self) {
            // SAFETY: el cliente sigue vivo.
            let _ = unsafe { self.client.Stop() };
        }
    }
}

#[cfg(windows)]
pub use native::{Listener, Speaker};

#[cfg(not(windows))]
mod other {
    use super::io;

    pub struct Listener(std::convert::Infallible);
    impl Listener {
        pub fn open(_pid: u32) -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
        pub fn read(&mut self, _out: &mut Vec<u8>) -> io::Result<()> {
            match self.0 {}
        }
    }

    pub struct Speaker(std::convert::Infallible);
    impl Speaker {
        pub fn open() -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
        pub fn play(&mut self, _data: &[u8]) -> io::Result<usize> {
            match self.0 {}
        }
    }
}
#[cfg(not(windows))]
pub use other::{Listener, Speaker};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn listening_to_a_program_works_without_speakers() {
        // No todos los equipos tienen altavoces; escuchar a un programa no los necesita.
        let mut listener = Listener::open(std::process::id()).unwrap();
        let mut heard = Vec::new();
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            listener.read(&mut heard).unwrap();
        }
        assert_eq!(heard.len() % FRAME, 0);
        if let Ok(mut speaker) = Speaker::open() {
            let taken = speaker.play(&vec![0; RATE as usize * FRAME]).unwrap();
            assert!(taken > 0 && taken < RATE as usize * FRAME, "{taken}");
        }
    }
}
