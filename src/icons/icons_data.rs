use super::Icon;

// Material Rounded glyphs authored as 24-grid segments/discs.
// Seg is `{ a, b, r }`; Disc is `{ c, r }`.
#[derive(Clone, Copy)]
pub(super) struct Disc {
    pub(super) c: [f32; 2],
    pub(super) r: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Seg {
    pub(super) a: [f32; 2],
    pub(super) b: [f32; 2],
    pub(super) r: f32,
}

fn seg(ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> Seg {
    Seg { a: [ax, ay], b: [bx, by], r }
}

pub(super) fn icon_geometry(icon: Icon) -> (Vec<Seg>, Vec<Disc>) {
    match icon {
        Icon::Play => (
            vec![
                seg(7.0, 5.5, 19.0, 12.0, 0.5),
                seg(19.0, 12.0, 7.0, 18.5, 0.5),
                seg(7.0, 18.5, 7.0, 5.5, 0.5),
            ],
            vec![],
        ),
        Icon::Tune => (
            vec![
                seg(3.0, 6.0, 21.0, 6.0, 0.6),
                seg(3.0, 12.0, 21.0, 12.0, 0.6),
                seg(3.0, 18.0, 21.0, 18.0, 0.6),
            ],
            vec![
                Disc { c: [8.0, 6.0], r: 2.4 },
                Disc { c: [16.0, 12.0], r: 2.4 },
                Disc { c: [10.0, 18.0], r: 2.4 },
            ],
        ),
        Icon::Refresh => (
            vec![
                seg(19.0, 14.5, 17.0, 17.5, 0.5),
                seg(17.0, 17.5, 12.0, 19.0, 0.5),
                seg(12.0, 19.0, 7.0, 17.5, 0.5),
                seg(7.0, 17.5, 5.0, 14.5, 0.5),
                seg(19.0, 9.5, 17.0, 6.5, 0.5),
                seg(17.0, 6.5, 12.0, 5.0, 0.5),
                seg(12.0, 5.0, 7.0, 6.5, 0.5),
                seg(7.0, 6.5, 5.0, 9.5, 0.5),
                seg(19.0, 14.5, 19.5, 12.0, 0.5),
                seg(19.0, 9.5, 19.5, 12.0, 0.5),
                seg(19.0, 5.0, 19.5, 9.0, 0.5),
                seg(19.5, 9.0, 15.5, 8.5, 0.5),
            ],
            vec![],
        ),
        Icon::Plus => (
            vec![seg(5.0, 12.0, 19.0, 12.0, 0.6), seg(12.0, 5.0, 12.0, 19.0, 0.6)],
            vec![],
        ),
        Icon::Minus => (vec![seg(5.0, 12.0, 19.0, 12.0, 0.6)], vec![]),
        Icon::Undo => (
            vec![
                seg(9.0, 7.5, 4.5, 12.0, 0.5),
                seg(4.5, 12.0, 9.0, 16.5, 0.5),
                seg(4.5, 12.0, 13.5, 12.0, 0.5),
                seg(13.5, 12.0, 17.0, 13.5, 0.5),
                seg(17.0, 13.5, 18.0, 16.5, 0.5),
                seg(18.0, 16.5, 17.5, 17.2, 0.5),
            ],
            vec![],
        ),
        Icon::Quit => (
            vec![
                seg(11.0, 4.5, 6.0, 4.5, 0.5),
                seg(6.0, 4.5, 4.5, 6.0, 0.5),
                seg(4.5, 6.0, 4.5, 18.0, 0.5),
                seg(4.5, 18.0, 6.0, 19.5, 0.5),
                seg(6.0, 19.5, 11.0, 19.5, 0.5),
                seg(10.0, 12.0, 20.0, 12.0, 0.5),
                seg(15.5, 7.5, 20.0, 12.0, 0.5),
                seg(20.0, 12.0, 15.5, 16.5, 0.5),
            ],
            vec![],
        ),
        Icon::Check => (
            vec![seg(5.0, 12.5, 9.5, 17.0, 0.6), seg(9.5, 17.0, 19.0, 7.5, 0.6)],
            vec![],
        ),
        // soft downward dart: a wide tip and a fading stem
        Icon::PointerFade => (
            vec![
                seg(12.0, 5.0, 6.0, 12.0, 0.6),
                seg(12.0, 5.0, 18.0, 12.0, 0.6),
                seg(12.0, 9.0, 12.0, 18.5, 0.5),
            ],
            vec![Disc { c: [12.0, 18.5], r: 1.1 }],
        ),
        // solid filled cone
        Icon::PointerCone => (
            vec![
                seg(12.0, 4.5, 5.0, 15.5, 1.0),
                seg(12.0, 4.5, 19.0, 15.5, 1.0),
                seg(5.0, 15.5, 19.0, 15.5, 0.9),
            ],
            vec![Disc { c: [12.0, 12.0], r: 5.0 }],
        ),
        Icon::Delete => (
            vec![
                seg(4.5, 7.0, 19.5, 7.0, 0.6),
                seg(10.5, 7.0, 10.5, 4.8, 0.5),
                seg(13.5, 7.0, 13.5, 4.8, 0.5),
                seg(10.5, 4.8, 13.5, 4.8, 0.5),
                seg(6.5, 7.0, 7.5, 19.5, 0.5),
                seg(17.5, 7.0, 16.5, 19.5, 0.5),
                seg(7.5, 19.5, 16.5, 19.5, 0.5),
                seg(10.0, 10.5, 10.0, 16.0, 0.5),
                seg(14.0, 10.5, 14.0, 16.0, 0.5),
            ],
            vec![],
        ),
        Icon::Wheel => (
            vec![
                seg(12.0, 5.0, 21.0, 12.0, 0.5),
                seg(21.0, 12.0, 12.0, 19.0, 0.5),
                seg(12.0, 19.0, 3.0, 12.0, 0.5),
                seg(3.0, 12.0, 12.0, 5.0, 0.5),
            ],
            vec![
                Disc { c: [12.0, 12.0], r: 2.2 },
            ],
        ),
        Icon::Grid => (
            vec![
                seg(4.5, 4.5, 19.5, 4.5, 0.5),
                seg(19.5, 4.5, 19.5, 19.5, 0.5),
                seg(19.5, 19.5, 4.5, 19.5, 0.5),
                seg(4.5, 19.5, 4.5, 4.5, 0.5),
                seg(12.0, 4.5, 12.0, 19.5, 0.5),
                seg(4.5, 12.0, 19.5, 12.0, 0.5),
            ],
            vec![],
        ),
    }
}

/// Rasterise an icon into a 24 x 24 coverage bitmap (row-major).
pub(super) fn icon_bitmap(icon: Icon, stroke: f32) -> [f32; 24 * 24] {
    let (segs, discs) = icon_geometry(icon);
    let mut out = [0.0f32; 24 * 24];
    for (idx, px) in out.iter_mut().enumerate() {
        let x = (idx % 24) as f32 + 0.5;
        let y = (idx / 24) as f32 + 0.5;
        let mut best = f32::INFINITY;
        for d in &discs {
            let dx = x - d.c[0];
            let dy = y - d.c[1];
            best = best.min((dx * dx + dy * dy).sqrt() - d.r);
        }
        for s in &segs {
            let ex = s.b[0] - s.a[0];
            let ey = s.b[1] - s.a[1];
            let len2 = ex * ex + ey * ey;
            let t = if len2 > 1e-6 {
                (((x - s.a[0]) * ex + (y - s.a[1]) * ey) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dx = x - (s.a[0] + ex * t);
            let dy = y - (s.a[1] + ey * t);
            best = best.min((dx * dx + dy * dy).sqrt() - s.r);
        }
        *px = (stroke * 0.5 - best + 0.5).clamp(0.0, 1.0);
    }
    out
}
