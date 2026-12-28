//! Tailscale adapter.
//!
//! Wraps the local Tailscale CLI and LocalAPI: read-only `status` and `whois`,
//! `drive share`/`unshare`/`list`, and read-modify-write of the Funnel mounts
//! in ServeConfig.
