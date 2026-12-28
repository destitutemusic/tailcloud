import type { LinkStatus, ShareLink } from "./bridge";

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

export function formatLinkExpiry(
  link: ShareLink,
  nowSeconds = Math.floor(Date.now() / 1000),
): string {
  if (link.expiresAt === null) return "Never";
  const remaining = link.expiresAt - nowSeconds;
  if (remaining <= 0) {
    return `Expired ${relativeSpan(-remaining)} ago`;
  }
  return `Expires in ${relativeSpan(remaining)}`;
}

export function linkTitle(link: ShareLink): string {
  const label = link.label?.trim();
  return label ? label : linkTargetLabel(link);
}
