//! Vídeo H.264 con el códec que trae Windows, y los colores que ese códec pide.
//!
//! Quien envía y quien recibe usan estas mismas funciones. En otros sistemas crear un códec falla.

#[cfg(not(windows))]
use std::io;

/// Un cuadro ya comprimido.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Encoded {
    /// Se puede empezar a ver desde aquí.
    pub key: bool,
    pub data: Vec<u8>,
}

/// Una imagen en NV12: el brillo de cada punto y después el color, uno por cada cuatro puntos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Una imagen en BGRA sin copiar, tal como la entrega el sistema.
#[derive(Clone, Copy)]
pub struct Pixels<'a> {
    pub width: u32,
    pub height: u32,
    /// Bytes de una fila a la siguiente.
    pub stride: usize,
    pub data: &'a [u8],
}

pub fn nv12_len(width: u32, height: u32) -> usize {
    width as usize * height as usize * 3 / 2
}

/// El tamaño al que se envía: cabe en el máximo sin deformarse, y es par porque el códec lo exige.
pub fn fit(width: u32, height: u32, max: (u32, u32)) -> (u32, u32) {
    let (w, h) = (u64::from(width.max(1)), u64::from(height.max(1)));
    let (max_w, max_h) = (u64::from(max.0), u64::from(max.1));
    let (w, h) = if w <= max_w && h <= max_h {
        (w, h)
    } else if w * max_h >= h * max_w {
        (max_w, h * max_w / w)
    } else {
        (w * max_h / h, max_h)
    };
    // Por debajo de esto el códec de Windows no trabaja.
    ((w as u32 & !1).max(64), (h as u32 & !1).max(64))
}

/// BGRA a NV12 (BT.709, rango limitado), cambiando el tamaño si hace falta.
pub fn to_nv12(from: Pixels<'_>, width: u32, height: u32, out: &mut Image) {
    let (w, h) = (width as usize, height as usize);
    out.width = width;
    out.height = height;
    out.data.resize(nv12_len(width, height), 0);
    let (from_w, from_h) = (from.width as usize, from.height as usize);
    if from_w == 0 || from_h == 0 || from.data.len() < from.stride * (from_h - 1) + from_w * 4 {
        out.data[..w * h].fill(16);
        out.data[w * h..].fill(128);
        return;
    }
    let same = from_w == w && from_h == h;
    let columns: Vec<usize> = (0..w).map(|x| (x * 2 + 1) * from_w / (w * 2) * 4).collect();
    let row = |y: usize| {
        let y = if same { y } else { (y * 2 + 1) * from_h / (h * 2) };
        &from.data[y * from.stride..][..from_w * 4]
    };
    let (luma, chroma) = out.data.split_at_mut(w * h);
    for ((pair, colors), y) in luma.chunks_exact_mut(w * 2).zip(chroma.chunks_exact_mut(w)).zip((0..h).step_by(2)) {
        let rows = [row(y), row(y + 1)];
        let (top, bottom) = pair.split_at_mut(w);
        for x in (0..w).step_by(2) {
            let mut sum = [0i32; 3];
            for (line, source) in [&mut *top, &mut *bottom].into_iter().zip(rows) {
                for x in [x, x + 1] {
                    let at = columns[x];
                    let [b, g, r] = [source[at], source[at + 1], source[at + 2]].map(i32::from);
                    line[x] = ((47 * r + 157 * g + 16 * b + 128 >> 8) + 16) as u8;
                    sum = [sum[0] + b, sum[1] + g, sum[2] + r];
                }
            }
            let [b, g, r] = sum;
            colors[x] = ((-26 * r - 86 * g + 112 * b + 512 >> 10) + 128) as u8;
            colors[x + 1] = ((112 * r - 102 * g - 10 * b + 512 >> 10) + 128) as u8;
        }
    }
}

/// NV12 a BGRA, para enseñarla.
pub fn to_bgra(image: &Image, out: &mut Vec<u8>) {
    let (w, h) = (image.width as usize, image.height as usize);
    out.resize(w * h * 4, 255);
    if w == 0 || image.data.len() < nv12_len(image.width, image.height) {
        return;
    }
    let (luma, chroma) = image.data.split_at(w * h);
    for (y, (line, out)) in luma.chunks_exact(w).zip(out.chunks_exact_mut(w * 4)).enumerate() {
        let colors = &chroma[y / 2 * w..][..w];
        for ((pair, out), color) in line.chunks_exact(2).zip(out.chunks_exact_mut(8)).zip(colors.chunks_exact(2)) {
            let (u, v) = (i32::from(color[0]) - 128, i32::from(color[1]) - 128);
            let (blue, green, red) = (541 * u, -55 * u - 136 * v, 459 * v);
            for (light, out) in pair.iter().zip(out.chunks_exact_mut(4)) {
                let light = 298 * (i32::from(*light) - 16) + 128;
                out[0] = (light + blue >> 8).clamp(0, 255) as u8;
                out[1] = (light + green >> 8).clamp(0, 255) as u8;
                out[2] = (light + red >> 8).clamp(0, 255) as u8;
                out[3] = 255;
            }
        }
    }
}

/// Si el cuadro lleva la descripción del vídeo, sin la que no se puede empezar a leer.
#[cfg(any(windows, test))]
fn has_header(data: &[u8]) -> bool {
    data.windows(4).any(|part| part[..3] == [0, 0, 1] && part[3] & 0x1f == 7)
}

#[cfg(windows)]
mod native {
    use std::{io, mem::ManuallyDrop};

    use windows::{
        Win32::{
            Media::MediaFoundation::*,
            System::{
                Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
                Variant::VARIANT,
            },
        },
        core::{GUID, Interface},
    };

    use super::{Encoded, Image, has_header, nv12_len};
    use crate::com::Com;

    /// Media Foundation, mientras se use en este hilo.
    struct Session(Com);

    impl Session {
        fn start() -> windows::core::Result<Self> {
            let com = Com::start()?;
            // SAFETY: si se logra, se cierra en `drop`, en el mismo hilo: el códec no es `Send`.
            unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }?;
            Ok(Self(com))
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            // SAFETY: cierra lo que abrió `start`.
            let _ = unsafe { MFShutdown() };
        }
    }

    fn pair(high: u32, low: u32) -> u64 {
        u64::from(high) << 32 | u64::from(low)
    }

    fn video_type(subtype: &GUID, width: u32, height: u32, fps: u32) -> windows::core::Result<IMFMediaType> {
        // SAFETY: el tipo es nuevo y solo recibe valores.
        unsafe {
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, subtype)?;
            kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
            kind.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
            kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            Ok(kind)
        }
    }

    fn sample(data: &[u8], time: i64, duration: i64) -> windows::core::Result<IMFSample> {
        // SAFETY: se escribe dentro del búfer, que mide lo que se pidió, y se suelta antes de usarlo.
        unsafe {
            let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut at = std::ptr::null_mut();
            buffer.Lock(&mut at, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), at, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(duration)?;
            Ok(sample)
        }
    }

    enum Output {
        Sample(IMFSample),
        /// Hay que acordar otra vez cómo sale.
        Changed,
        Nothing,
    }

    fn output(codec: &IMFTransform) -> windows::core::Result<Output> {
        // SAFETY: la muestra vive hasta el final; lo que devuelva el códec se recoge una sola vez.
        unsafe {
            let info = codec.GetOutputStreamInfo(0)?;
            let own = info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32) != 0;
            let given = if own {
                None
            } else {
                let sample = MFCreateSample()?;
                sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.max(1))?)?;
                Some(sample)
            };
            let mut slot = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(given), ..Default::default() }];
            let mut status = 0;
            let result = codec.ProcessOutput(0, &mut slot, &mut status);
            let [mut slot] = slot;
            let sample = ManuallyDrop::take(&mut slot.pSample);
            ManuallyDrop::drop(&mut slot.pEvents);
            match result {
                Ok(()) => Ok(sample.map_or(Output::Nothing, Output::Sample)),
                Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Output::Nothing),
                Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => Ok(Output::Changed),
                Err(error) => Err(error),
            }
        }
    }

    fn read<T>(sample: &IMFSample, with: impl FnOnce(&[u8]) -> T) -> windows::core::Result<T> {
        // SAFETY: el búfer queda sujeto mientras se lee, y mide `len`.
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut at, mut len) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut at, None, Some(&mut len))?;
            let read = with(std::slice::from_raw_parts(at, len as usize));
            buffer.Unlock()?;
            Ok(read)
        }
    }

    fn begin(codec: &IMFTransform) -> windows::core::Result<()> {
        // SAFETY: son avisos sin punteros.
        unsafe {
            codec.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            codec.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
        }
    }

    /// Comprime. Se queda en el hilo que lo creó.
    pub struct Encoder {
        codec: IMFTransform,
        settings: Option<ICodecAPI>,
        width: u32,
        height: u32,
        duration: i64,
        header: Vec<u8>,
        _session: Session,
    }

    impl Encoder {
        pub fn new(width: u32, height: u32, fps: u32, bits_per_second: u32) -> io::Result<Self> {
            Ok(Self::create(width, height, fps.max(1), bits_per_second)?)
        }

        fn create(width: u32, height: u32, fps: u32, bits: u32) -> windows::core::Result<Self> {
            let session = Session::start()?;
            // SAFETY: el códec es nuevo y solo lo usa este hilo; los valores viven durante cada llamada.
            unsafe {
                let codec: IMFTransform = CoCreateInstance(&CLSID_MSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)?;
                let settings = codec.cast::<ICodecAPI>().ok();
                if let Some(settings) = &settings {
                    // Un códec que no admita alguno sigue sirviendo, con más retraso o más peso.
                    let _ = settings.SetValue(&CODECAPI_AVEncCommonRateControlMode, &VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32));
                    let _ = settings.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bits));
                    let _ = settings.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true));
                    // Uno completo cada diez segundos; los demás se piden cuando alguien entra.
                    let _ = settings.SetValue(&CODECAPI_AVEncMPVGOPSize, &VARIANT::from(fps * 10));
                }
                let out = video_type(&MFVideoFormat_H264, width, height, fps)?;
                out.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
                out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
                codec.SetOutputType(0, &out, 0)?;
                codec.SetInputType(0, &video_type(&MFVideoFormat_NV12, width, height, fps)?, 0)?;
                let kind = codec.GetOutputCurrentType(0)?;
                let mut header = vec![0; kind.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).unwrap_or(0) as usize];
                if !header.is_empty() {
                    kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None)?;
                }
                begin(&codec)?;
                Ok(Self { codec, settings, width, height, duration: 10_000_000 / i64::from(fps), header, _session: session })
            }
        }

        /// Cambia el peso desde el próximo cuadro, sin empezar de nuevo. Falso si el códec no sabe.
        pub fn set_bits(&mut self, bits_per_second: u32) -> bool {
            self.settings.as_ref().is_some_and(|settings| {
                // SAFETY: el valor vive durante la llamada.
                unsafe { settings.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bits_per_second)) }.is_ok()
            })
        }

        /// `time_us` crece de un cuadro al siguiente. Con `key`, este se puede ver sin los anteriores.
        pub fn encode(&mut self, image: &Image, time_us: u64, key: bool) -> io::Result<Vec<Encoded>> {
            if (image.width, image.height) != (self.width, self.height) || image.data.len() != nv12_len(self.width, self.height) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            if key && let Some(settings) = &self.settings {
                // SAFETY: el valor vive durante la llamada.
                let _ = unsafe { settings.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32)) };
            }
            let input = sample(&image.data, time_us as i64 * 10, self.duration)?;
            // SAFETY: la muestra es nueva y el códec la sujeta si la necesita después.
            unsafe { self.codec.ProcessInput(0, &input, 0) }?;
            let mut done = Vec::new();
            while let Output::Sample(out) = output(&self.codec)? {
                // SAFETY: solo lee un número de la muestra.
                let key = unsafe { out.GetUINT32(&MFSampleExtension_CleanPoint) }.unwrap_or(0) != 0;
                let data = read(&out, |data| {
                    let header = if key && !has_header(data) { self.header.as_slice() } else { &[] };
                    [header, data].concat()
                })?;
                done.push(Encoded { key, data });
            }
            Ok(done)
        }
    }

    /// Descomprime. Se queda en el hilo que lo creó.
    pub struct Decoder {
        codec: IMFTransform,
        /// Como sale del códec, que redondea el alto a 16.
        size: (u32, u32),
        _session: Session,
    }

    impl Decoder {
        pub fn new() -> io::Result<Self> {
            Ok(Self::create()?)
        }

        fn create() -> windows::core::Result<Self> {
            let session = Session::start()?;
            // SAFETY: el códec es nuevo y solo lo usa este hilo.
            unsafe {
                let codec: IMFTransform = CoCreateInstance(&CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
                if let Ok(settings) = codec.cast::<ICodecAPI>() {
                    let _ = settings.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true));
                }
                if let Ok(attributes) = codec.GetAttributes() {
                    let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
                }
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
                codec.SetInputType(0, &kind, 0)?;
                let mut decoder = Self { codec, size: (0, 0), _session: session };
                decoder.choose_output()?;
                begin(&decoder.codec)?;
                Ok(decoder)
            }
        }

        fn choose_output(&mut self) -> windows::core::Result<()> {
            for index in 0.. {
                // SAFETY: al acabarse los tipos devuelve un error, y ahí se sale.
                unsafe {
                    let kind = self.codec.GetOutputAvailableType(0, index)?;
                    if kind.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                        self.codec.SetOutputType(0, &kind, 0)?;
                        let size = kind.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
                        self.size = ((size >> 32) as u32, size as u32);
                        return Ok(());
                    }
                }
            }
            Ok(())
        }

        /// Lo que se ve, recortado a `width` por `height`: el tamaño que dijo quien envía.
        pub fn decode(&mut self, data: &[u8], time_us: u64, (width, height): (u32, u32)) -> io::Result<Vec<Image>> {
            let input = sample(data, time_us as i64 * 10, 0)?;
            // SAFETY: la muestra es nueva y el códec la sujeta si la necesita después.
            unsafe { self.codec.ProcessInput(0, &input, 0) }?;
            let mut done = Vec::new();
            loop {
                match output(&self.codec)? {
                    Output::Sample(out) => {
                        let size = self.size;
                        done.extend(read(&out, |data| crop(data, size, (width, height)))?);
                    }
                    Output::Changed => self.choose_output()?,
                    Output::Nothing => return Ok(done),
                }
            }
        }
    }

    /// `None` si lo que salió no alcanza para ese tamaño: quien envía dijo otro.
    fn crop(data: &[u8], (coded_w, coded_h): (u32, u32), (width, height): (u32, u32)) -> Option<Image> {
        if width == 0 || height == 0 || width > coded_w || height > coded_h || (width | height) & 1 != 0 {
            return None;
        }
        let (stride, rows, w, h) = (coded_w as usize, coded_h as usize, width as usize, height as usize);
        if data.len() < stride * rows * 3 / 2 {
            return None;
        }
        let mut out = Vec::with_capacity(nv12_len(width, height));
        let (luma, chroma) = data.split_at(stride * rows);
        luma.chunks_exact(stride).take(h).chain(chroma.chunks_exact(stride).take(h / 2)).for_each(|row| out.extend_from_slice(&row[..w]));
        Some(Image { width, height, data: out })
    }
}

#[cfg(windows)]
pub use native::{Decoder, Encoder};

#[cfg(not(windows))]
mod other {
    use super::{Encoded, Image, io};

    pub struct Encoder(std::convert::Infallible);
    impl Encoder {
        pub fn new(_width: u32, _height: u32, _fps: u32, _bits_per_second: u32) -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
        pub fn set_bits(&mut self, _bits_per_second: u32) -> bool {
            match self.0 {}
        }
        pub fn encode(&mut self, _image: &Image, _time_us: u64, _key: bool) -> io::Result<Vec<Encoded>> {
            match self.0 {}
        }
    }

    pub struct Decoder(std::convert::Infallible);
    impl Decoder {
        pub fn new() -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
        pub fn decode(&mut self, _data: &[u8], _time_us: u64, _size: (u32, u32)) -> io::Result<Vec<Image>> {
            match self.0 {}
        }
    }
}
#[cfg(not(windows))]
pub use other::{Decoder, Encoder};

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
        [color[0], color[1], color[2], 255].repeat((width * height) as usize)
    }

    #[test]
    fn the_size_keeps_its_shape_and_is_even() {
        assert_eq!(fit(1920, 1080, (1920, 1080)), (1920, 1080));
        assert_eq!(fit(3840, 2160, (1920, 1080)), (1920, 1080));
        assert_eq!(fit(1000, 3000, (1920, 1080)), (360, 1080));
        assert_eq!(fit(801, 601, (1920, 1080)), (800, 600));
        assert_eq!(fit(0, 0, (1920, 1080)), (64, 64));
    }

    #[test]
    fn colors_come_back_almost_the_same() {
        for color in [[0, 0, 0], [255, 255, 255], [30, 40, 220], [200, 90, 20], [60, 200, 60]] {
            let data = solid(80, 70, color);
            for size in [(80, 70), (64, 64), (160, 140)] {
                let mut image = Image::default();
                to_nv12(Pixels { width: 80, height: 70, stride: 320, data: &data }, size.0, size.1, &mut image);
                let mut back = Vec::new();
                to_bgra(&image, &mut back);
                assert_eq!(back.len(), (size.0 * size.1 * 4) as usize);
                for pixel in back.chunks_exact(4) {
                    assert!(pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 4), "{pixel:?} {color:?}");
                }
            }
        }
    }

    #[test]
    fn a_short_picture_is_black_instead_of_a_crash() {
        let mut image = Image::default();
        to_nv12(Pixels { width: 80, height: 70, stride: 320, data: &[9; 100] }, 64, 64, &mut image);
        let mut back = Vec::new();
        to_bgra(&image, &mut back);
        assert_eq!(back[..4], [0, 0, 0, 255]);
        assert!(has_header(&[0, 0, 0, 1, 0x67, 1]) && !has_header(&[0, 0, 0, 1, 0x65, 1]));
    }

    #[cfg(windows)]
    #[test]
    fn what_is_encoded_can_be_seen_from_any_key_frame() {
        // El alto no es múltiplo de 16: el códec lo redondea y hay que recortarlo.
        let (width, height) = (320, 184 - 2);
        let mut encoder = Encoder::new(width, height, 30, 2_000_000).unwrap();
        let mut sent = Vec::new();
        for index in 0..30u32 {
            // Una franja clara que baja sobre un fondo de color.
            let mut data = solid(width, height, [160, 60, 40]);
            let from = (index * 4 * width * 4) as usize;
            data[from..from + (width * 4 * 20) as usize].fill(230);
            let mut image = Image::default();
            to_nv12(Pixels { width, height, stride: width as usize * 4, data: &data }, width, height, &mut image);
            for part in encoder.encode(&image, u64::from(index) * 33_333, index == 15).unwrap() {
                sent.push((image.clone(), part));
            }
        }
        // Sin retraso: sale uno por cada uno que entra.
        assert_eq!(sent.len(), 30);
        assert!(sent[0].1.key && sent[15].1.key && !sent[1].1.key);
        for start in [0, 15] {
            let mut decoder = Decoder::new().unwrap();
            let mut seen = 0;
            for (index, (image, part)) in sent.iter().enumerate().skip(start) {
                for shown in decoder.decode(&part.data, index as u64 * 33_333, (width, height)).unwrap() {
                    let original = &sent[start + seen].0;
                    let far: u64 = shown.data.iter().zip(&original.data).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
                    assert_eq!((shown.width, shown.height), (width, height));
                    assert!(far / (shown.data.len() as u64) < 6, "desde {start}, cuadro {seen}: {far}");
                    seen += 1;
                }
                let _ = image;
            }
            assert!(seen >= 14, "desde {start}: {seen}");
        }
        assert!(encoder.encode(&Image::default(), 0, false).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn the_weight_changes_without_starting_again() {
        let (width, height) = (640, 360);
        let mut encoder = Encoder::new(width, height, 30, 6_000_000).unwrap();
        let mut noise = 1u32;
        let mut second = |encoder: &mut Encoder, from: u64| {
            let mut bytes = 0;
            for index in from..from + 30 {
                let mut random = |range: u32| {
                    noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (noise >> 16) % range
                };
                // Cuadros grandes con grano encima, distintos cada vez: con poco peso se pierde el grano. Con puro
                // ruido no hay nada que quitar, y pesa lo mismo se pida lo que se pida.
                let blocks: Vec<u32> = (0..40).map(|_| 70 + random(90)).collect();
                let data = (0..nv12_len(width, height))
                    .map(|at| (blocks[(at / 16 + at / (width as usize * 16) * 7) % blocks.len()] + random(24)) as u8)
                    .collect();
                for part in encoder.encode(&Image { width, height, data }, index * 33_333, false).unwrap() {
                    assert!(index == 0 || !part.key, "cuadro {index}");
                    bytes += part.data.len();
                }
            }
            bytes
        };
        second(&mut encoder, 0);
        let before = second(&mut encoder, 30);
        assert!(encoder.set_bits(1_500_000));
        second(&mut encoder, 60);
        let after = second(&mut encoder, 90);
        println!("un segundo: {before} bytes a 6 Mb/s y {after} a 1.5 Mb/s");
        assert!(after * 2 < before, "{before} y luego {after}");
    }

    #[cfg(windows)]
    #[test]
    fn broken_video_is_an_error_or_nothing_but_never_a_picture() {
        let mut decoder = Decoder::new().unwrap();
        for len in [1, 7, 500, 4000] {
            let noise: Vec<u8> = (0..len).map(|i: u32| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
            assert!(decoder.decode(&noise, 0, (320, 240)).unwrap_or_default().is_empty());
        }
    }
}
