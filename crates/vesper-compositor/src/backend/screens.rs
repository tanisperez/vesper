//! The screens of the computer, through DRM, and its keyboards and mice, through libinput. The session gives
//! both, and takes them away while another session is on the screen.
//!
//! One graphics card draws and shows. The screens of a second card stay off.

use std::collections::HashMap;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::compositor::FrameFlags;
use smithay::backend::drm::exporter::gbm::GbmFramebufferExporter;
use smithay::backend::drm::output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmEvent, DrmEventMetadata, DrmEventTime, DrmNode, NodeType};
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::input::InputEvent;
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session as _};
use smithay::backend::udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu};
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::input::keyboard::LedState;
use smithay::output::{Mode, Output, PhysicalProperties};
use smithay::reexports::drm::control::{self, Device as _, ModeTypeFlags, connector, crtc};
use smithay::reexports::input::event::gesture::GestureEventCoordinates as _;
use smithay::reexports::input::{Device, DeviceCapability, Libinput};
use smithay::reexports::rustix::fs::OFlags;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind;
use smithay::reexports::wayland_server::backend::GlobalId;
use smithay::utils::{DeviceFd, Monotonic, Time};
use smithay::wayland::presentation::Refresh;
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};
use vesper_core::energy::Lid;
use vesper_core::layout::Area;
use vesper_core::link::Event as Told;
use vesper_core::night;
use vesper_core::screens::{self, Identity, Shows, Turn};

use super::{Backend, Drawn};
use crate::Failure;
use crate::render::{BACKGROUND, Element};
use crate::state::{Vesper, frame};

type Allocator = GbmAllocator<DrmDeviceFd>;
type Exporter = GbmFramebufferExporter<DrmDeviceFd>;
type Seen = Option<OutputPresentationFeedback>;

/// Ten bits for each color where it can be, as the good screens want.
const FORMATS: [Fourcc; 4] = [
    Fourcc::Abgr2101010,
    Fourcc::Argb2101010,
    Fourcc::Abgr8888,
    Fourcc::Argb8888,
];

struct Shown {
    output: Output,
    /// The programs do not know of a screen that shows the same as another.
    global: Option<GlobalId>,
    drm: DrmOutput<Allocator, Exporter, Seen, DrmDeviceFd>,
}

/// A screen that is plugged in, also when nothing is on it.
#[derive(Clone)]
struct Plugged {
    crtc: crtc::Handle,
    connector: connector::Info,
    about: screens::Screen,
}

pub struct Screens {
    session: LibSeatSession,
    renderer: GlesRenderer,
    manager: DrmOutputManager<Allocator, Exporter, Seen, DrmDeviceFd>,
    scanner: DrmScanner,
    /// The one of the computer goes first, and the others in the order that they came.
    connected: Vec<Plugged>,
    shown: HashMap<crtc::Handle, Shown>,
    keyboards: Vec<Device>,
    /// The keyboards too.
    devices: Vec<Device>,
    /// Another session is on the screen.
    away: bool,
}

pub fn start(state: &mut Vesper) -> Result<(), Failure> {
    let (mut session, notices) =
        LibSeatSession::new().map_err(|error| format!("no session for the screens: {error}"))?;
    let seat = session.seat();
    let path = match std::env::var_os("VESPER_CARD") {
        Some(path) => Some(path.into()),
        None => primary_gpu(&seat)?.or_else(|| all_gpus(&seat).ok()?.into_iter().next()),
    };
    let path = path.ok_or("there is no graphics card")?;
    let node = DrmNode::from_path(&path)?;
    log::info!("the graphics card is {}", path.display());

    let flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
    let card = DrmDeviceFd::new(DeviceFd::from(session.open(&path, flags)?));
    let (drm, events) = DrmDevice::new(card.clone(), true)?;
    let gbm = GbmDevice::new(card)?;
    // SAFETY: the card stays open for as long as the display, which holds it.
    #[allow(unsafe_code)]
    let display = unsafe { EGLDisplay::new(gbm.clone()) }?;
    let context = EGLContext::new(&display)?;
    let formats = context.dmabuf_render_formats().clone();
    // SAFETY: the context was made just now, and is of this thread only.
    #[allow(unsafe_code)]
    let mut renderer = unsafe { GlesRenderer::new(context) }?;
    let render = node.node_with_type(NodeType::Render).and_then(Result::ok);
    state.prepare(&mut renderer, Some(render.unwrap_or(node).dev_id()))?;
    let flags = GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT;
    let manager = DrmOutputManager::new(
        drm,
        GbmAllocator::new(gbm.clone(), flags),
        GbmFramebufferExporter::new(gbm.clone(), Some(render.unwrap_or(node))),
        Some(gbm),
        FORMATS,
        formats,
    );
    state.backend = Some(Backend::Screens(Box::new(Screens {
        session: session.clone(),
        renderer,
        manager,
        scanner: DrmScanner::new(),
        connected: Vec::new(),
        shown: HashMap::new(),
        keyboards: Vec::new(),
        devices: Vec::new(),
        away: false,
    })));
    state.look_at_screens();
    if state.screens.is_empty() {
        log::warn!("there is no screen yet");
    }

    state
        .handle
        .insert_source(events, |event, metadata, state| match event {
            DrmEvent::VBlank(crtc) => state.screen_shown(crtc, metadata.as_ref()),
            DrmEvent::Error(error) => log::error!("the graphics card failed: {error}"),
        })?;
    let mut input = Libinput::new_with_udev(LibinputSessionInterface::from(session));
    input
        .udev_assign_seat(&seat)
        .map_err(|()| "no keyboards nor mice")?;
    state.handle.insert_source(
        LibinputInputBackend::new(input.clone()),
        |mut event, (), state| {
            state.device_event(&mut event);
            state.input(event);
        },
    )?;
    state
        .handle
        .insert_source(notices, move |event, (), state| match event {
            SessionEvent::PauseSession => {
                input.suspend();
                state.leave();
            }
            SessionEvent::ActivateSession => {
                if input.resume().is_err() {
                    log::error!("the keyboards and the mice did not come back");
                }
                state.come_back();
            }
        })?;
    let watcher = UdevBackend::new(&seat)?;
    let mine = node.dev_id();
    state
        .handle
        .insert_source(watcher, move |event, (), state| match event {
            UdevEvent::Changed { device_id } if device_id == mine => state.look_at_screens(),
            UdevEvent::Added { path, .. } => {
                log::info!("the graphics card {} is not used", path.display())
            }
            _ => {}
        })?;
    // In the middle of the first screen.
    if let Some(output) = state.space.outputs().next().cloned() {
        let area = state.screen_area(&output);
        let middle = (area.x + area.width / 2, area.y + area.height / 2);
        state
            .pointer
            .set_location(smithay::utils::Point::from(middle).to_f64());
    }
    Ok(())
}

impl Vesper {
    fn screens(&mut self) -> Option<&mut Screens> {
        match &mut self.backend {
            Some(Backend::Screens(screens)) => Some(screens),
            _ => None,
        }
    }

    /// Screens that were plugged in or out.
    fn look_at_screens(&mut self) {
        let Some(screens) = self.screens() else {
            return;
        };
        let events = match screens.scanner.scan_connectors(screens.manager.device()) {
            Ok(events) => events,
            Err(error) => return log::warn!("the screens are not known: {error}"),
        };
        for event in events {
            match event {
                DrmScanEvent::Connected {
                    connector,
                    crtc: Some(crtc),
                } => {
                    if let Some(screens) = self.screens() {
                        screens.plug(crtc, connector);
                    }
                }
                DrmScanEvent::Disconnected {
                    crtc: Some(crtc), ..
                } => {
                    if let Some(screens) = self.screens() {
                        screens.connected.retain(|other| other.crtc != crtc);
                    }
                    self.close_screen(crtc);
                }
                _ => {}
            }
        }
        self.show_screens();
    }

    pub fn close_lid(&mut self, closed: bool) {
        log::info!("the lid is {}", if closed { "closed" } else { "open" });
        self.lid.closed = closed;
        self.show_screens();
    }

    /// The screen of a computer with its lid closed is off while there is another one. Of the others, the user says
    /// what they show.
    pub fn show_screens(&mut self) {
        let Some(screens) = self.screens() else {
            return;
        };
        let connected = screens.connected.clone();
        let others = connected.iter().any(|screen| !screen.about.own);
        let lid = Lid { others, ..self.lid };
        // Here and not before, so the shell knows of both together.
        self.lid = lid;
        self.link.tell(Told::Lid(lid));
        let hidden = |screen: &Plugged| lid.closed && others && screen.about.own;
        let keys = connected.iter().filter(|screen| !hidden(screen));
        let keys: Vec<&str> = keys.map(|screen| screen.about.key.as_str()).collect();
        let wanted = self.arrangement.wanted.clone();
        self.arrangement.off.clear();
        let mut gone = Vec::new();
        for screen in &connected {
            let shows = match hidden(screen) {
                true => Shows::Nothing,
                false => wanted.shows(&screen.about.key, &keys),
            };
            if shows == Shows::Nothing {
                if !hidden(screen) {
                    let mut about = screen.about.clone();
                    about.shows = shows;
                    self.arrangement.off.push(about);
                }
                gone.push(screen.crtc);
                continue;
            }
            let shown = self.screens();
            if !shown.is_some_and(|screens| screens.shown.contains_key(&screen.crtc))
                && let Err(error) = self.open_screen(screen)
            {
                log::error!("a screen stays off: {error}");
                continue;
            }
            self.show_on(screen.crtc, shows);
            self.use_mode(screen, wanted.of(&screen.about.key).mode);
        }
        // After the new ones, so the windows always have a screen.
        for crtc in gone {
            self.close_screen(crtc);
        }
        self.tell_screens(false);
    }

    fn open_screen(&mut self, screen: &Plugged) -> Result<(), Failure> {
        let Plugged {
            crtc,
            connector,
            about,
        } = screen;
        let name = about.plug.clone();
        let light = self.arrangement.warmth;
        let screens = self.screens().ok_or("no graphics card")?;
        let mode = usual_mode(connector).ok_or("it has no size")?;
        let (width, height) = connector.size().unwrap_or_default();
        let output = Output::new(
            name.clone(),
            PhysicalProperties {
                size: (width as i32, height as i32).into(),
                subpixel: connector.subpixel().into(),
                make: "Unknown".to_string(),
                model: name.clone(),
            },
        );
        let shown = Mode::from(mode);
        output.set_preferred(shown);
        output.change_current_state(Some(shown), None, None, None);
        let drm = screens.manager.initialize_output::<_, Element>(
            *crtc,
            mode,
            &[connector.handle()],
            &output,
            None,
            &mut screens.renderer,
            &DrmOutputRenderElements::default(),
        );
        let drm = drm.map_err(|error| error.to_string())?;
        log::info!(
            "{name}: {}x{} at {} mHz",
            shown.size.w,
            shown.size.h,
            shown.refresh
        );
        screens.shown.insert(
            *crtc,
            Shown {
                output: output.clone(),
                global: None,
                drm,
            },
        );
        screens.warm_one(*crtc, light);
        let mut about = about.clone();
        // Until it is known that it is not the same as another.
        about.shows = Shows::Nothing;
        self.add_screen(output, about);
        if screen.about.own {
            // At the left, where it was before its lid was closed.
            self.screens.rotate_right(1);
        }
        self.in_use();
        Ok(())
    }

    /// Gives a screen its part of the desktop, or the one of the main screen.
    fn show_on(&mut self, crtc: crtc::Handle, shows: Shows) {
        let display = self.display.clone();
        let shown = self
            .screens()
            .and_then(|screens| screens.shown.get_mut(&crtc));
        let Some(shown) = shown else { return };
        let output = shown.output.clone();
        match (shows, shown.global.take()) {
            (Shows::Own, None) => shown.global = Some(output.create_global::<Self>(&display)),
            (Shows::Own, global) => shown.global = global,
            (_, Some(global)) => display.remove_global::<Self>(global),
            (_, None) => {}
        }
        let mut screens = self.screens.iter_mut();
        let Some(screen) = screens.find(|screen| screen.output == output) else {
            return;
        };
        if screen.about.shows == shows {
            return;
        }
        screen.about.shows = shows;
        if shows != Shows::Own {
            self.space.unmap_output(&output);
        }
        self.arrange_screens();
    }

    /// The mode that the user chose, or the usual one when the screen has no such thing.
    fn use_mode(&mut self, screen: &Plugged, wanted: Option<screens::Mode>) {
        let modes = screen.connector.modes();
        let same = |mode: &&control::Mode| Some(plain(**mode)) == wanted;
        let Some(mode) = modes
            .iter()
            .find(same)
            .copied()
            .or(usual_mode(&screen.connector))
        else {
            return;
        };
        let new = Mode::from(mode);
        let light = self.arrangement.warmth;
        let Some(screens) = self.screens() else {
            return;
        };
        let Some(shown) = screens.shown.get_mut(&screen.crtc) else {
            return;
        };
        let output = shown.output.clone();
        if output.current_mode() == Some(new) || screens.away {
            return;
        }
        let none = DrmOutputRenderElements::<_, Element>::default();
        let used = shown.drm.use_mode(mode, &mut screens.renderer, &none);
        if let Err(error) = used {
            return log::warn!("{} keeps its size: {error}", output.name());
        }
        screens.warm_one(screen.crtc, light);
        log::info!("{}: {}", output.name(), plain(mode).key());
        output.change_current_state(Some(new), None, None, None);
        let millimeters = output.physical_properties().size.w;
        let mut all = self.screens.iter_mut();
        if let Some(known) = all.position(|known| known.output == output) {
            let about = &mut self.screens[known].about;
            about.mode = plain(mode);
            about.pixels = about.mode.size();
            about.usual = screens::usual(about.pixels, millimeters.unsigned_abs());
            self.screens[known].waiting = false;
            self.scale_screen(known);
            self.arrange_screens();
            self.fit_windows();
        }
    }

    fn close_screen(&mut self, crtc: crtc::Handle) {
        let shown = self
            .screens()
            .and_then(|screens| screens.shown.remove(&crtc));
        if let Some(shown) = shown {
            log::info!("{} is gone", shown.output.name());
            if let Some(global) = shown.global {
                self.display.remove_global::<Vesper>(global);
            }
            self.remove_screen(&shown.output);
        }
    }

    fn screen_shown(&mut self, crtc: crtc::Handle, about: Option<&DrmEventMetadata>) {
        let now = self.clock.now();
        let Some(shown) = self
            .screens()
            .and_then(|screens| screens.shown.get_mut(&crtc))
        else {
            return;
        };
        let output = shown.output.clone();
        match shown.drm.frame_submitted() {
            Ok(Some(Some(mut feedback))) => {
                let (time, kind): (Time<Monotonic>, _) = match about.map(|about| about.time) {
                    Some(DrmEventTime::Monotonic(time)) if time != Duration::ZERO => (
                        time.into(),
                        Kind::Vsync | Kind::HwClock | Kind::HwCompletion,
                    ),
                    _ => (now, Kind::Vsync),
                };
                let number = about.map_or(0, |about| u64::from(about.sequence));
                feedback.presented(time, Refresh::fixed(frame(&output)), number, kind);
            }
            Ok(_) => {}
            Err(error) => log::warn!("a picture was not seen: {error}"),
        }
        self.shown(&output);
    }

    fn device_event(&mut self, event: &mut InputEvent<LibinputInputBackend>) {
        if let InputEvent::GestureSwipeUpdate { event } = event {
            let moved = (event.dx_unaccelerated(), event.dy_unaccelerated());
            self.stage.plain = Some(moved.into());
            return;
        }
        let leds = self
            .seat
            .get_keyboard()
            .map(|keyboard| keyboard.led_state());
        let input = self.input.clone();
        let Some(screens) = self.screens() else {
            return;
        };
        match event {
            InputEvent::DeviceAdded { device } => {
                if device.has_capability(DeviceCapability::Keyboard) {
                    if let Some(leds) = leds {
                        device.led_update(leds.into());
                    }
                    screens.keyboards.push(device.clone());
                }
                crate::devices::set_up(device, &input);
                screens.devices.push(device.clone());
            }
            InputEvent::DeviceRemoved { device } => {
                screens.keyboards.retain(|other| other != device);
                screens.devices.retain(|other| other != device);
            }
            _ => {}
        }
    }

    fn leave(&mut self) {
        log::info!("another session is on the screen");
        if let Some(screens) = self.screens() {
            screens.away = true;
            screens.manager.pause();
        }
        // The keys that were down there are not down here anymore.
        self.keys.kept.clear();
    }

    fn come_back(&mut self) {
        log::info!("the session is on the screen again");
        let light = self.arrangement.warmth;
        if let Some(screens) = self.screens() {
            screens.away = false;
            if let Err(error) = screens.manager.activate(false) {
                log::error!("the graphics card did not come back: {error}");
            }
            for shown in screens.shown.values() {
                shown.drm.reset_buffers();
            }
            screens.warm(light);
        }
        for screen in &mut self.screens {
            screen.waiting = false;
        }
        self.look_at_screens();
        self.in_use();
        self.changed();
    }
}

impl Screens {
    fn plug(&mut self, crtc: crtc::Handle, connector: connector::Info) {
        let warms = self.manager.device().get_crtc(crtc);
        let warms = warms.is_ok_and(|crtc| crtc.gamma_length() > 1);
        let Some(mode) = usual_mode(&connector) else {
            return log::warn!("a screen has no size");
        };
        let plug = format!(
            "{}-{}",
            connector.interface().as_str(),
            connector.interface_id()
        );
        let identity = identity(self.manager.device(), connector.handle());
        let mode = plain(mode);
        let pixels = mode.size();
        let (width, _) = connector.size().unwrap_or_default();
        let mut modes: Vec<screens::Mode> = Vec::new();
        for mode in connector.modes() {
            let mode = plain(*mode);
            if !modes.contains(&mode) {
                modes.push(mode);
            }
        }
        modes.sort_by_key(|mode| {
            std::cmp::Reverse((mode.width * mode.height, mode.width, mode.refresh))
        });
        let about = screens::Screen {
            key: identity
                .as_ref()
                .map_or(plug.clone(), |known| known.key.clone()),
            name: identity
                .and_then(|known| known.name)
                .unwrap_or(plug.clone()),
            plug,
            own: is_own(&connector),
            pixels,
            area: Area::new(0, 0, pixels.0, pixels.1),
            usual: screens::usual(pixels, width),
            scale: 100,
            modes,
            mode,
            turn: Turn::None,
            shows: Shows::Nothing,
            warms,
        };
        let place = if about.own { 0 } else { self.connected.len() };
        let screen = Plugged {
            crtc,
            connector,
            about,
        };
        self.connected.insert(place, screen);
    }

    /// The graphics card does it by itself, after the picture is drawn. A capture has the colors as they are.
    pub fn warm(&self, light: u16) {
        for crtc in self.shown.keys() {
            self.warm_one(*crtc, light);
        }
    }

    fn warm_one(&self, crtc: crtc::Handle, light: u16) {
        if self.away {
            return;
        }
        let device = self.manager.device();
        let done = device.get_crtc(crtc).and_then(|about| {
            let steps = about.gamma_length() as usize;
            if steps < 2 {
                return Ok(());
            }
            let [red, green, blue] = night::colors(light).map(|part| night::ramp(part, steps));
            device.set_gamma(crtc, &red, &green, &blue)
        });
        if let Err(error) = done {
            log::warn!("a screen keeps its colors: {error}");
        }
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        &mut self.renderer
    }

    pub fn draw(&mut self, state: &mut Vesper, output: &Output) -> Drawn {
        if self.away || state.rest.is_off() {
            return Drawn::Off;
        }
        let Some(shown) = self
            .shown
            .values_mut()
            .find(|shown| shown.output == *output)
        else {
            return Drawn::Off;
        };
        let elements = match state.mirrored(output) {
            Some(other) => state.copy_of(&mut self.renderer, &other, output),
            None => state.elements(&mut self.renderer, output, true),
        };
        let drawn = shown.drm.render_frame(
            &mut self.renderer,
            &elements,
            BACKGROUND,
            FrameFlags::DEFAULT,
        );
        let (empty, states) = match drawn {
            Ok(drawn) => (drawn.is_empty, drawn.states),
            Err(error) => {
                log::warn!("a picture was not drawn on {}: {error}", output.name());
                state.changed();
                return Drawn::Untold;
            }
        };
        if empty {
            state.tell_drawn(output);
            return Drawn::Untold;
        }
        let feedback = state.feedback(output, &states);
        let queued = shown.drm.queue_frame(Some(feedback));
        state.tell_drawn(output);
        match queued {
            Ok(()) => Drawn::Told,
            Err(error) => {
                log::warn!("a picture did not go to {}: {error}", output.name());
                state.changed();
                Drawn::Untold
            }
        }
    }

    pub fn turn_off(&mut self) {
        if self.away {
            return;
        }
        for shown in self.shown.values() {
            let done = shown.drm.with_compositor(|compositor| compositor.clear());
            if let Err(error) = done {
                log::warn!("{} stays on: {error}", shown.output.name());
            }
        }
    }

    pub fn change_terminal(&mut self, number: i32) {
        if let Err(error) = self.session.change_vt(number) {
            log::warn!("could not go to the terminal {number}: {error}");
        }
    }

    pub fn set_devices_up(&mut self, input: &vesper_core::input::Input) {
        for device in &mut self.devices {
            crate::devices::set_up(device, input);
        }
    }

    pub fn lights(&mut self, leds: LedState) {
        for keyboard in &mut self.keyboards {
            keyboard.led_update(leds.into());
        }
    }
}

/// The one that the screen prefers.
fn usual_mode(screen: &connector::Info) -> Option<control::Mode> {
    let modes = screen.modes();
    let mut preferred = modes.iter();
    let preferred = preferred.find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED));
    preferred.or(modes.first()).copied()
}

fn plain(mode: control::Mode) -> screens::Mode {
    let mode = Mode::from(mode);
    screens::Mode {
        width: mode.size.w,
        height: mode.size.h,
        refresh: mode.refresh,
    }
}

/// Whether it is the one of the computer.
fn is_own(screen: &connector::Info) -> bool {
    use connector::Interface;
    matches!(
        screen.interface(),
        Interface::EmbeddedDisplayPort | Interface::LVDS | Interface::DSI
    )
}

/// What a screen says of itself, which the ones of a virtual machine may not.
fn identity(device: &DrmDevice, screen: connector::Handle) -> Option<Identity> {
    let properties = device.get_properties(screen).ok()?;
    let edid = properties.into_iter().find_map(|(property, value)| {
        let about = device.get_property(property).ok()?;
        let own = about.name().to_bytes() == b"EDID";
        own.then(|| about.value_type().convert_value(value).as_blob())?
    })?;
    screens::identity(&device.get_property_blob(edid).ok()?)
}
