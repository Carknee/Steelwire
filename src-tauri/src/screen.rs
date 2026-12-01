//! Fitting the window to the screen it opens on. The window's size in tauri.conf.json suits a desktop monitor; on a
//! laptop with display scaling (a 1920×1080 screen at 150% has about 1280×680 to use) it would open larger than the
//! screen, with its bottom edge and anything that expands there out of reach.

/// The window's opening size and its smallest size, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub size: (f64, f64),
    pub min: (f64, f64),
}

/// Share of the screen's usable area (the work area, without the taskbar) the window may cover when it opens.
const SHARE: f64 = 0.94;

/// The preferred size and minimum, shrunk where needed to fit `work` (the usable area, logical pixels). A screen with
/// room for the preferred size gets it unchanged; a smaller one gets a window that covers most of it, and the minimum
/// shrinks with it so the window can't be forced past the screen's edges.
pub fn fit(preferred: (f64, f64), min: (f64, f64), work: (f64, f64)) -> Fit {
    if work.0 <= 0.0 || work.1 <= 0.0 {
        return Fit { size: preferred, min };
    }
    let size = (preferred.0.min((work.0 * SHARE).floor()), preferred.1.min((work.1 * SHARE).floor()));
    Fit { size, min: (min.0.min(size.0), min.1.min(size.1)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFERRED: (f64, f64) = (1480.0, 920.0);
    const MIN: (f64, f64) = (1100.0, 700.0);

    #[test]
    fn a_big_screen_gets_the_preferred_size() {
        // 2560×1440 at 100%, and 1920×1080 at 100% (work area without a 48 px taskbar)
        assert_eq!(fit(PREFERRED, MIN, (2560.0, 1392.0)), Fit { size: PREFERRED, min: MIN });
        assert_eq!(fit(PREFERRED, MIN, (1920.0, 1032.0)).size, (1480.0, 920.0));
    }

    #[test]
    fn a_scaled_laptop_screen_gets_a_window_that_fits() {
        // 1920×1080 at 150%: 1280×720 logical, less the taskbar
        let f = fit(PREFERRED, MIN, (1280.0, 688.0));
        assert!(f.size.0 <= 1280.0 && f.size.1 <= 688.0, "{f:?}");
        assert_eq!(f.size, (1203.0, 646.0));
        assert_eq!(f.min, (1100.0, 646.0), "the minimum never exceeds the screen");
        // 1366×768 at 125%
        let f = fit(PREFERRED, MIN, (1092.0, 576.0));
        assert!(f.size.0 <= 1092.0 && f.min.0 <= f.size.0 && f.min.1 <= f.size.1, "{f:?}");
    }

    #[test]
    fn an_unknown_screen_keeps_the_configured_size() {
        assert_eq!(fit(PREFERRED, MIN, (0.0, 0.0)), Fit { size: PREFERRED, min: MIN });
    }
}
