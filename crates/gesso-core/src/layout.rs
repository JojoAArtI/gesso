//! Where surfaces go on a screen.

use gesso_api::{Anchor, Surface, SurfaceName};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Place a surface on `screen`, both in logical pixels. `bar` is the UI's bar, which the
/// other surfaces keep clear of. `height` overrides the manifest, for resized surfaces.
pub fn place(name: SurfaceName, surface: &Surface, bar: &Surface, screen: Rect, height: Option<u32>) -> Rect {
    let height = height.unwrap_or(surface.height) as f64;
    if name == SurfaceName::Bar {
        let height = height.min(screen.height);
        let y = if surface.anchor == Anchor::Top { screen.y } else { screen.y + screen.height - height };
        return Rect { x: screen.x, y, width: screen.width, height };
    }

    let bar_height = bar.height as f64;
    let area = Rect {
        y: if bar.anchor == Anchor::Top { screen.y + bar_height } else { screen.y },
        height: screen.height - bar_height,
        ..screen
    };
    let margin = surface.margin as f64;
    let width = (surface.width.unwrap_or(400) as f64).min(area.width - 2.0 * margin).max(1.0);
    let height = height.min(area.height - 2.0 * margin).max(1.0);

    use Anchor::*;
    let x = match surface.anchor {
        Left | TopLeft | BottomLeft => area.x + margin,
        Right | TopRight | BottomRight => area.x + area.width - width - margin,
        Top | Bottom | Center => area.x + (area.width - width) / 2.0,
    };
    let y = match surface.anchor {
        Top | TopLeft | TopRight => area.y + margin,
        Bottom | BottomLeft | BottomRight => area.y + area.height - height - margin,
        Left | Right | Center => area.y + (area.height - height) / 2.0,
    };
    Rect { x, y, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(anchor: Anchor, width: u32, height: u32, margin: u32) -> Surface {
        Surface { entry: "x.html".into(), width: Some(width), height, anchor, margin }
    }
    const SCREEN: Rect = Rect { x: 100.0, y: 0.0, width: 1000.0, height: 800.0 };

    #[test]
    fn bar_spans_the_screen_and_grows_away_from_its_edge() {
        let bar = surface(Anchor::Bottom, 5, 50, 9);
        let r = place(SurfaceName::Bar, &bar, &bar, SCREEN, None);
        assert_eq!(r, Rect { x: 100.0, y: 750.0, width: 1000.0, height: 50.0 });
        let r = place(SurfaceName::Bar, &bar, &bar, SCREEN, Some(300));
        assert_eq!((r.y, r.height), (500.0, 300.0));
    }

    #[test]
    fn other_surfaces_avoid_the_bar_and_fit_small_screens() {
        let bar = surface(Anchor::Bottom, 0, 50, 0);
        let s = surface(Anchor::BottomRight, 300, 200, 10);
        let r = place(SurfaceName::Launcher, &s, &bar, SCREEN, None);
        assert_eq!(r, Rect { x: 790.0, y: 540.0, width: 300.0, height: 200.0 });

        let top = surface(Anchor::Top, 0, 50, 0);
        let huge = surface(Anchor::TopLeft, 5000, 5000, 10);
        let r = place(SurfaceName::Widgets, &huge, &top, SCREEN, None);
        assert_eq!(r, Rect { x: 110.0, y: 60.0, width: 980.0, height: 730.0 });
    }
}
