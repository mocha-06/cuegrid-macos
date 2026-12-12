mod host;
mod macos;
mod sessions;

pub use host::cli;

#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
pub use desktop::run_desktop;
