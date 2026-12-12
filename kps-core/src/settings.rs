//! Preferencias globales de la aplicación (no dependen del perfil abierto).
//!
//! Se guardan en `settings.json`, en la carpeta que contiene la carpeta de presets
//! (`presets\settings.json` junto al ejecutable, o `%APPDATA%\KPS-Counter\presets\settings.json`).
//! Contiene el idioma de la interfaz y qué hacen los botones Minimizar y Cerrar. Lectura tolerante (un archivo dañado o un
//! valor desconocido equivalen al valor predeterminado, sin perder nada más) y escritura atómica
//! con el mismo mecanismo que los presets. Todas las instancias leen el mismo archivo.

use crate::i18n::Lang;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "settings.json";
/// Puerto predeterminado del servidor para OBS y el mínimo admitido (sin puertos reservados).
pub const DEFAULT_OBS_PORT: u16 = 7317;
pub const MIN_OBS_PORT: u16 = 1024;

/// Qué hace el botón Minimizar de la ventana.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MinimizeAction {
    /// Minimización normal: queda en la barra de tareas (predeterminado).
    #[default]
    Minimize,
    /// Se oculta por completo; sigue funcionando y se restaura con la bandeja o el atajo.
    Hide,
    /// Preguntar cada vez.
    Ask,
}

/// Qué hace el botón Cerrar (X) de la ventana.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloseAction {
    /// Cerrar la instancia (guarda y libera el perfil). Predeterminado (comportamiento anterior).
    #[default]
    Exit,
    /// Ocultar en segundo plano; sigue funcionando.
    Hide,
    /// Preguntar cada vez.
    Ask,
}

impl MinimizeAction {
    pub const ALL: [MinimizeAction; 3] = [Self::Minimize, Self::Hide, Self::Ask];
    pub fn code(self) -> &'static str {
        match self {
            Self::Minimize => "minimize",
            Self::Hide => "hide",
            Self::Ask => "ask",
        }
    }
}

impl CloseAction {
    pub const ALL: [CloseAction; 3] = [Self::Exit, Self::Hide, Self::Ask];
    pub fn code(self) -> &'static str {
        match self {
            Self::Exit => "exit",
            Self::Hide => "hide",
            Self::Ask => "ask",
        }
    }
}

/// Qué hace el programa con las versiones nuevas publicadas en las Releases de GitHub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdateMode {
    /// Desactivado: nunca comprueba ni pregunta.
    Never,
    /// Desactivado (preguntar): comprueba en cada apertura y, si hay versión nueva, pregunta si
    /// actualizar. Predeterminado mientras no se haya elegido otro modo.
    #[default]
    Ask,
    /// Activado: descarga sola la versión nueva y pregunta si aplicarla.
    Download,
    /// Siempre: descarga, aplica y reinicia sin preguntar.
    Always,
}

impl UpdateMode {
    pub const ALL: [UpdateMode; 4] = [Self::Never, Self::Ask, Self::Download, Self::Always];
    pub fn code(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Ask => "ask",
            Self::Download => "download",
            Self::Always => "always",
        }
    }
    pub fn parse(code: &str) -> Option<UpdateMode> {
        Self::ALL.into_iter().find(|m| m.code() == code)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub language: Lang,
    pub minimize: MinimizeAction,
    pub close: CloseAction,
    /// «Always hide» (predeterminado): Minimizar y Cerrar ocultan la ventana (como el atajo de
    /// ocultar/mostrar) sin consultar `minimize` ni `close`, que solo se usan si se desactiva.
    pub always_hide: bool,
    /// Modo de actualización elegido; `None` si todavía no se ha preguntado (primera apertura).
    pub update_mode: Option<UpdateMode>,
    /// Cambio automático de perfil según el juego en primer plano (2.0.0).
    pub auto_switch: bool,
    /// Servidor local para OBS (solo `127.0.0.1`).
    pub obs_enabled: bool,
    pub obs_port: u16,
    /// Usar la imagen universal en los perfiles sin imagen propia.
    pub universal_image: bool,
}

impl Settings {
    /// Modo de actualización en vigor (el predeterminado si aún no se eligió).
    pub fn updates(&self) -> UpdateMode {
        self.update_mode.unwrap_or_default()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Lang::default(),
            minimize: MinimizeAction::default(),
            close: CloseAction::default(),
            always_hide: true,
            update_mode: None,
            auto_switch: false,
            obs_enabled: false,
            obs_port: DEFAULT_OBS_PORT,
            universal_image: false,
        }
    }
}

/// Ruta de `settings.json` para una carpeta de presets.
pub fn path_for(presets_dir: &Path) -> PathBuf {
    presets_dir
        .parent()
        .unwrap_or(presets_dir)
        .join(SETTINGS_FILE)
}

pub fn parse(text: &str) -> Settings {
    let mut s = Settings::default();
    if let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) {
        if let Some(lang) = root
            .get("language")
            .and_then(Value::as_str)
            .and_then(Lang::parse)
        {
            s.language = lang;
        }
        let code = |k: &str| root.get(k).and_then(Value::as_str).map(str::to_owned);
        if let Some(c) = code("minimize_button") {
            if let Some(a) = MinimizeAction::ALL.into_iter().find(|a| a.code() == c) {
                s.minimize = a;
            }
        }
        if let Some(c) = code("close_button") {
            if let Some(a) = CloseAction::ALL.into_iter().find(|a| a.code() == c) {
                s.close = a;
            }
        }
        if let Some(b) = root.get("always_hide").and_then(Value::as_bool) {
            s.always_hide = b;
        }
        s.update_mode = code("updates").as_deref().and_then(UpdateMode::parse);
        let flag = |k: &str| root.get(k).and_then(Value::as_bool);
        s.auto_switch = flag("auto_switch").unwrap_or(false);
        s.universal_image = flag("universal_image").unwrap_or(false);
        if let Some(obs) = root.get("obs") {
            s.obs_enabled = obs.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            s.obs_port = obs
                .get("port")
                .and_then(Value::as_u64)
                .and_then(|p| u16::try_from(p).ok())
                .filter(|&p| p >= MIN_OBS_PORT)
                .unwrap_or(DEFAULT_OBS_PORT);
        }
    }
    s
}

pub fn to_json(s: &Settings) -> String {
    let mut root = json!({
        "schema_version": 1,
        "app": "KPS Counter",
        "language": s.language.code(),
        "minimize_button": s.minimize.code(),
        "close_button": s.close.code(),
        "always_hide": s.always_hide,
        "auto_switch": s.auto_switch,
        "universal_image": s.universal_image,
        "obs": { "enabled": s.obs_enabled, "port": s.obs_port },
    });
    if let (Some(mode), Value::Object(map)) = (s.update_mode, &mut root) {
        map.insert("updates".into(), Value::from(mode.code()));
    }
    let mut text = serde_json::to_string_pretty(&root).unwrap_or_default();
    text.push('\n');
    text
}

/// Tamaño máximo de los archivos pequeños (preferencias y configuración antigua `.ini`): ocupan
/// unos cientos de bytes; uno mayor no es suyo y no se lee.
pub const MAX_SMALL_FILE_BYTES: u64 = 1024 * 1024;

/// Lee las preferencias (valores predeterminados si el archivo no existe, está dañado o es
/// demasiado grande).
pub fn load(path: &Path) -> Settings {
    crate::preset::read_limited(path, MAX_SMALL_FILE_BYTES)
        .map(|t| parse(&t))
        .unwrap_or_default()
}

pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    crate::preset::atomic_write(path, &to_json(s))
}

/// Cambia una preferencia conservando las demás (otra instancia pudo cambiarlas).
pub fn update(path: &Path, change: impl FnOnce(&mut Settings)) -> std::io::Result<Settings> {
    let mut s = load(path);
    change(&mut s);
    save(path, &s)?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_by_default_and_choice_persists() {
        let dir = std::env::temp_dir().join(format!("kps-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let presets = dir.join("presets").join("config");
        std::fs::create_dir_all(&presets).unwrap();
        let path = path_for(&presets);
        assert_eq!(path, dir.join("presets").join("settings.json"));
        assert_eq!(load(&path).language, Lang::En, "primera ejecución: inglés");
        save(
            &path,
            &Settings {
                language: Lang::Es,
                ..Settings::default()
            },
        )
        .unwrap();
        assert_eq!(
            load(&path).language,
            Lang::Es,
            "se conserva entre ejecuciones"
        );
        update(&path, |s| s.language = Lang::En).unwrap();
        assert_eq!(load(&path).language, Lang::En);
        // Botones: predeterminados = comportamiento anterior; se guardan sin tocar el idioma.
        assert_eq!(load(&path).minimize, MinimizeAction::Minimize);
        assert_eq!(load(&path).close, CloseAction::Exit);
        update(&path, |s| {
            s.minimize = MinimizeAction::Hide;
            s.close = CloseAction::Ask;
        })
        .unwrap();
        update(&path, |s| s.language = Lang::Es).unwrap();
        let s = load(&path);
        assert_eq!(
            (s.language, s.minimize, s.close),
            (Lang::Es, MinimizeAction::Hide, CloseAction::Ask)
        );
        assert_eq!(parse(r#"{"close_button":"xyz"}"#).close, CloseAction::Exit);
        // «Always hide»: activado por defecto (también en archivos de versiones anteriores).
        assert!(s.always_hide);
        assert!(parse(r#"{"close_button":"exit"}"#).always_hide);
        update(&path, |s| s.always_hide = false).unwrap();
        let s = load(&path);
        assert!(!s.always_hide);
        assert_eq!(
            (s.minimize, s.close),
            (MinimizeAction::Hide, CloseAction::Ask)
        );
        update(&path, |s| s.language = Lang::En).unwrap();
        // Actualizaciones: sin elegir hasta la primera pregunta; luego se conserva.
        assert_eq!(load(&path).update_mode, None);
        assert_eq!(load(&path).updates(), UpdateMode::Ask);
        for mode in UpdateMode::ALL {
            update(&path, |s| s.update_mode = Some(mode)).unwrap();
            assert_eq!(load(&path).update_mode, Some(mode));
            assert!(!load(&path).always_hide, "no toca el resto");
        }
        assert_eq!(parse(r#"{"updates":"sometimes"}"#).update_mode, None);
        update(&path, |s| {
            s.auto_switch = true;
            s.obs_enabled = true;
            s.obs_port = 8123;
            s.universal_image = true;
        })
        .unwrap();
        let s = load(&path);
        assert!(s.auto_switch && s.obs_enabled && s.universal_image);
        assert_eq!(s.obs_port, 8123);
        assert_eq!(
            parse(r#"{"obs":{"enabled":true,"port":80}}"#).obs_port,
            DEFAULT_OBS_PORT
        );
        assert!(
            !parse("{}").obs_enabled,
            "las funciones nuevas empiezan desactivadas"
        );
        std::fs::write(&path, "{ dañado").unwrap();
        assert_eq!(load(&path), Settings::default());
        assert_eq!(parse(r#"{"language":"de"}"#).language, Lang::En);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
