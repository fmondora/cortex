//! T11: where to open the window, decided in Rust **before** `WebviewWindowBuilder` (no jumps).
//!
//! The saved geometry holds if its title bar is at least partly on a current screen. Otherwise
//! (monitor unplugged) the window goes to the centre of the main screen, with the same size reduced
//! to the screen. Maximized and full screen are restored.
//! Everything in (logical) points, like `WebviewWindowBuilder::position` and `inner_size`.

use crate::app_state::WindowGeometry;

/// The usual size (T0) and the window's minimum.
pub const DEFAULT_SIZE: (f64, f64) = (1280.0, 820.0);
pub const MIN_SIZE: (f64, f64) = (900.0, 600.0);
/// How much of the title bar must be on a screen for the window to be grabbable: at least 100
/// points wide by 20 high (the 30-point strip at the top).
const TITLE_STRIP: f64 = 30.0;
const VISIBLE_W: f64 = 100.0;
const VISIBLE_H: f64 = 20.0;

/// A rectangle in points (a screen's usable area, without the menu bar and the Dock).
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

/// Where and how big to open the window.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
    pub fullscreen: bool,
    /// True if it is the saved geometry as it was (not re-centred).
    pub restored: bool,
}

/// Is the title bar of `g` visible on one of the screens?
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

/// Chooses the geometry. `screens`: the usable areas of the current screens; `primary`: the main
/// screen (if unknown, the first). `None` = no information: the system decides.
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
            // Without known screens it cannot be checked: taken as it was.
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
    fn saved_geometry_applies_as_it_was() {
        let g = geom(120, 80, 1440, 900);
        let p = choose(Some(&g), &[MAIN, RIGHT], Some(MAIN)).unwrap();
        assert_eq!((p.x, p.y, p.width, p.height), (120.0, 80.0, 1440.0, 900.0));
        assert!(p.restored && !p.maximized);
        // On the second screen.
        let g = geom(2000, 200, 1600, 1000);
        let p = choose(Some(&g), &[MAIN, RIGHT], Some(MAIN)).unwrap();
        assert_eq!((p.x, p.y), (2000.0, 200.0));
        assert!(p.restored);
    }

    #[test]
    fn unplugged_screen_centres_on_main_and_shrinks() {
        // It was on the monitor on the right, which is gone.
        let g = geom(2000, 200, 1600, 1000);
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert!(!p.restored);
        assert_eq!((p.width, p.height), (1512.0, 920.0));
        assert_eq!((p.x, p.y), (0.0, 25.0));
        // Smaller than the screen: same size, centred.
        let g = geom(-3000, 100, 1000, 700);
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert_eq!((p.width, p.height), (1000.0, 700.0));
        assert_eq!((p.x, p.y), (256.0, 135.0));
    }

    #[test]
    fn a_piece_of_title_bar_is_enough() {
        // Almost all off to the left, but 150 points of the bar are visible.
        let g = geom(-1290, 300, 1440, 900);
        assert!(choose(Some(&g), &[MAIN], Some(MAIN)).unwrap().restored);
        // Only 50 points: not enough.
        let g = geom(-1390, 300, 1440, 900);
        assert!(!choose(Some(&g), &[MAIN], Some(MAIN)).unwrap().restored);
        // Title bar below the screen.
        let g = geom(100, 2000, 1440, 900);
        assert!(!choose(Some(&g), &[MAIN], Some(MAIN)).unwrap().restored);
    }

    #[test]
    fn maximized_and_full_screen_stay() {
        let mut g = geom(0, 25, 1512, 920);
        g.maximized = true;
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert!(p.maximized && !p.fullscreen);
        g.maximized = false;
        g.fullscreen = true;
        g.x = 5000; // even on an unplugged screen
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert!(p.fullscreen && !p.restored);
    }

    #[test]
    fn without_state_the_usual_size_centred() {
        let p = choose(None, &[MAIN], Some(MAIN)).unwrap();
        assert_eq!((p.width, p.height), (1280.0, 820.0));
        assert_eq!((p.x, p.y), (116.0, 75.0));
        assert_eq!(choose(None, &[], None), None);
        // Never below the minimum.
        let g = geom(100, 100, 300, 200);
        let p = choose(Some(&g), &[MAIN], Some(MAIN)).unwrap();
        assert_eq!((p.width, p.height), (900.0, 600.0));
    }
}
