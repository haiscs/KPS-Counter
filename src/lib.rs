//! KPS Counter: contador de pulsaciones por segundo para Windows.
//!
//! La lógica (motor KPS, estadísticas, distribución, pestañas, configuración y perfiles) vive en
//! el crate [`kps_core`], que no depende de Win32; aquí se reexporta con los mismos nombres. Este
//! crate solo añade la integración con Windows:
//! - [`win`]: utilidades de integración con Windows (bloqueo de perfiles, mensajes, entrada).
//! - [`capture`]: hilo de captura Raw Input.
//! - [`startup`]: inicio automático con Windows.
//! - [`ticker`]: temporizadores de alta resolución en hilos propios.
//! - [`ui`]: interfaz gráfica Win32/GDI (overlay).

pub use kps_core::{
    color, config, engine, filter, i18n, keys, layout, mouse, preset, settings, stats, tabs,
    tapping,
};

#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod startup;
#[cfg(windows)]
pub mod ticker;
#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod win;
