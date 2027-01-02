//! Core library for TailCloud.
//!
//! Everything substantive lives behind this crate: the Tailscale adapter,
//! the host file service, host discovery, the Taildrive WebDAV client and the
//! public link server. The desktop and mobile apps are thin shells over it.

pub mod clock;
pub mod discovery;
pub mod file_open;
pub mod funnel;
pub mod hello;
pub mod host;
pub mod link_client;
pub mod links;
pub mod service;
pub mod store;
pub mod taildrive;
pub mod tailscale;

/// Version of the TailCloud host protocol (the `/tailcloud/v1/hello` marker).
pub const PROTOCOL_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_protocol_is_v1() {
        assert_eq!(PROTOCOL_VERSION, 1);
    }
}
