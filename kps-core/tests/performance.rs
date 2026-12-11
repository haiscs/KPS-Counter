//! Pruebas de rendimiento para detectar regresiones.
//!
//! Los límites son muy holgados (decenas de veces por encima de lo medido en un equipo normal),
//! así que solo fallan si algo pasa a ser mucho más lento: por ejemplo, si una consulta vuelve a
//! recorrer la ventana de pulsaciones. Solo se ejecutan con optimizaciones
//! (`cargo test --release`, como en la integración continua): sin ellas las medidas no dicen nada.
#![cfg(not(debug_assertions))]

use kps_core::engine::KpsEngine;
use kps_core::keys::KeyId;
use kps_core::stats::SessionStats;
use std::hint::black_box;
use std::time::{Duration, Instant};

/// Registrar un millón de pulsaciones (2000 KPS sostenidos, dos pestañas) cuesta milisegundos.
#[test]
fn registering_a_million_presses_is_fast() {
    let t0 = Instant::now();
    let mut e = KpsEngine::new(4);
    e.set_groups(&[0, 0, 1, 1]);
    let start = Instant::now();
    for i in 0..1_000_000u64 {
        e.register((i % 4) as usize, t0 + Duration::from_micros(i * 500));
    }
    let elapsed = start.elapsed();
    let s = e.snapshot(t0 + Duration::from_micros(999_999 * 500));
    assert_eq!((s.kps, s.total), (2000, 1_000_000));
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}

/// Las estadísticas de una pestaña no dependen del tamaño de la ventana: con 200 000
/// pulsaciones de otra pestaña alrededor de la única pulsación de la pestaña consultada,
/// 100 000 consultas siguen costando milisegundos (recorrer la ventana costaría segundos).
#[test]
fn tab_queries_do_not_depend_on_the_window_size() {
    let t0 = Instant::now();
    let mut e = KpsEngine::new(2);
    e.set_groups(&[0, 1]);
    for i in 0..100_000u64 {
        e.register(1, t0 + Duration::from_nanos(i * 4_000));
    }
    let middle = t0 + Duration::from_millis(450);
    e.register(0, middle);
    for i in 0..100_000u64 {
        e.register(1, middle + Duration::from_nanos(1 + i * 4_000));
    }
    let now = t0 + Duration::from_millis(900);
    let start = Instant::now();
    for _ in 0..100_000 {
        let g = black_box(e.group_snapshot(black_box(0), now));
        assert_eq!(g.oldest, Some(middle));
    }
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_millis(250), "{elapsed:?}");
}

/// La ruta crítica completa de una pulsación con estadísticas por entrada (incluido el estado
/// para el autoguardado por pulsación) se mantiene muy por debajo de un microsegundo.
#[test]
fn session_stats_per_press_cost_stays_small() {
    let keys: Vec<KeyId> = (0..8u16)
        .map(|i| KeyId::from_code(0x10 + i).unwrap())
        .collect();
    let mut stats = SessionStats::new(&keys);
    let t0 = Instant::now();
    let start = Instant::now();
    for i in 0..200_000u64 {
        stats.register((i % 8) as usize, t0 + Duration::from_micros(i * 500));
        black_box(stats.press_record());
    }
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}

/// Medición (no es una prueba de regresión): coste real de una escritura atómica de un perfil y
/// comportamiento del autoguardado por pulsación a distintos ritmos en el disco de este equipo.
/// `cargo test -p kps-core --release --test performance -- --ignored --nocapture`
#[test]
#[ignore = "medición: imprime resultados del disco de este equipo"]
fn measure_disk_writes_and_per_press_autosave() {
    use kps_core::config::Config;
    use kps_core::preset::{
        atomic_write, now_unix, to_json, Memory, Preset, PressContext, ProfileRun, Saver,
    };
    use std::sync::atomic::Ordering;

    let dir = std::env::temp_dir().join(format!("kps-measure-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("perfil.json");
    let keys: Vec<KeyId> = (0..8u16)
        .map(|i| KeyId::from_code(0x10 + i).unwrap())
        .collect();
    let mut config = Config::default();
    config.keys = keys.clone();
    let mut preset = Preset::new("medición", now_unix());
    preset.config = config.clone();
    let text = to_json(&preset, now_unix());

    let mut times: Vec<Duration> = (0..300)
        .map(|_| {
            let start = Instant::now();
            atomic_write(&path, &text).unwrap();
            start.elapsed()
        })
        .collect();
    times.sort();
    let pct = |p: usize| times[(times.len() - 1) * p / 100];
    println!(
        "escritura atómica ({} bytes): mediana {:?}, p90 {:?}, p99 {:?}, máx. {:?}",
        text.len(),
        pct(50),
        pct(90),
        pct(99),
        times[times.len() - 1]
    );

    for kps in [20u64, 100, 500, 1000, 2000] {
        let mut stats = SessionStats::new(&keys);
        let mut saver = Saver::new();
        saver.set_context(
            Some(PressContext {
                path: path.clone(),
                name: "medición".into(),
                created_at: preset.created_at,
                config: config.clone(),
                run: ProfileRun::new(Memory::default(), now_unix()),
                session: stats.press_record(),
            }),
            false,
        );
        let sink = saver.press_sink();
        let n = (kps * 2).max(100);
        let period = Duration::from_nanos(1_000_000_000 / kps);
        let t0 = Instant::now();
        for i in 0..n {
            let at = t0 + period * i as u32;
            while Instant::now() < at {
                std::hint::spin_loop();
            }
            stats.register((i % 8) as usize, Instant::now());
            sink.send(stats.press_record());
        }
        saver.flush();
        let s = &saver.stats;
        println!(
            "{kps:>5} KPS: {} pulsaciones → {} escrituras ({:.0} %), cola máx. {}, fallos {}",
            s.press_requests.load(Ordering::Relaxed),
            s.press_writes.load(Ordering::Relaxed),
            100.0 * s.press_writes.load(Ordering::Relaxed) as f64 / n as f64,
            s.queue_peak.load(Ordering::Relaxed),
            s.failures.load(Ordering::Relaxed),
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
