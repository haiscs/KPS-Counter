//! Historial de un perfil: series para las gráficas y exportación a CSV.

use crate::keys::KeyId;
use crate::preset::{format_utc, Memory, SessionRecord};

/// Récord acumulado al final de cada sesión: (fin de la sesión, mejor KPS hasta entonces).
pub fn record_progression(history: &[SessionRecord]) -> Vec<(i64, u32)> {
    let mut best = 0;
    history
        .iter()
        .map(|s| {
            best = best.max(s.max_kps);
            (s.ended_at, best)
        })
        .collect()
}

/// Pulsaciones por día local: (día como número de días desde 1970 en hora local, pulsaciones).
/// `utc_offset` = segundos que hay que sumar a la hora UTC para obtener la local.
pub fn presses_per_day(history: &[SessionRecord], utc_offset: i64) -> Vec<(i64, u64)> {
    let mut out: Vec<(i64, u64)> = Vec::new();
    for s in history {
        let day = (s.started_at + utc_offset).div_euclid(86_400);
        match out.last_mut() {
            Some((d, n)) if *d == day => *n += s.presses,
            _ => match out.iter_mut().find(|(d, _)| *d == day) {
                Some((_, n)) => *n += s.presses,
                None => out.push((day, s.presses)),
            },
        }
    }
    out.sort_by_key(|&(d, _)| d);
    out
}

/// Fecha `AAAA-MM-DD` de un día contado desde 1970.
pub fn day_label(day: i64) -> String {
    let t = format_utc(day * 86_400);
    t.get(..10).unwrap_or(&t).to_owned()
}

/// Campo CSV: entre comillas si hace falta (comas, comillas o saltos de línea).
fn field(text: &str) -> String {
    // Una fórmula al principio podría ejecutarse al abrir el archivo en una hoja de cálculo.
    let text = if text.starts_with(['=', '+', '-', '@']) {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// Sesiones del historial (CSV con cabecera, separador coma, fechas UTC ISO 8601).
pub fn sessions_csv(memory: &Memory) -> String {
    let mut out = String::from("started_at,ended_at,duration_s,presses,max_kps\r\n");
    for s in &memory.history {
        out.push_str(&format!(
            "{},{},{},{},{}\r\n",
            format_utc(s.started_at),
            format_utc(s.ended_at),
            (s.ended_at - s.started_at).max(0),
            s.presses,
            s.max_kps
        ));
    }
    out
}

/// Totales por entrada (incluye las que ya no están configuradas). `label` da el nombre.
pub fn keys_csv(memory: &Memory, label: impl Fn(KeyId) -> String) -> String {
    let mut out = String::from("input,label,presses\r\n");
    let mut keys = memory.per_key.clone();
    keys.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    for (k, n) in keys {
        out.push_str(&format!("{},{},{}\r\n", k.id_string(), field(&label(k)), n));
    }
    out
}

/// Resultados de la prueba de tapping.
pub fn taps_csv(memory: &Memory) -> String {
    let mut out =
        String::from("at,seconds,presses,avg_kps,max_kps,bpm,interval_sd_ms,unstable_rate\r\n");
    for t in &memory.taps {
        let sd = t.sd_ms();
        out.push_str(&format!(
            "{},{},{},{:.3},{},{:.3},{},{}\r\n",
            format_utc(t.at),
            t.seconds,
            t.presses,
            t.avg_kps(),
            t.max_kps,
            t.bpm(),
            sd.map_or(String::new(), |v| format!("{v:.3}")),
            sd.map_or(String::new(), |v| format!("{:.2}", v * 10.0)),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::TapRecord;

    fn session(start: i64, presses: u64, max: u32) -> SessionRecord {
        SessionRecord {
            started_at: start,
            ended_at: start + 600,
            presses,
            max_kps: max,
        }
    }

    #[test]
    fn record_progression_never_goes_down() {
        let h = [session(0, 1, 5), session(1000, 1, 3), session(2000, 1, 9)];
        assert_eq!(record_progression(&h), [(600, 5), (1600, 5), (2600, 9)]);
    }

    #[test]
    fn presses_are_grouped_by_local_day() {
        let day = 86_400;
        let h = [
            session(day - 3600, 10, 1), // 23:00 UTC del día 0
            session(day + 100, 5, 1),
            session(3 * day, 7, 1),
        ];
        assert_eq!(presses_per_day(&h, 0), [(0, 10), (1, 5), (3, 7)]);
        assert_eq!(presses_per_day(&h, 2 * 3600), [(1, 15), (3, 7)], "UTC+2");
        assert_eq!(day_label(0), "1970-01-01");
    }

    #[test]
    fn csv_files_escape_fields_and_have_headers() {
        let m = Memory {
            history: vec![session(1_764_612_000, 42, 12)],
            per_key: vec![(KeyId::Z, 5), (KeyId::X, 9)],
            taps: vec![TapRecord {
                at: 1_764_612_000,
                seconds: 10,
                presses: 100,
                max_kps: 12,
                avg_kps_milli: 10_000,
                bpm_milli: 150_000,
                sd_micros: Some(12_345),
            }],
            ..Memory::default()
        };
        let s = sessions_csv(&m);
        assert_eq!(
            s,
            "started_at,ended_at,duration_s,presses,max_kps\r\n2025-12-01T18:00:00Z,2025-12-01T18:10:00Z,600,42,12\r\n"
        );
        let k = keys_csv(&m, |k| {
            if k == KeyId::X {
                "a,\"b\"".into()
            } else {
                "=cmd".into()
            }
        });
        assert_eq!(
            k,
            "input,label,presses\r\nkey:0x002D,\"a,\"\"b\"\"\",9\r\nkey:0x002C,'=cmd,5\r\n"
                .replace("key:0x002D", &KeyId::X.id_string())
                .replace("key:0x002C", &KeyId::Z.id_string())
        );
        let t = taps_csv(&m);
        assert!(
            t.ends_with(",10,100,10.000,12,150.000,12.345,123.45\r\n"),
            "{t}"
        );
    }
}
