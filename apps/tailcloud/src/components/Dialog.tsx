import { useEffect, type ReactNode } from "react";

interface DialogProps {
  titleId: string;
  danger?: boolean;
  onEscape?: () => void;
  children: ReactNode;
}

export function Dialog({ titleId, danger = false, onEscape, children }: DialogProps) {
  useEffect(() => {
    if (!onEscape) {
      return;
    }
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onEscape();
      }
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [onEscape]);

  return (
    <div className="scrim">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        className={`dialog ${danger ? "danger" : ""}`}
      >
        {children}
      </div>
    </div>
  );
}
