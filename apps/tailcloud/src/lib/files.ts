export function formatLastSeen(
  lastSeen: number | null,
  nowSeconds = Math.floor(Date.now() / 1000),
): string {
  if (lastSeen === null) return "unknown";
  const diff = Math.max(0, nowSeconds - lastSeen);
  if (diff < 60) return "just now";
  if (diff < 3600) {
    const minutes = Math.floor(diff / 60);
    return `${minutes} minute${minutes === 1 ? "" : "s"} ago`;
  }
  if (diff < 86_400) {
    const hours = Math.floor(diff / 3600);
    return `${hours} hour${hours === 1 ? "" : "s"} ago`;
  }
  const days = Math.floor(diff / 86_400);
  return `${days} day${days === 1 ? "" : "s"} ago`;
}

export function formatFileSize(bytes: number | null): string {
  if (bytes === null) return "—";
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

/** Human label derived from a Taildrive share name (Taildrive exposes share
 * names, not the Host's local folder display name). */
export function humanShareLabel(share: string): string {
  const trimmed = share.trim();
  if (!trimmed) return share;
  return trimmed.charAt(0).toUpperCase() + trimmed.slice(1);
}

/** Returns an error message for an unsafe or empty name, else null. */
export function validateEntryName(name: string): string | null {
  const trimmed = name.trim();
  if (!trimmed) return "Enter a name.";
  if (
    trimmed === "." ||
    trimmed === ".." ||
    trimmed.includes("/") ||
    trimmed.includes("\\") ||
    trimmed.includes("\0")
  ) {
    return "Names can't contain / or \\ and can't be . or ..";
  }
  return null;
}
