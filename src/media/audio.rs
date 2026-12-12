//! Sonido del aviso de récord: `.wav` se reproduce tal cual; `.ogg` se decodifica a PCM y se
//! reproduce desde memoria (Windows no reproduce Ogg con `PlaySound`).
//! Ogg Vorbis se decodifica en Rust puro (`lewton`), porque Media Foundation solo abre Ogg en
//! algunos equipos (depende de extensiones de la Store). Otros códecs dentro de un `.ogg`
//! (p. ej. Opus) se intentan con Media Foundation como segunda opción.

use super::video::{self, Com};
use super::{proc, wide_path};
use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use windows_sys::core::GUID;

const FIRST_AUDIO_STREAM: u32 = 0xFFFF_FFFD;
const MEDIA_TYPE_AUDIO: GUID = GUID::from_u128(0x73647561_0000_0010_8000_00aa00389b71);
const AUDIO_FORMAT_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const MF_MT_AUDIO_NUM_CHANNELS: GUID = GUID::from_u128(0x37e48bf5_645e_4c5b_89de_ada9e29b696a);
const MF_MT_AUDIO_SAMPLES_PER_SECOND: GUID =
    GUID::from_u128(0x5faeeae7_0290_4c31_9e8a_c534f68d9dba);
const MF_MT_AUDIO_BITS_PER_SAMPLE: GUID = GUID::from_u128(0xf2deb57f_40fa_4764_aa33_ed4f2d1ff669);
/// Tamaño máximo del sonido decodificado (~1 min en calidad CD).
const MAX_PCM_BYTES: usize = 12 * 1024 * 1024;

const SND_ASYNC: u32 = 0x0001;
const SND_NODEFAULT: u32 = 0x0002;
const SND_MEMORY: u32 = 0x0004;
const SND_FILENAME: u32 = 0x0002_0000;

/// Cabecera WAV PCM + datos.
pub fn wav_from_pcm(channels: u16, rate: u32, bits: u16, pcm: &[u8]) -> Vec<u8> {
    let block = channels * (bits / 8);
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// Sonido listo para reproducir.
pub enum Sound {
    /// Archivo `.wav` (se reproduce desde el disco).
    File(Vec<u16>),
    /// WAV en memoria (de un `.ogg`).
    Memory(Vec<u8>),
}

impl Sound {
    pub fn load(path: &Path) -> Result<Sound, String> {
        if !path.is_file() {
            return Err("file not found".into());
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "wav" => Ok(Sound::File(wide_path(path))),
            "ogg" => decode_vorbis(path)
                .or_else(|vorbis| decode(path).map_err(|_| vorbis))
                .map(Sound::Memory),
            _ => Err("unsupported file type".into()),
        }
    }

    /// Reproduce el sonido sin esperar (sustituye al que estuviese sonando).
    pub fn play(&self) {
        type PlaySound = unsafe extern "system" fn(*const c_void, *mut c_void, u32) -> i32;
        let Some(f) = proc("winmm.dll", "PlaySoundW") else {
            return;
        };
        // SAFETY: firma de PlaySoundW; los datos viven en `self`, que se conserva mientras suena
        // (el llamador guarda el `Sound`).
        unsafe {
            let play: PlaySound = std::mem::transmute(f);
            match self {
                Sound::File(w) => play(
                    w.as_ptr().cast(),
                    null_mut(),
                    SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
                ),
                Sound::Memory(b) => play(
                    b.as_ptr().cast(),
                    null_mut(),
                    SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                ),
            };
        }
    }
}

fn stop_all() {
    type PlaySound = unsafe extern "system" fn(*const c_void, *mut c_void, u32) -> i32;
    if let Some(f) = proc("winmm.dll", "PlaySoundW") {
        // SAFETY: PlaySoundW(NULL, NULL, 0) detiene el sonido que esté sonando en este proceso.
        unsafe {
            let play: PlaySound = std::mem::transmute(f);
            play(std::ptr::null(), null_mut(), 0);
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        // Un sonido en memoria no puede liberarse mientras suena: se detiene antes.
        if matches!(self, Sound::Memory(_)) {
            stop_all();
        }
    }
}

/// Decodifica Ogg Vorbis a WAV PCM de 16 bits.
fn decode_vorbis(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut ogg = lewton::inside_ogg::OggStreamReader::new(std::io::BufReader::new(file))
        .map_err(|e| format!("not an Ogg Vorbis file ({e})"))?;
    let channels = u16::from(ogg.ident_hdr.audio_channels).max(1);
    let rate = ogg.ident_hdr.audio_sample_rate.max(1);
    let mut pcm = Vec::new();
    while let Some(packet) = ogg
        .read_dec_packet_itl()
        .map_err(|e| format!("decode error ({e})"))?
    {
        for sample in packet {
            pcm.extend_from_slice(&sample.to_le_bytes());
        }
        if pcm.len() >= MAX_PCM_BYTES {
            break;
        }
    }
    if pcm.is_empty() {
        return Err("empty sound".into());
    }
    pcm.truncate(MAX_PCM_BYTES - MAX_PCM_BYTES % (2 * usize::from(channels)));
    Ok(wav_from_pcm(channels, rate, 16, &pcm))
}

/// Decodifica un archivo de audio con Media Foundation a WAV PCM de 16 bits.
fn decode(path: &Path) -> Result<Vec<u8>, String> {
    // SAFETY: COM iniciado en este hilo antes de usar Media Foundation; objetos propios.
    unsafe {
        if let Some(f) = proc("ole32.dll", "CoInitializeEx") {
            let init: video::CoInit = std::mem::transmute(f);
            init(null_mut(), 2); // COINIT_APARTMENTTHREADED (el hilo de la interfaz)
        }
        let api = video::api().ok_or("Media Foundation unavailable")?;
        let url = wide_path(path);
        let mut reader = null_mut();
        let hr = (api.create_reader)(url.as_ptr(), null_mut(), &mut reader);
        if hr < 0 || reader.is_null() {
            return Err(format!("cannot open the sound (0x{:08X})", hr as u32));
        }
        let reader = Com(reader);
        let select: unsafe extern "system" fn(*mut c_void, u32, i32) -> i32 =
            std::mem::transmute(reader.method(video::READER_SET_STREAM_SELECTION));
        select(reader.0, video::ALL_STREAMS, 0);
        if select(reader.0, FIRST_AUDIO_STREAM, 1) < 0 {
            return Err("no audio stream".into());
        }
        let mut mt = null_mut();
        if (api.create_media_type)(&mut mt) < 0 {
            return Err("MFCreateMediaType".into());
        }
        let mt = Com(mt);
        video::set_guid(&mt, &video::MF_MT_MAJOR_TYPE, &MEDIA_TYPE_AUDIO);
        video::set_guid(&mt, &video::MF_MT_SUBTYPE, &AUDIO_FORMAT_PCM);
        video::set_u32(&mt, &MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
        let set_type: unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut c_void) -> i32 =
            std::mem::transmute(reader.method(video::READER_SET_CURRENT_TYPE));
        if set_type(reader.0, FIRST_AUDIO_STREAM, null_mut(), mt.0) < 0 {
            return Err("no decoder for this audio format".into());
        }
        let get_type: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(reader.method(video::READER_GET_CURRENT_TYPE));
        let mut cur = null_mut();
        if get_type(reader.0, FIRST_AUDIO_STREAM, &mut cur) < 0 {
            return Err("media type".into());
        }
        let cur = Com(cur);
        let channels = video::get_u32(&cur, &MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2) as u16;
        let rate = video::get_u32(&cur, &MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(44_100);
        let bits = video::get_u32(&cur, &MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(16) as u16;
        let read: unsafe extern "system" fn(
            *mut c_void,
            u32,
            u32,
            *mut u32,
            *mut u32,
            *mut i64,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(reader.method(video::READER_READ_SAMPLE));
        let mut pcm = Vec::new();
        loop {
            let (mut index, mut flags, mut time) = (0u32, 0u32, 0i64);
            let mut sample = null_mut();
            if read(
                reader.0,
                FIRST_AUDIO_STREAM,
                0,
                &mut index,
                &mut flags,
                &mut time,
                &mut sample,
            ) < 0
                || flags & video::READERF_ERROR != 0
            {
                return Err("decode error".into());
            }
            let sample = Com(sample);
            if !sample.0.is_null() {
                let convert: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
                    std::mem::transmute(sample.method(video::SAMPLE_CONVERT_TO_CONTIGUOUS));
                let mut buffer = null_mut();
                if convert(sample.0, &mut buffer) >= 0 {
                    let buffer = Com(buffer);
                    let lock: unsafe extern "system" fn(
                        *mut c_void,
                        *mut *mut u8,
                        *mut u32,
                        *mut u32,
                    ) -> i32 = std::mem::transmute(buffer.method(video::BUFFER_LOCK));
                    let unlock: unsafe extern "system" fn(*mut c_void) -> i32 =
                        std::mem::transmute(buffer.method(video::BUFFER_UNLOCK));
                    let (mut data, mut max, mut len) = (null_mut(), 0u32, 0u32);
                    if lock(buffer.0, &mut data, &mut max, &mut len) >= 0 {
                        pcm.extend_from_slice(std::slice::from_raw_parts(data, len as usize));
                        unlock(buffer.0);
                    }
                }
            }
            if flags & video::READERF_ENDOFSTREAM != 0 || pcm.len() >= MAX_PCM_BYTES {
                break;
            }
        }
        if pcm.is_empty() {
            return Err("empty sound".into());
        }
        pcm.truncate(MAX_PCM_BYTES);
        Ok(wav_from_pcm(
            channels.max(1),
            rate.max(1),
            bits.max(8),
            &pcm,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_standard_pcm() {
        let wav = wav_from_pcm(2, 44_100, 16, &[0u8; 8]);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 44);
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into().unwrap()), 176_400);
        assert_eq!(u16::from_le_bytes(wav[32..34].try_into().unwrap()), 4);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 52);
    }

    #[test]
    fn ogg_vorbis_is_decoded_without_windows_codecs() {
        // 0,25 s de un tono de 880 Hz, mono, 22 050 Hz.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/media/testdata/beep.ogg");
        let wav = decode_vorbis(&path).expect("decode");
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1); // canales
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 22_050);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16); // bits
        let samples = (wav.len() - 44) / 2;
        assert!((5000..=6000).contains(&samples), "{samples} muestras");
        // No es silencio (el tono de prueba tiene amplitud 1/8 del máximo).
        let peak = wav[44..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
            .max()
            .unwrap();
        assert!(peak > 2000, "pico {peak}");
    }

    #[test]
    fn a_file_that_is_not_vorbis_is_rejected() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(decode_vorbis(&path).is_err());
    }
}
