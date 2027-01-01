//! What goes on a screen, from the front to the back, and what Vesper draws around a window without a title
//! bar of its own.

use std::time::Instant;

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::utils::RescaleRenderElement;
use smithay::backend::renderer::element::{AsRenderElements as _, Id, Kind, render_elements};
use smithay::backend::renderer::gles::element::PixelShaderElement;
use smithay::backend::renderer::gles::{
    GlesError, GlesPixelProgram, GlesRenderer, GlesTexture, Uniform, UniformName, UniformType,
};
use smithay::backend::renderer::{
    Bind as _, Color32F, ExportMem as _, Offscreen as _, Renderer as _, Texture as _,
};
use smithay::desktop::{LayerSurface, layer_map_for_output};
use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
use smithay::output::Output;
use smithay::utils::{
    Buffer as Pixels, IsAlive as _, Logical, Physical, Point, Rectangle, Scale, Size, Transform,
};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::wlr_layer::Layer;
use vesper_core::layout::{Area, Zone};
use vesper_core::link::{Colors, TAKEN};

use crate::Failure;
use crate::motion::{Picture, Shown};
use crate::state::{Vesper, rectangle};
use crate::windows::{Managed, Place, TITLE_BAR};

render_elements! {
    pub Element<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Picture=MemoryRenderBufferRenderElement<GlesRenderer>,
    Shape=PixelShaderElement,
    Moving=RescaleRenderElement<TextureRenderElement<GlesTexture>>,
}

/// A screen that is off, in a window.
pub const BLACK: Color32F = Color32F::BLACK;
/// Behind everything, until there is a wallpaper.
pub const BACKGROUND: Color32F = Color32F::new(0.067, 0.071, 0.086, 1.0);

/// The width of each button of a title bar, as the ones of telaio, and the size of its picture.
const BUTTON: i32 = 40;
const PICTURE: f32 = 10.0;
/// The corners at the top of a title bar.
const RADIUS: f32 = 10.0;
const TITLE_SIZE: f32 = 13.0;
/// How far the shadow of a window goes.
const SHADOW: i32 = 28;

/// A button of a title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

/// From the right.
fn buttons(resizable: bool) -> &'static [Button] {
    if resizable {
        &[Button::Close, Button::Maximize, Button::Minimize]
    } else {
        &[Button::Close, Button::Minimize]
    }
}

pub fn button_at(width: i32, x: i32, resizable: bool) -> Option<Button> {
    let place = usize::try_from((width - 1 - x) / BUTTON).ok()?;
    buttons(resizable).get(place).copied().filter(|_| x < width)
}

/// What was drawn of a title bar, to draw it again only when it is another.
#[derive(Debug, Clone, PartialEq)]
struct Look {
    width: i32,
    scale: f32,
    title: String,
    active: bool,
    hovered: Option<Button>,
    resizable: bool,
    square: bool,
    colors: Colors,
}

#[derive(Default)]
pub struct Frame {
    pub hovered: Option<Button>,
    /// The last click on the title, for the double one.
    pub clicked: Option<Instant>,
    drawn: Option<(Look, MemoryRenderBuffer)>,
    shadow: Option<PixelShaderElement>,
    /// How dark the shadow is, and with which colors.
    shaded: Option<(f32, Colors)>,
}

/// What drawing needs and is made once.
pub struct Painter {
    pub colors: Colors,
    fonts: FontSystem,
    glyphs: SwashCache,
    shadow: GlesPixelProgram,
    preview: GlesPixelProgram,
    solid: GlesPixelProgram,
    /// It stays between two pictures, so only what changes is drawn.
    zone: Option<PixelShaderElement>,
    gap: Option<PixelShaderElement>,
}

/// The distance to a rectangle with round corners, for both programs.
const DISTANCE: &str = "
float distance_to(vec2 point, vec2 middle, vec2 half_size, float radius) {
    vec2 q = abs(point - middle) - half_size + vec2(radius);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}
";
const HEAD: &str = "
precision highp float;
uniform float alpha;
uniform vec2 size;
varying vec2 v_coords;
uniform float radius;
uniform vec3 color;
";

/// A line of one pixel around the window, and its shadow outside of it.
const SHADOW_SHADER: &str = "
uniform float margin;
uniform float strength;
void main() {
    vec2 point = v_coords * size;
    vec2 half_size = size * 0.5 - vec2(margin);
    // Only the corners of the title bar are round.
    float corner = mix(radius, 0.0, step(size.y * 0.5, point.y));
    float line = distance_to(point, size * 0.5, half_size + vec2(1.0), corner);
    float border = 1.0 - smoothstep(-0.5, 0.5, line);
    float far = distance_to(point - vec2(0.0, margin * 0.25), size * 0.5, half_size, corner);
    float dark = strength * pow(clamp(1.0 - far / (margin * 0.75), 0.0, 1.0), 2.0) * step(0.0, far);
    gl_FragColor = (vec4(color, 1.0) * border + vec4(0.0, 0.0, 0.0, dark) * (1.0 - border)) * alpha;
}
";

/// Where a window would go: a tint, and a line of two pixels.
const PREVIEW_SHADER: &str = "
void main() {
    float far = distance_to(v_coords * size, size * 0.5, size * 0.5, radius);
    float inside = 1.0 - smoothstep(-0.5, 0.5, far);
    float line = smoothstep(-2.5, -1.5, far);
    gl_FragColor = vec4(color, 1.0) * inside * mix(0.22, 1.0, line) * alpha;
}
";

const SOLID_SHADER: &str = "
void main() {
    float far = distance_to(v_coords * size, size * 0.5, size * 0.5, radius);
    gl_FragColor = vec4(color, 1.0) * (1.0 - smoothstep(-0.5, 0.5, far)) * alpha;
}
";

fn tone(color: [u8; 3]) -> [f32; 3] {
    color.map(|part| f32::from(part) / 255.0)
}

impl Painter {
    pub fn new(renderer: &mut GlesRenderer) -> Result<Self, GlesError> {
        let common = [
            UniformName::new("radius", UniformType::_1f),
            UniformName::new("color", UniformType::_3f),
        ];
        let mut shadow = common.to_vec();
        shadow.push(UniformName::new("margin", UniformType::_1f));
        shadow.push(UniformName::new("strength", UniformType::_1f));
        let source = |body: &str| format!("{HEAD}{DISTANCE}{body}");
        Ok(Self {
            colors: Colors::default(),
            fonts: FontSystem::new(),
            glyphs: SwashCache::new(),
            shadow: renderer.compile_custom_pixel_shader(source(SHADOW_SHADER), &shadow)?,
            preview: renderer.compile_custom_pixel_shader(source(PREVIEW_SHADER), &common)?,
            solid: renderer.compile_custom_pixel_shader(source(SOLID_SHADER), &common)?,
            zone: None,
            gap: None,
        })
    }

    /// The title bar of a window, as wide as it. The pixels are BGRA with the alpha already in them.
    fn title_bar(&mut self, look: &Look) -> MemoryRenderBuffer {
        let scale = look.scale;
        let pixels = |length: i32| (length as f32 * scale).round() as i32;
        let (width, height) = (pixels(look.width), pixels(TITLE_BAR));
        let mut canvas = Canvas::new(width, height);
        let colors = look.colors;
        canvas.fill(colors.bar);
        let resizable = look.resizable;
        for (place, button) in buttons(resizable).iter().enumerate() {
            let left = look.width - BUTTON * (place as i32 + 1);
            let over = look.hovered == Some(*button);
            let line = match (over, button) {
                (true, Button::Close) => [0xff; 3],
                (true, _) => colors.text,
                _ => colors.faint,
            };
            if over {
                let back = if *button == Button::Close {
                    colors.danger
                } else {
                    colors.hover
                };
                canvas.rectangle(pixels(left), 0, pixels(BUTTON), height, back);
            }
            let middle = (
                (left as f32 + BUTTON as f32 / 2.0) * scale,
                height as f32 / 2.0,
            );
            canvas.button(*button, middle, PICTURE / 2.0 * scale, 0.6 * scale, line);
        }
        let room = look.width - BUTTON * buttons(resizable).len() as i32 - 28;
        if room > 0 {
            self.text(&mut canvas, look, pixels(room));
        }
        if !look.square {
            canvas.round_top(RADIUS * scale);
        }
        MemoryRenderBuffer::from_slice(
            &canvas.pixels,
            Fourcc::Argb8888,
            (width, height),
            1,
            Transform::Normal,
            None,
        )
    }

    fn text(&mut self, canvas: &mut Canvas, look: &Look, room: i32) {
        let size = TITLE_SIZE * look.scale;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.4));
        buffer.set_wrap(cosmic_text::Wrap::None);
        buffer.set_ellipsize(cosmic_text::Ellipsize::End(
            cosmic_text::EllipsizeHeightLimit::Lines(1),
        ));
        buffer.set_size(Some(room as f32), Some(size * 1.4));
        let attributes = Attrs::new()
            .family(Family::SansSerif)
            .weight(Weight::MEDIUM);
        buffer.set_text(&look.title, &attributes, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let [r, g, b] = if look.active {
            look.colors.text
        } else {
            look.colors.faint
        };
        let (left, top) = (
            (14.0 * look.scale).round() as i32,
            ((canvas.height as f32 - size * 1.4) / 2.0) as i32,
        );
        buffer.draw(
            &mut self.fonts,
            &mut self.glyphs,
            Color::rgb(r, g, b),
            |x, y, w, h, color| {
                for y in y..y + h as i32 {
                    for x in x..x + w as i32 {
                        if x < room {
                            let shade = f32::from(color.a()) / 255.0;
                            canvas.blend(
                                left + x,
                                top + y,
                                [color.r(), color.g(), color.b()],
                                shade,
                            );
                        }
                    }
                }
            },
        );
    }
}

/// A picture that is drawn pixel by pixel. It is always opaque until its corners are round.
struct Canvas {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Self {
        let size = usize::try_from(width.max(1) * height.max(1) * 4).unwrap_or_default();
        Self {
            width: width.max(1),
            height: height.max(1),
            pixels: vec![0xff; size],
        }
    }

    fn pixel(&mut self, x: i32, y: i32) -> Option<&mut [u8]> {
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return None;
        }
        let at = usize::try_from((y * self.width + x) * 4).ok()?;
        self.pixels.get_mut(at..at + 4)
    }

    fn fill(&mut self, color: [u8; 3]) {
        self.rectangle(0, 0, self.width, self.height, color);
    }

    fn rectangle(&mut self, x: i32, y: i32, width: i32, height: i32, [r, g, b]: [u8; 3]) {
        for y in y..y + height {
            for x in x..x + width {
                if let Some(pixel) = self.pixel(x, y) {
                    pixel.copy_from_slice(&[b, g, r, 0xff]);
                }
            }
        }
    }

    fn blend(&mut self, x: i32, y: i32, [r, g, b]: [u8; 3], shade: f32) {
        if let Some(pixel) = self.pixel(x, y) {
            for (old, new) in pixel.iter_mut().zip([b, g, r]) {
                let mixed = f32::from(*old) * (1.0 - shade) + f32::from(new) * shade;
                *old = mixed.round() as u8;
            }
        }
    }

    /// The picture of a button, from the distance of each pixel to its lines.
    fn button(&mut self, button: Button, middle: (f32, f32), half: f32, thin: f32, color: [u8; 3]) {
        let reach = (half + 2.0).ceil() as i32;
        let (left, top) = (middle.0 as i32 - reach, middle.1 as i32 - reach);
        for y in top..=top + 2 * reach {
            for x in left..=left + 2 * reach {
                let (dx, dy) = (x as f32 + 0.5 - middle.0, y as f32 + 0.5 - middle.1);
                let far = match button {
                    Button::Minimize => (dx.abs() - half).max(0.0).hypot(dy),
                    Button::Maximize => (dx.abs().max(dy.abs()) - half).abs(),
                    Button::Close => {
                        let across = (dx.abs() - dy.abs()).abs() / std::f32::consts::SQRT_2;
                        across.max((dx.abs().max(dy.abs()) - half).max(0.0))
                    }
                };
                let shade = (thin + 0.5 - far).clamp(0.0, 1.0);
                self.blend(x, y, color, shade);
            }
        }
    }

    fn round_top(&mut self, radius: f32) {
        let reach = radius.ceil() as i32;
        for y in 0..reach {
            for x in 0..reach {
                let (dx, dy) = (radius - x as f32 - 0.5, radius - y as f32 - 0.5);
                let shade = (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
                for x in [x, self.width - 1 - x] {
                    if let Some(pixel) = self.pixel(x, y) {
                        for part in pixel {
                            *part = (f32::from(*part) * shade).round() as u8;
                        }
                    }
                }
            }
        }
    }
}

/// Where something of the desktop is on a screen, in its pixels.
#[derive(Clone, Copy)]
pub struct View {
    pub origin: Point<i32, Logical>,
    pub scale: Scale<f64>,
}

impl View {
    fn at(self, point: Point<i32, Logical>) -> Point<i32, Physical> {
        (point - self.origin).to_physical_precise_round(self.scale)
    }
}

impl Vesper {
    /// How a window looks, even when it is not on the screen: its size, and its pixels as BGRA. It fits in `room`.
    pub fn picture(&mut self, id: u32, room: (i32, i32)) -> Option<((i32, i32), Vec<u8>)> {
        let managed = self.managed(id)?;
        let (window, outer) = (managed.window.clone(), self.outer_area(managed));
        let mut backend = self.backend.take()?;
        let drawn = self.draw_picture(backend.renderer(), &window, outer, room);
        self.backend = Some(backend);
        match drawn {
            Ok(picture) => Some(picture),
            Err(error) => {
                log::debug!("a window has no picture: {error}");
                None
            }
        }
    }

    fn draw_picture(
        &mut self,
        renderer: &mut GlesRenderer,
        window: &smithay::desktop::Window,
        outer: Area,
        room: (i32, i32),
    ) -> Result<((i32, i32), Vec<u8>), Failure> {
        let (width, height) = (
            f64::from(outer.width.max(1)),
            f64::from(outer.height.max(1)),
        );
        let scale = (f64::from(room.0) / width)
            .min(f64::from(room.1) / height)
            .min(1.0);
        let size = (
            (width * scale).round().max(1.0) as i32,
            (height * scale).round().max(1.0) as i32,
        );
        let origin = (outer.x, outer.y).into();
        let mut texture = self.draw_window(renderer, window, (origin, size.into(), scale), None)?;
        let target = renderer.bind(&mut texture)?;
        let all = Rectangle::from_size(size.into());
        let copy = renderer.copy_framebuffer(&target, all, Fourcc::Abgr8888)?;
        let mut pixels = renderer.map_texture(&copy)?.to_vec();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Ok((size, pixels))
    }

    /// A window with its shadow, as it would be on a screen of that scale. `canvas` is where it was drawn before.
    pub fn draw_whole(
        &mut self,
        renderer: &mut GlesRenderer,
        window: &smithay::desktop::Window,
        scale: f64,
        canvas: Option<GlesTexture>,
    ) -> Result<Picture, Failure> {
        let managed = self.by_window(window).ok_or("it is gone")?;
        let outer = rectangle(self.outer_area(managed));
        let mut drawn = window.bbox();
        drawn.loc += managed.location - window.geometry().loc;
        let mut area = outer;
        area.loc -= (SHADOW, SHADOW).into();
        area.size += (2 * SHADOW, 2 * SHADOW).into();
        let area = area.merge(drawn);
        let size = area.size.to_f64().to_physical(scale).to_i32_ceil();
        let texture = self.draw_window(renderer, window, (area.loc, size, scale), canvas)?;
        Ok(Picture {
            texture,
            area: Rectangle::new(area.loc - outer.loc, area.size),
            size: (outer.size.w, outer.size.h),
        })
    }

    /// Draws a window with its title bar and its shadow: what there is from a point, with a size and a scale.
    fn draw_window(
        &mut self,
        renderer: &mut GlesRenderer,
        window: &smithay::desktop::Window,
        (origin, size, scale): (Point<i32, Logical>, Size<i32, Physical>, f64),
        canvas: Option<GlesTexture>,
    ) -> Result<GlesTexture, Failure> {
        let view = View {
            origin,
            scale: Scale::from(scale),
        };
        let managed = self.by_window(window).ok_or("it is gone")?;
        let at = view.at(managed.location - window.geometry().loc);
        let own = window.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
            renderer, at, view.scale, 1.0,
        );
        if own.is_empty() {
            return Err("it has nothing to show".into());
        }
        let mut elements: Vec<Element> = own.into_iter().map(Element::from).collect();
        self.frame_elements(renderer, window, view, &mut elements);
        let buffer: Size<i32, Pixels> = (size.w, size.h).into();
        let mut texture = match canvas.filter(|canvas| canvas.size() == buffer) {
            Some(canvas) => canvas,
            None => renderer.create_buffer(Fourcc::Abgr8888, buffer)?,
        };
        let mut target = renderer.bind(&mut texture)?;
        let mut damage = OutputDamageTracker::new(size, scale, Transform::Normal);
        damage.render_output(renderer, &mut target, 0, &elements, Color32F::TRANSPARENT)?;
        drop(target);
        Ok(texture)
    }

    /// Everything that is on a screen, the front first.
    pub fn elements(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        pointer: bool,
    ) -> Vec<Element> {
        let Some(screen) = self.space.output_geometry(output) else {
            return Vec::new();
        };
        let view = View {
            origin: screen.loc,
            scale: Scale::from(output.current_scale().fractional_scale()),
        };
        let mut elements = if pointer {
            self.pointer_elements(renderer, view)
        } else {
            Vec::new()
        };
        if self.lock.is_on() {
            // Until its program draws there is only the color of the background.
            self.layer(renderer, output, Layer::Overlay, view, &mut elements);
            return elements;
        }
        self.layer(renderer, output, Layer::Overlay, view, &mut elements);
        let covered = self.covered(output).map(|managed| managed.id);
        if covered.is_none() {
            self.layer(renderer, output, Layer::Top, view, &mut elements);
        }
        let shown = self.windows_seen(renderer, output, view);
        for (place, (shown, far)) in shown.into_iter().enumerate() {
            let window = match shown {
                Shown::Window(window) => window,
                Shown::Ghost(element) => {
                    elements.push(*element);
                    continue;
                }
            };
            let mut moved = view;
            moved.origin.x -= far;
            let moving = self.moving_elements(renderer, &window, moved, &mut elements);
            if !moving {
                self.window_elements(renderer, &window, moved, &mut elements);
            }
            if place == 0 {
                self.gap_element(view, &mut elements);
                self.preview_element(view, &mut elements);
            }
            let own = self.by_window(&window).map(|managed| managed.id);
            if covered.is_some() && covered == own {
                if !moving && far == 0 {
                    return elements;
                }
                // The bars are under it until it arrives.
                self.layer(renderer, output, Layer::Top, view, &mut elements);
            }
        }
        self.layer(renderer, output, Layer::Bottom, view, &mut elements);
        self.layer(renderer, output, Layer::Background, view, &mut elements);
        elements
    }

    /// What goes on a screen: its own things, the ones of the screen that it repeats, or a part of them made bigger.
    pub fn picture_of(&mut self, renderer: &mut GlesRenderer, output: &Output) -> Vec<Element> {
        let copied = match (self.mirrored(output), self.zoom_of(output)) {
            (Some(other), _) => self.fitted(renderer, &other, output),
            (None, Some(zoom)) => self.magnified(renderer, output, zoom),
            (None, None) => return self.elements(renderer, output, true),
        };
        match copied {
            Ok(element) => vec![element],
            Err(error) => {
                log::warn!("{} shows nothing: {error}", output.name());
                Vec::new()
            }
        }
    }

    /// What a screen has, in the middle of another one.
    fn fitted(
        &mut self,
        renderer: &mut GlesRenderer,
        from: &Output,
        to: &Output,
    ) -> Result<Element, Failure> {
        let (size, room) = (pixels(from)?, pixels(to)?);
        let part = |room: i32, size: i32| f64::from(room) / f64::from(size.max(1));
        let times = part(room.w, size.w).min(part(room.h, size.h));
        let middle =
            |room: i32, size: i32| ((f64::from(room) - f64::from(size) * times) / 2.0).round();
        let at = (middle(room.w, size.w) as i32, middle(room.h, size.h) as i32);
        self.copy(renderer, from, to, at.into(), times)
    }

    /// The part of a screen around the pointer. The edges of the screen are seen with the pointer on them.
    fn magnified(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        times: f64,
    ) -> Result<Element, Failure> {
        let screen = self.space.output_geometry(output).ok_or("it is off")?;
        let pointer = self.pointer.current_location() - screen.loc.to_f64();
        let pointer = pointer.to_physical(output.current_scale().fractional_scale());
        let size = pixels(output)?;
        let corner =
            |at: f64, size: i32| -(at.clamp(0.0, f64::from(size)) * (times - 1.0)).round() as i32;
        let at = (corner(pointer.x, size.w), corner(pointer.y, size.h));
        self.copy(renderer, output, output, at.into(), times)
    }

    /// Draws a screen apart, and gives it from a corner and so many times bigger for another one.
    fn copy(
        &mut self,
        renderer: &mut GlesRenderer,
        from: &Output,
        to: &Output,
        at: Point<i32, Physical>,
        times: f64,
    ) -> Result<Element, Failure> {
        let size = pixels(from)?;
        let elements = self.elements(renderer, from, true);
        let buffer: Size<i32, Pixels> = (size.w, size.h).into();
        let mut texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, buffer)?;
        let mut target = renderer.bind(&mut texture)?;
        let scale = from.current_scale().fractional_scale();
        let mut damage = OutputDamageTracker::new(size, scale, Transform::Normal);
        damage.render_output(renderer, &mut target, 0, &elements, BACKGROUND)?;
        drop(target);
        let whole = TextureRenderElement::from_static_texture(
            Id::new(),
            renderer.context_id(),
            at.to_f64(),
            texture,
            1,
            Transform::Normal,
            None,
            None,
            None,
            None,
            Kind::Unspecified,
        );
        // The element has the size of its pixels in the scale of its screen.
        let times = times / to.current_scale().fractional_scale();
        Ok(RescaleRenderElement::from_element(whole, at, Scale::from(times)).into())
    }

    /// A window that is where it goes.
    fn window_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        window: &smithay::desktop::Window,
        view: View,
        elements: &mut Vec<Element>,
    ) {
        let location = self.by_window(window).map(|managed| managed.location);
        let at = view.at(location.unwrap_or_default() - window.geometry().loc);
        let own = window.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
            renderer, at, view.scale, 1.0,
        );
        elements.extend(own.into_iter().map(Element::from));
        self.frame_elements(renderer, window, view, elements);
    }

    fn layer(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        kind: Layer,
        view: View,
        elements: &mut Vec<Element>,
    ) {
        let map = layer_map_for_output(output);
        let layers: Vec<(LayerSurface, Point<i32, Logical>)> = map
            .layers_on(kind)
            .rev()
            .filter(|layer| self.is_seen(layer))
            .filter(|layer| !self.freezing || layer.namespace() != TAKEN)
            .filter_map(|layer| Some((layer.clone(), map.layer_geometry(layer)?.loc)))
            .collect();
        drop(map);
        for (layer, location) in layers {
            let at = location.to_physical_precise_round(view.scale);
            let own = layer.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
                renderer, at, view.scale, 1.0,
            );
            elements.extend(own.into_iter().map(Element::from));
        }
    }

    fn pointer_elements(&mut self, renderer: &mut GlesRenderer, view: View) -> Vec<Element> {
        let location = self.pointer.current_location();
        let scale = view.scale;
        let at = |point: Point<f64, Logical>| -> Point<i32, Physical> {
            (point - view.origin.to_f64())
                .to_physical(scale)
                .to_i32_round()
        };
        if let CursorImageStatus::Surface(surface) = &self.cursor
            && !surface.alive()
        {
            self.cursor = CursorImageStatus::default_named();
        }
        let mut elements = match &self.cursor {
            CursorImageStatus::Hidden => Vec::new(),
            CursorImageStatus::Surface(surface) => {
                let hotspot = with_states(surface, |states| {
                    let data = states.data_map.get::<CursorImageSurfaceData>();
                    data.and_then(|data| data.lock().ok().map(|data| data.hotspot))
                        .unwrap_or_default()
                });
                let at = at(location - hotspot.to_f64());
                render_elements_from_surface_tree(renderer, surface, at, scale, 1.0, Kind::Cursor)
            }
            CursorImageStatus::Named(icon) => {
                let picture = self.cursors.picture(*icon, scale.x.ceil() as i32);
                let picture = picture.map(|(buffer, hotspot)| {
                    let at = at(location - hotspot.to_f64()).to_f64();
                    MemoryRenderBufferRenderElement::from_buffer(
                        renderer,
                        at,
                        buffer,
                        None,
                        None,
                        None,
                        Kind::Cursor,
                    )
                });
                match picture {
                    Some(Ok(element)) => vec![Element::from(element)],
                    Some(Err(error)) => {
                        log::warn!("the pointer is not drawn: {error}");
                        Vec::new()
                    }
                    None => Vec::new(),
                }
            }
        };
        if let Some(dragged) = self
            .dragged
            .as_ref()
            .filter(|dragged| dragged.surface.alive())
        {
            let at = at(location + dragged.offset.to_f64());
            let kind = Kind::Unspecified;
            let icon =
                render_elements_from_surface_tree(renderer, &dragged.surface, at, scale, 1.0, kind);
            elements.extend(icon);
        }
        elements
    }

    fn frame_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        window: &smithay::desktop::Window,
        view: View,
        elements: &mut Vec<Element>,
    ) {
        let active = self.active();
        let Some(place) = self
            .windows
            .iter()
            .position(|managed| managed.window == *window)
        else {
            return;
        };
        let managed = &self.windows[place];
        if !managed.framed || managed.place == Place::FullScreen {
            return;
        }
        let outer = self.outer_area(managed);
        let Some(painter) = &mut self.painter else {
            return;
        };
        let managed = &mut self.windows[place];
        let look = Look {
            width: outer.width.max(1),
            scale: view.scale.x as f32,
            title: managed.title(),
            active: active == Some(managed.id),
            hovered: managed.frame.hovered,
            resizable: managed.resizable(),
            square: managed.place == Place::Zone(Zone::Full),
            colors: painter.colors,
        };
        if managed
            .frame
            .drawn
            .as_ref()
            .is_none_or(|(drawn, _)| *drawn != look)
        {
            let picture = painter.title_bar(&look);
            managed.frame.drawn = Some((look, picture));
        }
        if let Some((look, picture)) = &managed.frame.drawn {
            let at = view.at((outer.x, outer.y).into()).to_f64();
            // Its pixels are the ones of the screen, also between two whole scales.
            let size = Size::<i32, Logical>::from((look.width, TITLE_BAR));
            let pixels = size.to_f64().upscale(f64::from(look.scale));
            let pixels = Rectangle::from_size(Size::from((pixels.w.round(), pixels.h.round())));
            let element = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                at,
                picture,
                None,
                Some(pixels),
                Some(size),
                Kind::Unspecified,
            );
            match element {
                Ok(element) => elements.push(element.into()),
                Err(error) => log::warn!("a title bar is not drawn: {error}"),
            }
        }
        if managed.place != Place::Zone(Zone::Full) {
            let shadow = shadow(managed, outer, painter, active, view);
            elements.push(shadow.into());
        }
    }

    fn gap_element(&mut self, view: View, elements: &mut Vec<Element>) {
        let Some(painter) = &mut self.painter else {
            return;
        };
        let Some(area) = self.moving_gap.map(rectangle) else {
            painter.gap = None;
            return;
        };
        let area = Rectangle::new(area.loc - view.origin, area.size);
        let gap = painter.gap.get_or_insert_with(|| {
            let uniforms = vec![
                Uniform::new("radius", 3.0),
                Uniform::new("color", tone(painter.colors.accent)),
            ];
            PixelShaderElement::new(
                painter.solid.clone(),
                area,
                None,
                1.0,
                uniforms,
                Kind::Unspecified,
            )
        });
        gap.resize(area, None);
        elements.push(gap.clone().into());
    }

    fn preview_element(&mut self, view: View, elements: &mut Vec<Element>) {
        let Some(painter) = &mut self.painter else {
            return;
        };
        let Some((_, area)) = self.preview else {
            painter.zone = None;
            return;
        };
        let area = Rectangle::new(area.loc - view.origin, area.size);
        let zone = painter.zone.get_or_insert_with(|| {
            let uniforms = vec![
                Uniform::new("radius", RADIUS),
                Uniform::new("color", tone(painter.colors.accent)),
            ];
            PixelShaderElement::new(
                painter.preview.clone(),
                area,
                None,
                1.0,
                uniforms,
                Kind::Unspecified,
            )
        });
        zone.resize(area, None);
        elements.push(zone.clone().into());
    }
}

/// The pixels of a screen, as it is turned.
fn pixels(output: &Output) -> Result<Size<i32, Physical>, Failure> {
    let mode = output.current_mode().ok_or("it is off")?;
    Ok(output.current_transform().transform_size(mode.size))
}

fn shadow(
    managed: &mut Managed,
    outer: Area,
    painter: &Painter,
    active: Option<u32>,
    view: View,
) -> PixelShaderElement {
    let mut area = rectangle(outer);
    area.loc -= view.origin + Point::from((SHADOW, SHADOW));
    area.size += (2 * SHADOW, 2 * SHADOW).into();
    let strength: f32 = if active == Some(managed.id) {
        0.45
    } else {
        0.25
    };
    let uniforms = || {
        vec![
            Uniform::new("radius", RADIUS),
            Uniform::new("color", tone(painter.colors.border)),
            Uniform::new("margin", SHADOW as f32),
            Uniform::new("strength", strength),
        ]
    };
    let shadow = managed.frame.shadow.get_or_insert_with(|| {
        PixelShaderElement::new(
            painter.shadow.clone(),
            area,
            None,
            1.0,
            uniforms(),
            Kind::Unspecified,
        )
    });
    shadow.resize(area, None);
    if managed.frame.shaded != Some((strength, painter.colors)) {
        managed.frame.shaded = Some((strength, painter.colors));
        shadow.update_uniforms(uniforms());
    }
    shadow.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_are_at_the_right() {
        assert_eq!(button_at(400, 399, true), Some(Button::Close));
        assert_eq!(button_at(400, 360, true), Some(Button::Close));
        assert_eq!(button_at(400, 359, true), Some(Button::Maximize));
        assert_eq!(button_at(400, 281, true), Some(Button::Minimize));
        assert_eq!(button_at(400, 279, true), None);
        assert_eq!(button_at(400, 359, false), Some(Button::Minimize));
        assert_eq!(button_at(400, 400, true), None);
    }

    #[test]
    fn only_the_corners_are_transparent() {
        let mut canvas = Canvas::new(40, 20);
        canvas.fill([10, 20, 30]);
        canvas.round_top(10.0);
        let mut alpha = |x, y| canvas.pixel(x, y).map(|pixel| pixel[3]);
        assert_eq!((alpha(0, 0), alpha(39, 0)), (Some(0), Some(0)));
        assert_eq!((alpha(20, 0), alpha(0, 19)), (Some(255), Some(255)));
        assert_eq!(alpha(40, 0), None);
        assert_eq!(
            canvas.pixel(20, 5).map(|pixel| pixel.to_vec()),
            Some(vec![30, 20, 10, 255])
        );
    }
}
