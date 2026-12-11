import { ArrowLeft } from "lucide-react";
import type { ReactNode } from "react";
import { Button } from "../../../components/ui";

export function StepHeader({ title, subtitle }: { title: string; subtitle?: ReactNode }) {
  return (
    <div className="mb-7">
      <h1 className="text-[26px] font-semibold leading-tight tracking-[-0.025em] text-fg">{title}</h1>
      {subtitle && <p className="mt-2 max-w-[58ch] text-[13.5px] leading-relaxed text-muted">{subtitle}</p>}
    </div>
  );
}

/** Back / skip / continue row at the bottom of a step. */
export function StepNav({
  onBack,
  onNext,
  nextLabel = "Continue",
  nextDisabled,
  nextLoading,
  onSkip,
  skipLabel,
}: {
  onBack?: () => void;
  onNext?: () => void;
  nextLabel?: string;
  nextDisabled?: boolean;
  nextLoading?: boolean;
  onSkip?: () => void;
  skipLabel?: string;
}) {
  return (
    <div className="mt-10 flex items-center gap-2">
      {onBack && (
        <Button variant="ghost" icon={<ArrowLeft size={14} />} onClick={onBack}>
          Back
        </Button>
      )}
      <div className="flex-1" />
      {onSkip && skipLabel && (
        <Button variant="ghost" onClick={onSkip}>
          {skipLabel}
        </Button>
      )}
      {onNext && (
        <Button variant="primary" size="lg" disabled={nextDisabled} loading={nextLoading} onClick={onNext}>
          {nextLabel}
        </Button>
      )}
    </div>
  );
}
