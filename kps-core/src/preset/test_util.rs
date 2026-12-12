//! Utilidades comunes de las pruebas de `preset` (y un preludio con lo que usan todas).
#![allow(unused_imports)]

pub use crate::config::*;
pub use crate::keys::KeyId;
pub use crate::preset::*;
pub use serde_json::Value;
pub use std::fs;
pub use std::path::{Path, PathBuf};

pub fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "kps-preset-test-{tag}-{}-{}",
        std::process::id(),
        now_unix()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn sample() -> Preset {
    let mut p = Preset::new("osu! principal", 1_764_612_000);
    p.config.keys = vec![
        KeyId::Z,
        KeyId::X,
        KeyId::from_code(0xE01C).unwrap(),
        KeyId::mouse_button(4).unwrap(),
        KeyId::wheel(crate::keys::Wheel::Down),
    ];
    p.config.lines = vec![2, 1, 2];
    p.config.tabs = vec![
        TabDef {
            id: 1,
            name: "Teclas".into(),
            lines: 2,
        },
        TabDef {
            id: 7,
            name: "Ratón 🖱".into(),
            lines: 1,
        },
    ];
    p.config.active_tab = 1;
    p.config.stats_scope = StatsScope::Shared;
    p.config.vertical = true;
    p.config.compact = true;
    p.config.opacity = 70;
    p.config.window = Some(WindowGeometry {
        x: -5,
        y: 10,
        width: 300,
        height: 140,
    });
    // Fila del ratón con huecos: MB4 en la columna 1 y la rueda en la 3 (en cuartos), estirada
    // a 1,5 casillas; paso de media casilla.
    p.config.columns = vec![
        (KeyId::mouse_button(4).unwrap(), 4),
        (KeyId::wheel(crate::keys::Wheel::Down), 12),
    ];
    p.config.spans = vec![(
        KeyId::wheel(crate::keys::Wheel::Down),
        crate::layout::Span { w: 6, h: 4 },
    )];
    p.config.spacing = crate::layout::Spacing::Half;
    p.config.normalize();
    p.memory = Memory {
        total_presses: 1500,
        max_kps: 23,
        max_kps_at: Some(1_764_612_345),
        per_key: vec![
            (KeyId::Z, 700),
            (KeyId::X, 700),
            (KeyId::from_code(0x2E).unwrap(), 50),
            (KeyId::mouse_button(4).unwrap(), 30),
            (KeyId::wheel(crate::keys::Wheel::Down), 20),
        ],
        sessions: 3,
        active_seconds: 5400,
        first_used_at: Some(1_764_612_000),
        last_used_at: Some(1_764_700_000),
        history: vec![SessionRecord {
            started_at: 1_764_690_000,
            ended_at: 1_764_700_000,
            presses: 300,
            max_kps: 19,
        }],
        tabs: vec![TabMemory {
            id: 7,
            max_kps: 11,
            max_kps_at: Some(1_764_695_000),
            history: vec![SessionRecord {
                started_at: 1_764_690_000,
                ended_at: 1_764_700_000,
                presses: 50,
                max_kps: 11,
            }],
        }],
        taps: vec![super::TapRecord {
            at: 1_764_700_100,
            seconds: 10,
            presses: 123,
            max_kps: 15,
            avg_kps_milli: 12_300,
            bpm_milli: 184_500,
            sd_micros: Some(8_250),
        }],
    };
    p.config.features.hold_time = true;
    p.config.features.live_graph.enabled = true;
    p.config
        .features
        .hands
        .set(KeyId::X, Some(crate::features::Hand::Left));
    p.config.features.auto_exe = "osu!.exe".into();
    p
}
