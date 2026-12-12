use thiserror::Error;

#[derive(Error, Debug)]
pub enum LeanbarError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Atlas error: {0}")]
    Atlas(String),

    #[error("Missing environment variable: {0}")]
    MissingEnv(&'static str),

    #[error("Integer parse error: {0}")]
    ParseInt(#[from] std::num::ParseIntError),

    #[error("Wayland connection error: {0}")]
    WaylandConnect(#[from] wayland_client::ConnectError),

    #[error("Wayland dispatch error: {0}")]
    WaylandDispatch(#[from] wayland_client::DispatchError),

    #[error("Wayland error: {0}")]
    Wayland(String),

    #[error("Rustix error: {0}")]
    Rustix(#[from] rustix::io::Errno),
}
