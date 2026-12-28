export const POLICY_SNIPPET = `{
  "nodeAttrs": [
    { "target": ["*"], "attr": ["drive:access"] },
    { "target": ["autogroup:admin"], "attr": ["drive:share", "drive:access"] }
  ],
  "grants": [
    {
      "src": ["autogroup:member"],
      "dst": ["autogroup:self"],
      "app": { "tailscale.com/cap/drive": [{ "shares": ["*"], "access": "rw" }] }
    }
  ]
}`;

export const TAILSCALE_DOWNLOAD_URL = "https://tailscale.com/download";
export const ADMIN_POLICY_URL = "https://login.tailscale.com/admin/acls/file";

export const ATTACH_ERROR_COPY =
  "Couldn't share that folder. Check Taildrive policy and try again.";
export const REMOVE_ERROR_COPY =
  "Couldn't remove the Taildrive share. Your folder is still shared.";
export const QUIT_KEEP_RUNNING_COPY = "Keep running in tray";
export const QUIT_ANYWAY_COPY = "Quit anyway";

export const PORT_BUSY_TITLE = "Port 47800 is in use";
export const PORT_BUSY_BODY =
  "TailCloud needs port 47800 on your Tailscale address so other Devices can find this Host. Another program is using it; TailCloud will not switch ports. Free the port and try again.";
export const PORT_BUSY_FOOT =
  'ACLs or a host firewall blocking 47800 show as "No hosts found" on Clients instead.';
