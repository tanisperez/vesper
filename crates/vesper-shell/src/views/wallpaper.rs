//! The wallpaper of Vesper: a sky, its star and some hills. It is drawn, so it is sharp on any screen.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::*;

/// The size of the drawing, which covers the screen as a photo does.
const WIDTH: f32 = 1440.0;
const HEIGHT: f32 = 900.0;

struct Colors {
    /// Each color of the sky with its height, from the top.
    sky: [(f32, u32); 4],
    stars: u32,
    /// From the farthest to the nearest.
    hills: [u32; 3],
}

const DARK: Colors = Colors {
    sky: [
        (0.0, 0x0e1020),
        (0.42, 0x232752),
        (0.66, 0x57478a),
        (0.82, 0xc17a86),
    ],
    stars: 0xfff3d6,
    hills: [0x2f2d5c, 0x1d1e40, 0x111226],
};
const LIGHT: Colors = Colors {
    sky: [
        (0.0, 0x8f9fd8),
        (0.42, 0xb9bfe6),
        (0.66, 0xe2cfe4),
        (0.82, 0xf9ddc9),
    ],
    stars: 0xffffff,
    hills: [0xa9a6d3, 0x8186bd, 0x5f66a3],
};

/// The start of a hill at the left, and its curves: both controls and the end.
type Curve = [(f32, f32); 3];
const HILLS: [(f32, &[Curve]); 3] = [
    (
        690.0,
        &[
            [(180.0, 610.0), (330.0, 640.0), (520.0, 700.0)],
            [(710.0, 760.0), (900.0, 600.0), (1090.0, 640.0)],
            [(1280.0, 680.0), (1350.0, 680.0), (1440.0, 640.0)],
        ],
    ),
    (
        760.0,
        &[
            [(210.0, 690.0), (380.0, 750.0), (600.0, 770.0)],
            [(820.0, 790.0), (980.0, 680.0), (1160.0, 710.0)],
            [(1340.0, 740.0), (1360.0, 750.0), (1440.0, 730.0)],
        ],
    ),
    (
        830.0,
        &[
            [(260.0, 780.0), (520.0, 840.0), (760.0, 830.0)],
            [(1000.0, 820.0), (1220.0, 770.0), (1440.0, 810.0)],
        ],
    ),
];
const STAR: (f32, f32) = (1168.0, 128.0);
const STAR_SIZE: f32 = 2.2;
/// The small ones, with their radius.
const STARS: [(f32, f32, f32); 6] = [
    (1320.0, 70.0, 1.5),
    (1032.0, 60.0, 1.3),
    (1392.0, 212.0, 1.6),
    (1256.0, 246.0, 1.2),
    (92.0, 58.0, 1.4),
    (640.0, 34.0, 1.3),
];
const STARS_OPACITY: f32 = 0.55;

/// The picture of the user, over the drawing: it takes a while to be read, and the file may not be there.
pub fn wallpaper(picture: &str, cx: &App) -> impl IntoElement + use<> {
    let picture = (!picture.is_empty()).then(|| {
        img(std::path::PathBuf::from(picture))
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Cover)
    });
    div().absolute().inset_0().child(sky(cx)).children(picture)
}

fn sky(cx: &App) -> impl IntoElement + use<> {
    let colors = if cx.theme().is_dark() { DARK } else { LIGHT };
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint(&colors, bounds, window),
    )
    .absolute()
    .inset_0()
}

fn paint(colors: &Colors, bounds: Bounds<Pixels>, window: &mut Window) {
    let scale = (bounds.size.width / WIDTH).max(bounds.size.height / HEIGHT);
    let drawing = size(scale * WIDTH, scale * HEIGHT);
    let corner = point(
        bounds.center().x - drawing.width / 2.0,
        bounds.center().y - drawing.height / 2.0,
    );
    let at = |x: f32, y: f32| corner + point(scale * x, scale * y);
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        for pair in colors.sky.windows(2) {
            let [(top, from), (bottom, to)] = [pair[0], pair[1]];
            let sky = linear_gradient(
                180.0,
                linear_color_stop(rgb(from), 0.0),
                linear_color_stop(rgb(to), 1.0),
            );
            let part = Bounds::from_corners(at(0.0, HEIGHT * top), at(WIDTH, HEIGHT * bottom));
            window.paint_quad(fill(part, sky));
        }
        let (bottom, last) = colors.sky[colors.sky.len() - 1];
        let rest = Bounds::from_corners(at(0.0, HEIGHT * bottom), at(WIDTH, HEIGHT));
        window.paint_quad(fill(rest, rgb(last)));

        let shine: Hsla = rgb(colors.stars).into();
        for (x, y, radius) in STARS {
            let star = Bounds::from_corners(at(x - radius, y - radius), at(x + radius, y + radius));
            let round = scale * radius;
            window.paint_quad(fill(star, shine.opacity(STARS_OPACITY)).corner_radii(round));
        }
        let tip = |x: f32, y: f32| at(STAR.0 + STAR_SIZE * x, STAR.1 + STAR_SIZE * y);
        let mut star = PathBuilder::fill();
        star.move_to(tip(0.0, -14.0));
        star.cubic_bezier_to(tip(14.0, 0.0), tip(1.2, -5.5), tip(5.5, -1.2));
        star.cubic_bezier_to(tip(0.0, 14.0), tip(5.5, 1.2), tip(1.2, 5.5));
        star.cubic_bezier_to(tip(-14.0, 0.0), tip(-1.2, 5.5), tip(-5.5, 1.2));
        star.cubic_bezier_to(tip(0.0, -14.0), tip(-5.5, -1.2), tip(-1.2, -5.5));
        star.close();
        paint_path(star, shine, window);

        for ((start, curves), color) in HILLS.iter().zip(colors.hills) {
            let mut hill = PathBuilder::fill();
            hill.move_to(at(0.0, *start));
            for [first, second, end] in *curves {
                hill.cubic_bezier_to(
                    at(end.0, end.1),
                    at(first.0, first.1),
                    at(second.0, second.1),
                );
            }
            hill.line_to(at(WIDTH, HEIGHT));
            hill.line_to(at(0.0, HEIGHT));
            hill.close();
            paint_path(hill, rgb(color).into(), window);
        }
    });
}

fn paint_path(path: PathBuilder, color: Hsla, window: &mut Window) {
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
