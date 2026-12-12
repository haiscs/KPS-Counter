//! Motor de KPS Counter, independiente del sistema operativo y de la interfaz.
//!
//! Este crate no depende de Win32 (ni de ninguna biblioteca gráfica): solo de `std` y
//! `serde_json`. Las marcas de tiempo llegan como parámetro, así que todo funciona igual con
//! tiempos sintéticos: una interfaz Win32, una de consola, un analizador de repeticiones o las
//! pruebas usan exactamente el mismo código.
//!
//! Módulos:
//! - [`keys`]: identificación de entradas (teclas, botones y rueda del ratón) y decodificación de
//!   eventos de teclado Raw Input (a partir de sus campos numéricos).
//! - [`mouse`]: decodificación de eventos de ratón Raw Input (botones y muescas de rueda).
//! - [`filter`]: filtrado de pulsaciones (auto-repetición, teclas no monitorizadas, teclas atascadas).
//! - [`engine`]: motor KPS con ventana deslizante exacta de 1 s, incremental (O(1) por evento y
//!   por consulta, también por pestaña).
//! - [`stats`]: estadísticas de la sesión por entrada (sobreviven a cambios de la lista).
//! - [`layout`]: distribución visual de las entradas en líneas y operaciones de arrastrar y soltar.
//! - [`tabs`]: pestañas (grupos de entradas de una instancia) y sus operaciones.
//! - [`config`]: preferencias (y lector del antiguo formato INI, usado para migrar).
//! - [`preset`]: perfiles JSON (preferencias + memoria histórica), guardado atómico,
//!   recuperación y guardado en segundo plano.
//! - [`i18n`]: textos de la interfaz en inglés y español.
//! - [`settings`]: preferencias globales (idioma), comunes a todos los perfiles.
//! - [`tapping`]: prueba de tapping (cuenta atrás, duración fija, KPS, BPM y consistencia).
//! - [`features`]: funciones 2.0.0 de cada perfil (gráfica, manos, mapa de calor, temas…).
//! - [`assets`]: imágenes y vídeos de los perfiles (carpetas, nombres, copiar y renombrar).
//! - [`history`]: series de las gráficas del historial y exportación a CSV.
//! - [`png`]: codificador PNG mínimo (fotogramas para OBS).
//! - [`update`]: actualizaciones desde las Releases (versiones, SHA-256, log).
//! - [`color`]: colores 0xRRGGBB en RGB y HEX (campos sincronizados de la ventana de ajustes).

pub mod assets;
pub mod color;
pub mod config;
pub mod engine;
pub mod features;
pub mod filter;
pub mod history;
pub mod i18n;
pub mod keys;
pub mod layout;
pub mod mouse;
pub mod png;
pub mod preset;
pub mod settings;
pub mod stats;
pub mod tabs;
pub mod tapping;
pub mod update;
