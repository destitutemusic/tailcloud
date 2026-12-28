import type { ReactNode } from "react";

interface OnboardingLayoutProps {
  step: number;
  totalSteps?: number;
  eyebrow: string;
  children: ReactNode;
}

export function OnboardingLayout({
  step,
  totalSteps = 4,
  eyebrow,
  children,
}: OnboardingLayoutProps) {
  return (
    <main className="onboard-screen">
      <div className="onboard">
        <div className="eyebrow">{eyebrow}</div>
        <div className="steps" aria-hidden="true">
          {Array.from({ length: totalSteps }, (_, index) => {
            const number = index + 1;
            const className =
              number < step ? "done" : number === step ? "now" : "";
            return <i key={number} className={className} />;
          })}
        </div>
        {children}
      </div>
    </main>
  );
}
