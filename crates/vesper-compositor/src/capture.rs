//! Pictures of a screen for other programs, as `grim` or the portal that shares it: `zwlr_screencopy_manager_v1`.
//! They get what is on the screen, so with the session locked they get the lock.
//!
//! Also the ones that the user asks for with the keys, which the shell shows to choose a part of them.

use std::sync::Mutex;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind as _, ExportMem as _, Offscreen as _};
use smithay::output::Output;
use smithay::reexports::wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_frame_v1::{
    self, Flags, ZwlrScreencopyFrameV1,
};
use smithay::reexports::wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_manager_v1::{
    self, ZwlrScreencopyManagerV1,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_shm;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource as _,
};
use smithay::utils::{Buffer, Physical, Rectangle, Scale, Size, Transform};
use smithay::wayland::shm::with_buffer_contents_mut;

use vesper_core::captures::Take;
use vesper_core::layout::Area;
use vesper_core::link::{Event, Patch, Seen, Shot};

use crate::Failure;
use crate::render::BACKGROUND;
use crate::state::{Vesper, trusted};

const VERSION: u32 = 3;
/// How far from its place the picture of the pointer may get.
const POINTER: i32 = 64;
const FORMAT: wl_shm::Format = wl_shm::Format::Xrgb8888;

/// What a program wants a picture of.
#[derive(Debug, Clone)]
pub struct Wanted {
    output: Output,
    /// In the pixels of the picture.
    part: Rectangle<i32, Physical>,
    /// How the picture is turned. The programs get it as the screen does, and turn it themselves.
    transform: Transform,
    pointer: bool,
}

/// `None` when its screen is not there.
pub struct Frame(Mutex<Option<Wanted>>);

struct Asked {
    frame: ZwlrScreencopyFrameV1,
    wanted: Wanted,
    buffer: WlBuffer,
    /// It waits until something changes.
    changes: bool,
}

#[derive(Default)]
pub struct Captures(Vec<Asked>);

impl Captures {
    pub fn new(display: &DisplayHandle) -> Self {
        display.create_global::<Vesper, ZwlrScreencopyManagerV1, _>(VERSION, ());
        Self::default()
    }
}

impl Vesper {
    /// Gives the pictures that were asked of a screen. `changed` when it has just been drawn.
    pub fn give_captures(&mut self, changed: Option<&Output>) {
        if self.captures.0.is_empty() {
            return;
        }
        let ready = |asked: &Asked| !asked.changes || changed == Some(&asked.wanted.output);
        let (now, later) = std::mem::take(&mut self.captures.0)
            .into_iter()
            .partition(ready);
        self.captures.0 = later;
        let now: Vec<Asked> = now;
        for asked in now {
            if !asked.frame.is_alive() {
                continue;
            }
            if let Err(error) = self.give(&asked) {
                log::debug!("a picture of the screen was not taken: {error}");
                asked.frame.failed();
            }
        }
    }

    /// Gives the shell the screens as they are now, for what the user asked. Nothing is taken of a locked session.
    pub fn freeze(&mut self, take: Take) {
        if self.lock.is_on() {
            return;
        }
        let Some(in_use) = self.output_in_use() else {
            return;
        };
        // One alone is the one of the pointer.
        let others: Vec<Output> = match take {
            Take::Screen => Vec::new(),
            Take::Region | Take::Window => {
                let others = self.space.outputs();
                others.filter(|other| **other != in_use).cloned().collect()
            }
        };
        let (mut screens, mut pixels) = (Vec::new(), Vec::new());
        self.freezing = true;
        for output in std::iter::once(in_use).chain(others) {
            match self.shot(&output, &mut pixels) {
                Ok(shot) => screens.push(shot),
                Err(error) => log::warn!("a screen has no picture: {error}"),
            }
        }
        self.freezing = false;
        if screens.is_empty() {
            return;
        }
        let windows = self.space.elements().rev();
        let windows = windows.filter_map(|window| self.by_window(window));
        let windows = windows
            .filter(|managed| !managed.loose)
            .map(|managed| Seen {
                title: managed.title(),
                app_id: managed.app_id(),
                area: self.outer_area(managed),
            });
        let frozen = Event::Frozen {
            take,
            screens,
            windows: windows.collect(),
        };
        self.link.tell_with(frozen, pixels);
    }

    /// A screen without the pointer and the part that has it, whose pixels go after the others.
    fn shot(&mut self, output: &Output, pixels: &mut Vec<u8>) -> Result<Shot, Failure> {
        let screen = self.space.output_geometry(output).ok_or("it is off")?;
        let size = screen_size(output).ok_or("it is off")?;
        let scale = output.current_scale().fractional_scale();
        let all = Rectangle::from_size(size);
        let at = self.pointer.current_location() - screen.loc.to_f64();
        let at = at.to_physical(scale).to_i32_round::<i32>();
        let around = (f64::from(POINTER) * scale).round() as i32;
        let around = Rectangle::new(
            (at.x - around, at.y - around).into(),
            (2 * around, 2 * around).into(),
        );
        let pointed = all.contains(at).then(|| all.intersection(around)).flatten();
        let mut backend = self.backend.take().ok_or("it is drawing")?;
        let mut take = |part, pointer| {
            let wanted = Wanted {
                output: output.clone(),
                part,
                transform: Transform::Normal,
                pointer,
            };
            self.pixels(backend.renderer(), &wanted)
        };
        let whole = take(all, false);
        let pointed = pointed.map(|part| (part, take(part, true)));
        self.backend = Some(backend);
        pixels.extend(whole?);
        let pointer = match pointed {
            Some((part, Ok(around))) => {
                pixels.extend(around);
                Some(Patch {
                    x: part.loc.x as u32,
                    y: part.loc.y as u32,
                    width: part.size.w as u32,
                    height: part.size.h as u32,
                })
            }
            Some((_, Err(error))) => {
                log::debug!("the pointer has no picture: {error}");
                None
            }
            None => None,
        };
        Ok(Shot {
            area: Area::new(screen.loc.x, screen.loc.y, screen.size.w, screen.size.h),
            width: size.w as u32,
            height: size.h as u32,
            pointer,
        })
    }

    fn give(&mut self, asked: &Asked) -> Result<(), Failure> {
        let mut backend = self.backend.take().ok_or("it is drawing")?;
        let pixels = self.pixels(backend.renderer(), &asked.wanted);
        self.backend = Some(backend);
        let pixels = pixels?;
        if !asked.buffer.is_alive() {
            return Err("its place is gone".into());
        }
        write(&asked.buffer, asked.wanted.part.size, &pixels)?;
        let time = std::time::Duration::from(self.clock.now());
        let seconds = time.as_secs();
        asked.frame.flags(Flags::empty());
        if asked.changes {
            let size = asked.wanted.part.size;
            asked.frame.damage(0, 0, size.w as u32, size.h as u32);
        }
        asked.frame.ready(
            (seconds >> 32) as u32,
            (seconds & 0xffff_ffff) as u32,
            time.subsec_nanos(),
        );
        Ok(())
    }

    fn pixels(&mut self, renderer: &mut GlesRenderer, wanted: &Wanted) -> Result<Vec<u8>, Failure> {
        let output = &wanted.output;
        let mode = output.current_mode().ok_or("it is off")?.size;
        let seen = output.current_transform().transform_size(mode);
        let size = wanted.transform.invert().transform_size(seen);
        let elements = self.elements(renderer, output, wanted.pointer);
        let buffer: Size<i32, Buffer> = (size.w, size.h).into();
        let mut texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, buffer)?;
        let mut target = renderer.bind(&mut texture)?;
        let scale = Scale::from(output.current_scale().fractional_scale());
        let mut damage = OutputDamageTracker::new(size, scale, wanted.transform);
        damage.render_output(renderer, &mut target, 0, &elements, BACKGROUND)?;
        let part = wanted.part;
        let part = Rectangle::new(
            (part.loc.x, part.loc.y).into(),
            (part.size.w, part.size.h).into(),
        );
        let copy = renderer.copy_framebuffer(&target, part, Fourcc::Abgr8888)?;
        let mut pixels = renderer.map_texture(&copy)?.to_vec();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            // The programs do not read it, and the shell draws it.
            pixel[3] = u8::MAX;
        }
        Ok(pixels)
    }

    fn wanted(&self, output: &WlOutput, pointer: bool, part: Option<[i32; 4]>) -> Option<Wanted> {
        let output = Output::from_resource(output)?;
        let all = Rectangle::from_size(screen_size(&output)?);
        let part = match part {
            None => all,
            Some([x, y, width, height]) => {
                let scale = output.current_scale().fractional_scale();
                let part = Rectangle::<i32, smithay::utils::Logical>::new(
                    (x, y).into(),
                    (width.max(0), height.max(0)).into(),
                );
                let part = part.to_physical_precise_round(scale);
                all.intersection(part).filter(|part| !part.is_empty())?
            }
        };
        let transform = output.current_transform();
        Some(Wanted {
            part: transform.invert().transform_rect_in(part, &all.size),
            output,
            transform,
            pointer,
        })
    }
}

fn screen_size(output: &Output) -> Option<Size<i32, Physical>> {
    Some(
        output
            .current_transform()
            .transform_size(output.current_mode()?.size),
    )
}

fn write(buffer: &WlBuffer, size: Size<i32, Physical>, pixels: &[u8]) -> Result<(), Failure> {
    let row = 4 * size.w as usize;
    with_buffer_contents_mut(buffer, |start, length, data| {
        let fits = data.width == size.w
            && data.height == size.h
            && data.stride >= 4 * size.w
            && data.offset >= 0
            && data.format == FORMAT;
        let (offset, stride) = (data.offset as usize, data.stride as usize);
        if !fits
            || offset + stride * size.h as usize > length
            || pixels.len() < row * size.h as usize
        {
            return Err("its place is another");
        }
        // SAFETY: Smithay says that `length` bytes can be written from `start` until this ends.
        #[allow(unsafe_code)]
        let place = unsafe { std::slice::from_raw_parts_mut(start, length) };
        let rows = place[offset..]
            .chunks_mut(stride)
            .zip(pixels.chunks_exact(row));
        for (to, from) in rows.take(size.h as usize) {
            to[..row].copy_from_slice(from);
        }
        Ok(())
    })??;
    Ok(())
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for Vesper {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<ZwlrScreencopyManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(manager, ());
    }

    fn can_view(client: Client, (): &()) -> bool {
        trusted(&client)
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for Vesper {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use zwlr_screencopy_manager_v1::Request;
        let (frame, wanted) = match request {
            Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => (frame, state.wanted(&output, overlay_cursor != 0, None)),
            Request::CaptureOutputRegion {
                frame,
                overlay_cursor,
                output,
                x,
                y,
                width,
                height,
            } => {
                let part = Some([x, y, width, height]);
                (frame, state.wanted(&output, overlay_cursor != 0, part))
            }
            _ => return,
        };
        let frame = init.init(frame, Frame(Mutex::new(wanted.clone())));
        let Some(wanted) = wanted else {
            return frame.failed();
        };
        let (width, height) = (wanted.part.size.w as u32, wanted.part.size.h as u32);
        frame.buffer(FORMAT, width, height, 4 * width);
        if frame.version() >= zwlr_screencopy_frame_v1::EVT_BUFFER_DONE_SINCE {
            frame.buffer_done();
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, Frame> for Vesper {
    fn request(
        state: &mut Self,
        _: &Client,
        frame: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        wanted: &Frame,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use zwlr_screencopy_frame_v1::Request;
        let (buffer, changes) = match request {
            Request::Copy { buffer } => (buffer, false),
            Request::CopyWithDamage { buffer } => (buffer, true),
            _ => return,
        };
        let wanted = wanted.0.lock().ok().and_then(|mut wanted| wanted.take());
        match wanted {
            Some(wanted) => state.captures.0.push(Asked {
                frame: frame.clone(),
                wanted,
                buffer,
                changes,
            }),
            None => frame.post_error(
                zwlr_screencopy_frame_v1::Error::AlreadyUsed,
                "one picture for each frame",
            ),
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, frame: &ZwlrScreencopyFrameV1, _: &Frame) {
        state.captures.0.retain(|asked| asked.frame != *frame);
    }
}
