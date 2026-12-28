//! Core library for TailCloud.
//!
//! Everything substantive lives behind this crate: the Tailscale adapter,
//! the host file service, host discovery, the Taildrive WebDAV client and the
//! public link server. The desktop and mobile apps are thin shells over it.
//!
//! This is the v1 skeleton: the public module layout is fixed up front and
//! each module is filled in by its own ticket.

pub mod discovery;
pub mod host;
pub mod links;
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
