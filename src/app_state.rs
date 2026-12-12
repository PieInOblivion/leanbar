use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use rustix::io::{Errno, pwrite};
use std::os::fd::{AsFd, OwnedFd};

use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::{
        wl_buffer::WlBuffer,
        wl_compositor::WlCompositor,
        wl_registry::{self, WlRegistry},
        wl_shm::{self, WlShm},
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport,
    wp_viewporter::WpViewporter,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{self, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1},
};

use crate::bar_renderer::{BarRenderer, BarState};
use crate::config::{BUFFER_HEIGHT, BUFFER_WIDTH, LOGICAL_HEIGHT, LOGICAL_WIDTH};
use crate::error::LeanbarError;
use crate::font::FontAtlas;

#[derive(Default)]
struct Globals {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    layer_shell: Option<ZwlrLayerShellV1>,
    viewporter: Option<WpViewporter>,
}

pub struct AppState {
    _layer_surface: ZwlrLayerSurfaceV1,
    wl_surface: WlSurface,
    viewport: WpViewport,
    buffer: WlBuffer,
    memfd: OwnedFd,
    pixels: Vec<[u8; 4]>,
    configured: bool,

    renderer: BarRenderer,
    pub bar: BarState,
    force_full_redraw: bool,
}

impl AppState {
    pub fn init(
        conn: &Connection,
        qh: &QueueHandle<Self>,
        atlas: FontAtlas,
        bar: BarState,
    ) -> Result<Self, LeanbarError> {
        let mut reg_queue = conn.new_event_queue::<Globals>();
        let _registry = conn.display().get_registry(&reg_queue.handle(), ());
        let mut globals = Globals::default();
        reg_queue.roundtrip(&mut globals)?;

        let compositor = globals
            .compositor
            .ok_or_else(|| LeanbarError::Wayland("missing wl_compositor".into()))?;
        let shm = globals
            .shm
            .ok_or_else(|| LeanbarError::Wayland("missing wl_shm".into()))?;
        let layer_shell = globals
            .layer_shell
            .ok_or_else(|| LeanbarError::Wayland("missing zwlr_layer_shell_v1".into()))?;
        let viewporter = globals
            .viewporter
            .ok_or_else(|| LeanbarError::Wayland("missing wp_viewporter".into()))?;

        let wl_surface = compositor.create_surface(qh, ());
        let viewport = viewporter.get_viewport(&wl_surface, qh, ());
        viewport.set_destination(LOGICAL_WIDTH, LOGICAL_HEIGHT as i32);

        let layer_surface = layer_shell.get_layer_surface(
            &wl_surface,
            None,
            zwlr_layer_shell_v1::Layer::Top,
            "leanbar".to_string(),
            qh,
            (),
        );
        layer_surface.set_anchor(
            zwlr_layer_surface_v1::Anchor::Bottom
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        );
        layer_surface.set_size(0, LOGICAL_HEIGHT);
        layer_surface.set_exclusive_zone(LOGICAL_HEIGHT as i32);
        wl_surface.commit();

        let stride = BUFFER_WIDTH * 4;
        let size = stride * BUFFER_HEIGHT;
        let memfd = memfd_create("leanbar-shm", MemfdFlags::CLOEXEC)?;
        ftruncate(&memfd, size as u64)?;

        let pool = shm.create_pool(memfd.as_fd(), size as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            BUFFER_WIDTH as i32,
            BUFFER_HEIGHT as i32,
            stride as i32,
            wl_shm::Format::Argb8888,
            qh,
            (),
        );
        pool.destroy();

        Ok(Self {
            _layer_surface: layer_surface,
            wl_surface,
            viewport,
            buffer,
            memfd,
            pixels: vec![[0; 4]; BUFFER_WIDTH * BUFFER_HEIGHT],
            configured: false,
            renderer: BarRenderer::new(atlas),
            bar,
            force_full_redraw: true,
        })
    }

    pub fn redraw_and_commit(&mut self) {
        if !self.configured {
            return;
        }

        let surface = &self.wl_surface;
        let rendered = self.renderer.render_frame(
            &mut self.pixels,
            &self.bar,
            self.force_full_redraw,
            |x, w| {
                surface.damage_buffer(x as i32, 0, w as i32, BUFFER_HEIGHT as i32);
            },
        );

        if rendered {
            self.force_full_redraw = false;
            write_all_at(&self.memfd, self.pixels.as_flattened());
            self.wl_surface.attach(Some(&self.buffer), 0, 0);
            self.wl_surface.commit();
        }
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.buffer.destroy();
    }
}

fn write_all_at(fd: &OwnedFd, mut data: &[u8]) {
    let mut offset = 0u64;
    while !data.is_empty() {
        match pwrite(fd, data, offset) {
            Ok(0) => break,
            Ok(n) => {
                data = &data[n..];
                offset += n as u64;
            }
            Err(Errno::INTR) => continue,
            Err(_) => break,
        }
    }
}

impl Dispatch<WlRegistry, ()> for Globals {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qhandle: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind(name, 4, qhandle, ()));
                }
                "wl_shm" => {
                    state.shm = Some(registry.bind(name, 1, qhandle, ()));
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(registry.bind(name, 4, qhandle, ()));
                }
                "wp_viewporter" => {
                    state.viewporter = Some(registry.bind(name, 1, qhandle, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for AppState {
    fn event(
        state: &mut Self,
        layer_surface: &ZwlrLayerSurfaceV1,
        event: <ZwlrLayerSurfaceV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
            layer_surface.ack_configure(serial);
            state.configured = true;
            state.force_full_redraw = true;
            state.redraw_and_commit();
        }
    }
}

wayland_client::delegate_noop!(Globals: ignore WlCompositor);
wayland_client::delegate_noop!(Globals: ignore WlShm);
wayland_client::delegate_noop!(Globals: ignore ZwlrLayerShellV1);
wayland_client::delegate_noop!(Globals: ignore WpViewporter);
wayland_client::delegate_noop!(AppState: ignore WpViewport);
wayland_client::delegate_noop!(AppState: ignore WlSurface);
wayland_client::delegate_noop!(AppState: ignore WlBuffer);
wayland_client::delegate_noop!(AppState: ignore wayland_client::protocol::wl_shm_pool::WlShmPool);
