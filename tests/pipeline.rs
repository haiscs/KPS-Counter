//! Prueba de la cadena completa decodificación → filtro → motor con un flujo sintético de
//! eventos Raw Input (independiente de Windows).

use kps_counter::engine::KpsEngine;
use kps_counter::filter::{Outcome, PressFilter};
use kps_counter::keys::{decode_raw, KeyId, RI_KEY_BREAK, RI_KEY_E0};
use std::time::{Duration, Instant};

const Z: (u16, u16) = (0x2C, 0x5A);
const X: (u16, u16) = (0x2D, 0x58);
const C: (u16, u16) = (0x2E, 0x43);

struct Pipeline {
    filter: PressFilter,
    engine: KpsEngine,
}

impl Pipeline {
    fn new(keys: &[KeyId]) -> Self {
        let filter = PressFilter::new(keys);
        let engine = KpsEngine::new(filter.keys().len());
        Pipeline { filter, engine }
    }

    fn raw(&mut self, (make, vk): (u16, u16), flags: u16, at: Instant) {
        if let Some(ev) = decode_raw(make, flags, vk, |_| 0) {
            if let Outcome::Press(slot) = self.filter.on_key(ev, at) {
                self.engine.register(slot, at);
            }
        }
    }
    fn down(&mut self, key: (u16, u16), at: Instant) {
        self.raw(key, 0, at);
    }
    fn up(&mut self, key: (u16, u16), at: Instant) {
        self.raw(key, RI_KEY_BREAK, at);
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn realistic_stream_with_autorepeat_noise_and_unmonitored_keys() {
    let t = Instant::now();
    let mut p = Pipeline::new(&[KeyId::Z, KeyId::X]);

    // Z mantenida 600 ms con auto-repetición cada 33 ms tras 250 ms de retardo.
    p.down(Z, t);
    let mut r = t + ms(250);
    while r < t + ms(600) {
        p.down(Z, r);
        r += ms(33);
    }
    // Mientras tanto, X alterna (pulsaciones simultáneas con Z mantenida).
    for i in 0..5 {
        p.down(X, t + ms(100 + i * 80));
        p.up(X, t + ms(130 + i * 80));
    }
    // Tecla no monitorizada y Shift falso intercalados: no deben contar.
    p.down(C, t + ms(200));
    p.up(C, t + ms(210));
    p.raw((0x2A, 0x10), RI_KEY_E0, t + ms(220));
    p.up(Z, t + ms(600));

    let s = p.engine.snapshot(t + ms(600));
    assert_eq!(s.per_key_total[..2], [1, 5]);
    assert_eq!(s.total, 6);
    assert_eq!(s.kps, 6);
    assert_eq!(s.max_kps, 6);

    // Nueva pulsación de Z tras soltarla: vuelve a contar.
    p.down(Z, t + ms(700));
    assert_eq!(p.engine.snapshot(t + ms(700)).per_key_total[0], 2);
    // Un segundo después de la última pulsación, el KPS vuelve a 0 pero el total se mantiene.
    let s = p.engine.snapshot(t + ms(1700));
    assert_eq!((s.kps, s.total, s.max_kps), (0, 7, 7));
}

#[test]
fn osu_style_stream_at_20_kps_for_a_minute() {
    // Alternancia Z/X a 20 KPS (50 ms entre pulsaciones, 25 ms pulsada) durante 60 s.
    let t = Instant::now();
    let mut p = Pipeline::new(&[KeyId::Z, KeyId::X]);
    for i in 0..1200u64 {
        let key = if i % 2 == 0 { Z } else { X };
        p.down(key, t + ms(i * 50));
        p.up(key, t + ms(i * 50 + 25));
    }
    let end = t + ms(1199 * 50);
    let s = p.engine.snapshot(end);
    assert_eq!(s.total, 1200);
    assert_eq!(s.kps, 20);
    assert_eq!(s.max_kps, 20);
    assert_eq!(s.per_key_kps[..2], [10, 10]);
}
