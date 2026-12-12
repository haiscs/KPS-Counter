//! KPS Counter: contador de pulsaciones por segundo para Windows.
//!
//! La lógica (motor KPS, estadísticas, distribución, pestañas, configuración y perfiles) vive en
//! el crate [`kps_core`], que no depende de Win32; aquí se reexporta con los mismos nombres. Este
//! crate solo añade la integración con Windows:
//! - [`win`]: utilidades de integración con Windows (bloqueo de perfiles, mensajes, entrada).
//! - [`capture`]: hilo de captura Raw Input.
//! - [`media`]: imágenes (GDI+) y vídeo (Media Foundation), cargados solo si se usan.
//! - [`obs`]: servidor local (127.0.0.1) con la copia visual del overlay para OBS.
//! - [`startup`]: inicio automático con Windows.
//! - [`ticker`]: temporizadores de alta resolución en hilos propios.
//! - [`ui`]: interfaz gráfica Win32/GDI (overlay).

pub use kps_core::{
    assets, color, config, engine, features, filter, history, i18n, keys, layout, mouse, png,
    preset, settings, stats, tabs, tapping, update,
};

#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub(crate) mod media;
#[cfg(windows)]
pub mod obs;
#[cfg(windows)]
pub mod startup;
#[cfg(windows)]
pub mod ticker;
#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod updater;
#[cfg(windows)]
pub mod win;
