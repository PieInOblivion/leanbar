use std::env;
use std::io::{BufRead, BufReader, ErrorKind};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use crate::error::LeanbarError;

#[derive(Clone, Copy, PartialEq)]
pub struct Workspaces {
    pub active: u8,
    pub occupied: u16,
}

pub struct HyprlandIpc {
    reader: BufReader<UnixStream>,
    line: Vec<u8>,
}

impl AsFd for HyprlandIpc {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.reader.get_ref().as_fd()
    }
}

impl HyprlandIpc {
    pub fn connect() -> Result<Self, LeanbarError> {
        let runtime_dir =
            env::var("XDG_RUNTIME_DIR").map_err(|_| LeanbarError::MissingEnv("XDG_RUNTIME_DIR"))?;
        let his = env::var("HYPRLAND_INSTANCE_SIGNATURE")
            .map_err(|_| LeanbarError::MissingEnv("HYPRLAND_INSTANCE_SIGNATURE"))?;

        let socket_path = PathBuf::from(runtime_dir)
            .join("hypr")
            .join(his)
            .join(".socket2.sock");

        let stream = UnixStream::connect(&socket_path)?;
        stream.set_nonblocking(true)?;

        Ok(Self {
            reader: BufReader::with_capacity(512, stream),
            line: Vec::with_capacity(256),
        })
    }

    /// Drain all buffered events from the socket.
    /// Returns `Ok(changed)` or `Err(())` if Hyprland closed the connection.
    pub fn drain_events(&mut self, ws: &mut Workspaces) -> Result<bool, ()> {
        let mut changed = false;
        loop {
            match self.reader.read_until(b'\n', &mut self.line) {
                Ok(0) => return Err(()),
                Ok(_) => {
                    if let Some(line) = self.line.strip_suffix(b"\n") {
                        changed |= handle_event(line, ws);
                    }
                    self.line.clear();
                    if self.line.capacity() > 4096 {
                        self.line.shrink_to(256);
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(changed),
                Err(_) => return Err(()),
            }
        }
    }
}

fn handle_event(line: &[u8], ws: &mut Workspaces) -> bool {
    let prev = *ws;
    if let Some(id) = line.strip_prefix(b"workspace>>").and_then(parse_ws) {
        ws.active = id;
        ws.occupied |= 1 << (id - 1);
    } else if let Some(id) = line.strip_prefix(b"createworkspace>>").and_then(parse_ws) {
        ws.occupied |= 1 << (id - 1);
    } else if let Some(id) = line.strip_prefix(b"destroyworkspace>>").and_then(parse_ws) {
        ws.occupied &= !(1 << (id - 1));
    }
    *ws != prev
}

fn parse_ws(data: &[u8]) -> Option<u8> {
    match data {
        [b @ b'1'..=b'9'] => Some(b - b'0'),
        [b'1', b'0'] => Some(10),
        _ => None,
    }
}
