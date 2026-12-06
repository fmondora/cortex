//! T11: dove aprire la finestra, deciso in Rust **prima** di `WebviewWindowBuilder` (niente salti).
//!
//! La geometria salvata vale se la sua barra del titolo sta almeno in parte su uno schermo di
//! adesso. Altrimenti (monitor staccato) la finestra va al centro dello schermo principale, con la
//! stessa dimensione ridotta allo schermo. Massimizzata e schermo intero si ripristinano.
//! Tutto in punti (logici), come `WebviewWindowBuilder::position` e `inner_size`.

use crate::app_state::WindowGeometry;

/// La dimensione di sempre (T0) e la minima della finestra.
pub const DEFAULT_SIZE: (f64, f64) = (1280.0, 820.0);
pub const MIN_SIZE: (f64, f64) = (900.0, 600.0);
/// Quanto della barra del titolo deve stare su uno schermo perché la finestra si possa prendere:
/// almeno 100 punti di larghezza per 20 di altezza (la striscia alta 30 punti in cima).
const TITLE_STRIP: f64 = 30.0;
const VISIBLE_W: f64 = 100.0;
const VISIBLE_H: f64 = 20.0;

/// Un rettangolo in punti (la zona utile di uno schermo, senza barra dei menu e Dock).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    fn intersection(&self, o: &Rect) -> (f64, f64) {
        let w = (self.x + self.width).min(o.x + o.width) - self.x.max(o.x);
        let h = (self.y + self.height).min(o.y + o.height) - self.y.max(o.y);
        (w.max(0.0), h.max(0.0))
    }
}

/// Dove e quanto grande aprire la finestra.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
    pub fullscreen: bool,
    /// Vero se è la geometria salvata così com'era (non ricentrata).
    pub restored: bool,
}

/// La barra del titolo di `g` si vede su uno degli schermi?
pub fn visible_on(g: &Rect, screens: &[Rect]) -> bool {
    let strip = Rect {
        height: TITLE_STRIP.min(g.height),
        ..*g
    };
    screens.iter().any(|s| {
        let (w, h) = strip.intersection(s);
        w >= VISIBLE_W.min(g.width) && h >= VISIBLE_H.min(strip.height)
    })
}

fn centered(width: f64, height: f64, on: &Rect) -> (f64, f64, f64, f64) {
    let w = width.min(on.width).max(MIN_SIZE.0.min(on.width));
    let h = height.min(on.height).max(MIN_SIZE.1.min(on.height));
    (
        (on.x + (on.width - w) / 2.0).round(),
        (on.y + (on.height - h) / 2.0).round(),
        w.round(),
        h.round(),
    )
}

/// Sceglie la geometria. `screens`: le zone utili degli schermi di adesso; `primary`: lo schermo
/// principale (se non si sa, il primo). `None` = nessuna informazione: decide il sistema.
pub fn choose(
    saved: Option<&WindowGeometry>,
    screens: &[Rect],
    primary: Option<Rect>,
) -> Option<Placement> {
    let primary = primary.or_else(|| screens.first().copied());
    match saved {
        Some(g) => {
            let width = (g.width as f64).max(MIN_SIZE.0);
            let height = (g.height as f64).max(MIN_SIZE.1);
            let rect = Rect {
                x: g.x as f64,
                y: g.y as f64,
                width,
                height,
            };
            // Senza schermi noti non si può controllare: si prende com'era.
            if screens.is_empty() || visible_on(&rect, screens) {
                return Some(Placement {
                    x: rect.x,
                    y: rect.y,
                    width,
                    height,
                    maximized: g.maximized,
                    fullscreen: g.fullscreen,
                    restored: true,
                });
            }
            let p = primary?;
            let (x, y, w, h) = centered(width, height, &p);
            Some(Placement {
                x,
                y,
                width: w,
                height: h,
                maximized: g.maximized,
                fullscreen: g.fullscreen,
                restored: false,
            })
        }
        None => {
            let p = primary?;
            let (x, y, w, h) = centered(DEFAULT_SIZE.0, DEFAULT_SIZE.1, &p);
            Some(Placement {
                x,
                y,
                width: w,
                height: h,
                maximized: false,
                fullscreen: false,
                restored: false,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Rect = Rect {
        x: 0.0,
        y: 25.0,
        width: 1512.0,
        height: 920.0,
    };
    const RIGHT: Rect = Rect {
        x: 1512.0,
        y: 0.0,
        width: 2560.0,
        height: 1415.0,
    };

    fn geom(x: i32, y: i32, w: u32, h: u32) -> WindowGeometry {
        WindowGeometry {
            x,
            y,
            width: w,
            height: h,
            maximized: false,
            fullscreen: false,
        }
    }

    #[test]
    fn la_geometria_salvata_si_applica_com_era() {
        let g = geom(120, 80, 1440, 900);
        let p = choose(Some(&g), &[MAIN, RIGHT], Some(MAIN)).unwrap();
        assert_eq!((p.x, p.y, p.width, p.height), (120.0, 80.0, 1440.0, 900.0));
        assert!(p.restored && !p.maximized);
        // Sul secondo schermo.
        let g = geom(2000, 200, 1600, 1000);
        let p = choose(Some(&g), &[MAIN, RIGHT], Some(MAIN)).unwrap();
        assert_eq!((p.x, p.y), (2000.0, 200.0));
        assert!(p.restored);
    }

    #[test]
    fn schermo_staccato_centra_sul_principale_e_riduce() {
        // Era sul monitor a destra, che non c'è più.
        let g = geom(2000, 200, 1600, 1000);
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert!(!p.restored);
        assert_eq!((p.width, p.height), (1512.0, 920.0));
        assert_eq!((p.x, p.y), (0.0, 25.0));
        // Più piccola dello schermo: stessa dimensione, al centro.
        let g = geom(-3000, 100, 1000, 700);
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert_eq!((p.width, p.height), (1000.0, 700.0));
        assert_eq!((p.x, p.y), (256.0, 135.0));
    }

    #[test]
    fn basta_un_pezzo_di_barra_del_titolo() {
        // Quasi tutta fuori a sinistra, ma 150 punti della barra si vedono.
        let g = geom(-1290, 300, 1440, 900);
        assert!(choose(Some(&g), &[MAIN], Some(MAIN)).unwrap().restored);
        // Solo 50 punti: non basta.
        let g = geom(-1390, 300, 1440, 900);
        assert!(!choose(Some(&g), &[MAIN], Some(MAIN)).unwrap().restored);
        // Barra del titolo sotto lo schermo.
        let g = geom(100, 2000, 1440, 900);
        assert!(!choose(Some(&g), &[MAIN], Some(MAIN)).unwrap().restored);
    }

    #[test]
    fn massimizzata_e_schermo_intero_restano() {
        let mut g = geom(0, 25, 1512, 920);
        g.maximized = true;
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert!(p.maximized && !p.fullscreen);
        g.maximized = false;
        g.fullscreen = true;
        g.x = 5000; // anche su uno schermo staccato
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert!(p.fullscreen && !p.restored);
    }

    #[test]
    fn senza_stato_la_dimensione_di_sempre_al_centro() {
        let p = choose(None, &[MAIN], Some(MAIN)).unwrap();
        assert_eq!((p.width, p.height), (1280.0, 820.0));
        assert_eq!((p.x, p.y), (116.0, 75.0));
        assert_eq!(choose(None, &[], None), None);
        // Mai sotto la minima.
        let g = geom(100, 100, 300, 200);
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert_eq!((p.width, p.height), (900.0, 600.0));
    }
}
