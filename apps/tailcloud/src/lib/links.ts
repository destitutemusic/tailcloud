import type { LinkEvent, LinkStatus, ShareLink } from "./bridge";

/** Live status from revoked/expiresAt and the current clock, so expiry
 *  transitions happen without another backend call. */
export function liveLinkStatus(link: ShareLink, nowSeconds: number): LinkStatus {
  if (link.revoked) return "revoked";
  if (link.expiresAt !== null && link.expiresAt <= nowSeconds) return "expired";
  return "active";
}

export function linkTargetLabel(link: ShareLink): string {
  if (link.targetKind === "folder" && !link.target.endsWith("/")) {
    return `${link.target}/`;
  }
  return link.target;
}

export function permissionLabel(kind: string): string {
  return kind === "drop" ? "Drop" : "Download";
}

export function statusLabel(status: LinkStatus): string {
  switch (status) {
    case "active":
      return "Active";
    case "expired":
      return "Expired";
    case "revoked":
      return "Revoked";
  }
}

export function statusBadgeClass(status: LinkStatus): string {
  switch (status) {
    case "active":
      return "badge ok";
    case "expired":
      return "badge";
    case "revoked":
      return "badge bad";
  }
}

function relativeSpan(seconds: number): string {
  const whole = Math.max(1, Math.floor(seconds));
  if (whole >= 86_400) {
    const days = Math.floor(whole / 86_400);
    return `${days} day${days === 1 ? "" : "s"}`;
  }
  if (whole >= 3600) {
    const hours = Math.floor(whole / 3600);
    return `${hours} hour${hours === 1 ? "" : "s"}`;
  }
  if (whole >= 60) {
    const minutes = Math.floor(whole / 60);
    return `${minutes} minute${minutes === 1 ? "" : "s"}`;
  }
  return `${whole} second${whole === 1 ? "" : "s"}`;
}

function formatExpiryEpoch(
  expiresAt: number | null,
  nowSeconds: number,
): string {
  if (expiresAt === null) return "Never";
  const remaining = expiresAt - nowSeconds;
  if (remaining <= 0) {
    return `Expired ${relativeSpan(-remaining)} ago`;
  }
  return `Expires in ${relativeSpan(remaining)}`;
}

export function formatLinkExpiry(
  link: ShareLink,
  nowSeconds = Math.floor(Date.now() / 1000),
): string {
  return formatExpiryEpoch(link.expiresAt, nowSeconds);
}

export function formatIsoLinkExpiry(
  expiresAt: string | null,
  nowSeconds = Math.floor(Date.now() / 1000),
): string {
  if (expiresAt === null) return "Never";
  const epoch = Math.floor(Date.parse(expiresAt) / 1000);
  if (Number.isNaN(epoch)) return expiresAt;
  return formatExpiryEpoch(epoch, nowSeconds);
}

export function linkTitle(link: ShareLink): string {
  const label = link.label?.trim();
  return label ? label : linkTargetLabel(link);
}

const MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

/** Same compact UTC timestamp style as the Host file table, e.g. `29 Dec, 03:33`. */
export function formatDisplayTime(epochSeconds: number): string {
  const date = new Date(epochSeconds * 1000);
  const day = String(date.getUTCDate()).padStart(2, "0");
  const month = MONTHS[date.getUTCMonth()];
  const hours = String(date.getUTCHours()).padStart(2, "0");
  const minutes = String(date.getUTCMinutes()).padStart(2, "0");
  return `${day} ${month}, ${hours}:${minutes}`;
}

export function formatActivityTime(lastActivityAt: number | null): string {
  if (lastActivityAt === null) return "No activity yet";
  return formatDisplayTime(lastActivityAt);
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return value >= 10
    ? `${Math.round(value)} ${units[index]}`
    : `${value.toFixed(1)} ${units[index]}`;
}

export function eventLabel(event: string): string {
  switch (event) {
    case "created":
      return "Created";
    case "password_set":
      return "Password set";
    case "expiry_changed":
      return "Expiry changed";
    case "revoked":
      return "Revoked";
    case "download":
      return "Download";
    case "upload":
      return "Upload";
    default:
      return event;
  }
}

export function completionLabel(completed: boolean | null): string {
  if (completed === true) return "Completed";
  if (completed === false) return "Not completed";
  return "—";
}

export function eventSourceLabel(event: LinkEvent): string {
  if (event.loginName) return event.loginName;
  if (event.recipientIp) return event.recipientIp;
  return "—";
}
