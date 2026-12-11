//! KPS Counter: contador de pulsaciones por segundo para Windows.
//!
//! Módulos:
//! - [`keys`]: identificación de entradas (teclas, botones y rueda del ratón) y decodificación de
//!   eventos de teclado Raw Input.
//! - [`mouse`]: decodificación de eventos de ratón Raw Input (botones y muescas de rueda).
//! - [`filter`]: filtrado de pulsaciones (auto-repetición, teclas no monitorizadas, teclas atascadas).
//! - [`engine`]: motor KPS con ventana deslizante exacta de 1 s.
//! - [`stats`]: estadísticas de la sesión por entrada (sobreviven a cambios de la lista).
//! - [`layout`]: distribución visual de las entradas en líneas y operaciones de arrastrar y soltar.
//! - [`tabs`]: pestañas (grupos de entradas de una instancia) y sus operaciones.
//! - [`config`]: preferencias (y lector del antiguo formato INI, usado para migrar).
//! - [`preset`]: presets JSON (preferencias + memoria histórica), guardado atómico y recuperación.
//! - [`i18n`]: textos de la interfaz en inglés y español.
//! - [`settings`]: preferencias globales (idioma), comunes a todos los perfiles.
//! - [`win`]: utilidades de integración con Windows.
//! - [`capture`]: hilo de captura Raw Input.
//! - [`ui`]: interfaz gráfica Win32/GDI (overlay).
//!
//! `keys`, `mouse`, `filter`, `engine`, `stats`, `layout`, `tabs`, `config`, `preset`, `i18n` y
//! `settings` no dependen de Win32 y se prueban con datos sintéticos.

pub mod config;
pub mod engine;
pub mod filter;
pub mod i18n;
pub mod keys;
pub mod layout;
pub mod mouse;
pub mod preset;
pub mod settings;
pub mod stats;
pub mod tabs;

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
