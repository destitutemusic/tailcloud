//! Host discovery on the tailnet.
//!
//! Enumerates online Tailscale peers, probes `<MagicDNSName>:47800/tailcloud/v1/hello`,
//! keeps offline hosts with their last-seen time and pins a mobile client's
//! view of a host's node id.
