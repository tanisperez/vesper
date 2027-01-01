//! Lets a program give back its list of protocols, `wl_registry`, which otherwise stays until the program ends.
//! Vulkan asks for several each time that a window opens, and the shell opens windows all day.

use smithay::reexports::wayland_server::protocol::wl_fixes::{self, WlFixes};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource as _,
};

use crate::state::Vesper;

/// The next one also asks to wait for the programs before a protocol goes, which nothing here needs.
const VERSION: u32 = 1;

pub fn offer(display: &DisplayHandle) {
    display.create_global::<Vesper, WlFixes, ()>(VERSION, ());
}

impl GlobalDispatch<WlFixes, ()> for Vesper {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        fixes: New<WlFixes>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(fixes, ());
    }
}

impl Dispatch<WlFixes, ()> for Vesper {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlFixes,
        request: wl_fixes::Request,
        (): &(),
        display: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wl_fixes::Request::DestroyRegistry { registry } = request {
            let gone = display
                .backend_handle()
                .destroy_object::<Self>(&registry.id());
            if gone.is_err() {
                log::debug!("a list of protocols was already gone");
            }
        }
    }
}
