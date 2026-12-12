use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use wayland_client::Connection;

mod app_state;
mod bar_renderer;
mod config;
mod error;
mod font;
mod hyprland;
mod system;

use app_state::AppState;
use bar_renderer::BarState;
use config::{FONT_PATH, FONT_SIZE};
use error::LeanbarError;
use hyprland::{HyprlandIpc, Workspaces};

fn main() -> Result<(), LeanbarError> {
    let mut args = std::env::args().skip(1);
    if let Some(arg) = args.next()
        && arg == "--build-font-atlas"
    {
        font::builder::run_builder_mode(&mut args)?;
        return Ok(());
    }

    println!("Starting leanbar...");

    let font_atlas = font::FontAtlas::load_or_build(FONT_PATH, FONT_SIZE)?;
    let has_battery = system::has_battery();
    let (clock, date) = system::read_clock();
    let bar = BarState {
        workspaces: Workspaces {
            active: 1,
            occupied: 1,
        },
        clock,
        date,
        battery: has_battery.then(system::read_battery),
    };

    let conn = Connection::connect_to_env()?;
    let mut event_queue = conn.new_event_queue();
    let mut state = AppState::init(&conn, &event_queue.handle(), font_atlas, bar)?;
    event_queue.roundtrip(&mut state)?;

    let timer_fd = system::create_minute_timer()?;
    let mut hyprland_ipc = HyprlandIpc::connect()?;
    let backend = conn.backend();
    let wayland_fd = backend.poll_fd();

    println!("[Main] Entering event loop");

    let readable = PollFlags::IN | PollFlags::HUP | PollFlags::ERR;

    loop {
        if let Err(e) = event_queue.dispatch_pending(&mut state) {
            eprintln!("Wayland dispatch error: {e}");
            break;
        }
        if let Err(e) = conn.flush() {
            eprintln!("Wayland flush error: {e}");
            break;
        }

        let (wl_revents, timer_revents, hypr_revents) = {
            let mut fds = [
                PollFd::new(&wayland_fd, PollFlags::IN),
                PollFd::new(&timer_fd, PollFlags::IN),
                PollFd::new(&hyprland_ipc, PollFlags::IN),
            ];
            match poll(&mut fds, None) {
                Ok(_) => {}
                Err(Errno::INTR) => continue,
                Err(e) => {
                    eprintln!("Poll error: {e}");
                    continue;
                }
            }
            (fds[0].revents(), fds[1].revents(), fds[2].revents())
        };

        let mut dirty = false;

        if hypr_revents.intersects(readable) {
            match hyprland_ipc.drain_events(&mut state.bar.workspaces) {
                Ok(changed) => dirty |= changed,
                Err(()) => {
                    println!("[Hyprland] IPC connection closed.");
                    break;
                }
            }
        }

        if timer_revents.contains(PollFlags::IN) {
            match system::drain_timer(&timer_fd) {
                Ok(true) => {
                    let (clock, date) = system::read_clock();
                    state.bar.clock = clock;
                    state.bar.date = date;
                    if has_battery {
                        state.bar.battery = Some(system::read_battery());
                    }
                    dirty = true;
                }
                Ok(false) => {}
                Err(e) => eprintln!("Timer error: {e}"),
            }
        }

        if dirty {
            state.redraw_and_commit();
        }

        if wl_revents.intersects(readable)
            && let Some(guard) = conn.prepare_read()
            && let Err(e) = guard.read()
        {
            eprintln!("Wayland read error: {e}");
            break;
        }
    }

    Ok(())
}
