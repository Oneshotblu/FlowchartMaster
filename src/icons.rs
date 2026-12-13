//! Built-in vector icons (drawn in a unit square, so every renderer can draw them).

pub enum Prim {
    /// centre x, centre y, radius, filled
    Circle(f32, f32, f32, bool),
    /// points, closed, filled
    Poly(Vec<[f32; 2]>, bool, bool),
}

pub const NAMES: [&str; 24] = [
    "person", "team", "manager", "gear", "factory", "truck", "database", "document", "phone", "mail", "star",
    "flag", "check", "warning", "euro", "computer", "wrench", "globe", "lock", "chart", "package", "clock",
    "home", "cart",
];

fn circle_poly(cx: f32, cy: f32, r: f32, a0: f32, a1: f32, n: usize) -> Vec<[f32; 2]> {
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect()
}

pub fn icon(name: &str) -> Vec<Prim> {
    use Prim::*;
    match name {
        "person" => vec![
            Circle(0.5, 0.3, 0.17, true),
            Poly(
                {
                    let mut v = circle_poly(0.5, 0.95, 0.36, 180.0, 360.0, 16);
                    v.push([0.86, 0.95]);
                    v
                },
                true,
                true,
            ),
        ],
        "team" => vec![
            Circle(0.3, 0.35, 0.12, true),
            Circle(0.7, 0.35, 0.12, true),
            Circle(0.5, 0.28, 0.14, true),
            Poly(circle_poly(0.3, 0.85, 0.22, 180.0, 360.0, 12), true, true),
            Poly(circle_poly(0.7, 0.85, 0.22, 180.0, 360.0, 12), true, true),
            Poly(circle_poly(0.5, 0.88, 0.27, 180.0, 360.0, 12), true, true),
        ],
        "manager" => vec![
            Circle(0.5, 0.27, 0.16, true),
            Poly(circle_poly(0.5, 0.95, 0.36, 180.0, 360.0, 16), true, true),
            Poly(vec![[0.46, 0.6], [0.54, 0.6], [0.57, 0.85], [0.5, 0.93], [0.43, 0.85]], true, false),
        ],
        "gear" => {
            let mut v = Vec::new();
            for i in 0..16 {
                let a0 = i as f32 * 22.5;
                let r = if i % 2 == 0 { 0.45 } else { 0.34 };
                v.extend(circle_poly(0.5, 0.5, r, a0, a0 + 22.5, 2));
            }
            vec![Poly(v, true, true), Circle(0.5, 0.5, 0.13, false)]
        }
        "factory" => vec![Poly(
            vec![
                [0.05, 0.92],
                [0.05, 0.45],
                [0.3, 0.6],
                [0.3, 0.45],
                [0.55, 0.6],
                [0.55, 0.45],
                [0.72, 0.55],
                [0.72, 0.1],
                [0.88, 0.1],
                [0.88, 0.6],
                [0.95, 0.6],
                [0.95, 0.92],
            ],
            true,
            true,
        )],
        "truck" => vec![
            Poly(vec![[0.04, 0.25], [0.6, 0.25], [0.6, 0.72], [0.04, 0.72]], true, true),
            Poly(vec![[0.63, 0.4], [0.82, 0.4], [0.96, 0.56], [0.96, 0.72], [0.63, 0.72]], true, true),
            Circle(0.22, 0.8, 0.09, true),
            Circle(0.78, 0.8, 0.09, true),
        ],
        "database" => vec![
            Poly(
                {
                    let mut v = circle_poly(0.5, 0.22, 0.38, 180.0, 360.0, 12);
                    v.extend(circle_poly(0.5, 0.78, 0.38, 0.0, 180.0, 12));
                    v
                },
                true,
                false,
            ),
            Poly(circle_poly(0.5, 0.22, 0.38, 0.0, 180.0, 12), false, false),
            Poly(circle_poly(0.5, 0.5, 0.38, 0.0, 180.0, 12), false, false),
        ],
        "document" => vec![
            Poly(vec![[0.2, 0.05], [0.62, 0.05], [0.82, 0.25], [0.82, 0.95], [0.2, 0.95]], true, false),
            Poly(vec![[0.33, 0.45], [0.7, 0.45]], false, false),
            Poly(vec![[0.33, 0.6], [0.7, 0.6]], false, false),
            Poly(vec![[0.33, 0.75], [0.6, 0.75]], false, false),
        ],
        "phone" => vec![Poly(
            vec![
                [0.18, 0.08],
                [0.36, 0.08],
                [0.44, 0.3],
                [0.34, 0.4],
                [0.6, 0.66],
                [0.7, 0.56],
                [0.92, 0.64],
                [0.92, 0.82],
                [0.8, 0.94],
                [0.06, 0.2],
            ],
            true,
            true,
        )],
        "mail" => vec![
            Poly(vec![[0.06, 0.22], [0.94, 0.22], [0.94, 0.8], [0.06, 0.8]], true, false),
            Poly(vec![[0.06, 0.22], [0.5, 0.56], [0.94, 0.22]], false, false),
        ],
        "star" => {
            let mut v = Vec::new();
            for i in 0..10 {
                let a = (-90.0 + 36.0 * i as f32).to_radians();
                let r = if i % 2 == 0 { 0.47 } else { 0.2 };
                v.push([0.5 + r * a.cos(), 0.53 + r * a.sin()]);
            }
            vec![Poly(v, true, true)]
        }
        "flag" => vec![
            Poly(vec![[0.18, 0.05], [0.18, 0.95]], false, false),
            Poly(vec![[0.18, 0.08], [0.85, 0.08], [0.7, 0.3], [0.85, 0.52], [0.18, 0.52]], true, true),
        ],
        "check" => vec![
            Circle(0.5, 0.5, 0.45, false),
            Poly(vec![[0.27, 0.52], [0.43, 0.68], [0.74, 0.34]], false, false),
        ],
        "warning" => vec![
            Poly(vec![[0.5, 0.05], [0.96, 0.92], [0.04, 0.92]], true, false),
            Poly(vec![[0.5, 0.35], [0.5, 0.65]], false, false),
            Circle(0.5, 0.78, 0.04, true),
        ],
        "euro" => vec![
            Poly(circle_poly(0.56, 0.5, 0.36, 40.0, 320.0, 18), false, false),
            Poly(vec![[0.1, 0.42], [0.6, 0.42]], false, false),
            Poly(vec![[0.1, 0.58], [0.6, 0.58]], false, false),
        ],
        "computer" => vec![
            Poly(vec![[0.06, 0.1], [0.94, 0.1], [0.94, 0.68], [0.06, 0.68]], true, false),
            Poly(vec![[0.4, 0.68], [0.36, 0.88], [0.64, 0.88], [0.6, 0.68]], true, true),
        ],
        "wrench" => vec![
            Poly(vec![[0.2, 0.86], [0.62, 0.44]], false, false),
            Poly(circle_poly(0.7, 0.32, 0.2, 100.0, 400.0, 14), false, false),
        ],
        "globe" => vec![
            Circle(0.5, 0.5, 0.44, false),
            Poly(vec![[0.06, 0.5], [0.94, 0.5]], false, false),
            Poly(vec![[0.5, 0.06], [0.5, 0.94]], false, false),
            Poly(
                (0..=16)
                    .map(|i| {
                        let a = (i as f32 / 16.0 * 360.0).to_radians();
                        [0.5 + 0.2 * a.cos(), 0.5 + 0.44 * a.sin()]
                    })
                    .collect(),
                true,
                false,
            ),
        ],
        "lock" => vec![
            Poly(vec![[0.18, 0.45], [0.82, 0.45], [0.82, 0.95], [0.18, 0.95]], true, true),
            Poly(circle_poly(0.5, 0.42, 0.22, 180.0, 360.0, 10), false, false),
        ],
        "chart" => vec![
            Poly(vec![[0.08, 0.05], [0.08, 0.92], [0.95, 0.92]], false, false),
            Poly(vec![[0.2, 0.6], [0.32, 0.6], [0.32, 0.88], [0.2, 0.88]], true, true),
            Poly(vec![[0.44, 0.35], [0.56, 0.35], [0.56, 0.88], [0.44, 0.88]], true, true),
            Poly(vec![[0.68, 0.15], [0.8, 0.15], [0.8, 0.88], [0.68, 0.88]], true, true),
        ],
        "package" => vec![
            Poly(vec![[0.1, 0.25], [0.5, 0.08], [0.9, 0.25], [0.9, 0.75], [0.5, 0.94], [0.1, 0.75]], true, false),
            Poly(vec![[0.1, 0.25], [0.5, 0.42], [0.9, 0.25]], false, false),
            Poly(vec![[0.5, 0.42], [0.5, 0.94]], false, false),
        ],
        "clock" => vec![
            Circle(0.5, 0.5, 0.44, false),
            Poly(vec![[0.5, 0.2], [0.5, 0.5], [0.72, 0.62]], false, false),
        ],
        "home" => vec![
            Poly(vec![[0.05, 0.5], [0.5, 0.08], [0.95, 0.5]], false, false),
            Poly(vec![[0.18, 0.42], [0.18, 0.92], [0.82, 0.92], [0.82, 0.42]], false, false),
            Poly(vec![[0.42, 0.92], [0.42, 0.65], [0.58, 0.65], [0.58, 0.92]], false, false),
        ],
        "cart" => vec![
            Poly(vec![[0.04, 0.12], [0.2, 0.12], [0.32, 0.66], [0.84, 0.66], [0.94, 0.28], [0.25, 0.28]], false, false),
            Circle(0.38, 0.82, 0.07, true),
            Circle(0.78, 0.82, 0.07, true),
        ],
        _ => vec![Circle(0.5, 0.5, 0.4, false)],
    }
}
