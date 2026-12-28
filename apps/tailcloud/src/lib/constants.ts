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
