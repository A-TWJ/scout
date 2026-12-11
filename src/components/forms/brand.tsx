// Brand marks: the app logo and the animated radar used for "working" states.
import { useState } from "react";
import { cx } from "../ui";

/** App logo (public/logo.png). Falls back to a drawn glyph when the image is missing. */
export function Logo({ size = 40, className }: { size?: number; className?: string }) {
  const [failed, setFailed] = useState(false);
  if (failed) {
    return (
      <span
        style={{ width: size, height: size, borderRadius: size * 0.22 }}
        className={cx("inline-flex items-center justify-center bg-black text-white dark:ring-1 dark:ring-white/10", className)}
      >
        <RadarGlyph size={size * 0.62} />
      </span>
    );
  }
  return (
    <img
      src="/logo.png"
      alt="Scout"
      width={size}
      height={size}
      draggable={false}
      onError={() => setFailed(true)}
      style={{ borderRadius: size * 0.22 }}
      className={cx("dark:ring-1 dark:ring-white/10", className)}
    />
  );
}

/** Static radar-plus-document glyph, drawn with currentColor. */
export function RadarGlyph({ size = 24, className }: { size?: number; className?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" className={className} aria-hidden>
      <circle cx="12" cy="12" r="10" stroke="currentColor" strokeWidth="1.6" opacity="0.45" />
      <circle cx="12" cy="12" r="5.5" stroke="currentColor" strokeWidth="1.6" opacity="0.7" />
      <path d="M12 12 L19 5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      <rect x="14.2" y="13.2" width="6" height="7.6" rx="1.1" fill="currentColor" />
    </svg>
  );
}

/**
 * Animated radar sweep. The one piece of ambient motion in these views: shown
 * while the AI drafts a topic or a source preview runs.
 */
export function RadarSweep({ size = 96, className }: { size?: number; className?: string }) {
  return (
    <div style={{ width: size, height: size }} className={cx("relative text-fg", className)} aria-hidden>
      <svg viewBox="0 0 100 100" className="absolute inset-0 h-full w-full">
        <circle cx="50" cy="50" r="48" fill="none" stroke="currentColor" strokeOpacity="0.14" />
        <circle cx="50" cy="50" r="32" fill="none" stroke="currentColor" strokeOpacity="0.14" />
        <circle cx="50" cy="50" r="16" fill="none" stroke="currentColor" strokeOpacity="0.14" />
        <line x1="2" y1="50" x2="98" y2="50" stroke="currentColor" strokeOpacity="0.08" />
        <line x1="50" y1="2" x2="50" y2="98" stroke="currentColor" strokeOpacity="0.08" />
        <circle cx="72" cy="34" r="2.4" fill="currentColor" className="motion-safe:animate-pulse" />
        <circle cx="30" cy="66" r="1.8" fill="currentColor" opacity="0.6" className="motion-safe:animate-pulse [animation-delay:600ms]" />
        <circle cx="62" cy="76" r="1.6" fill="currentColor" opacity="0.5" className="motion-safe:animate-pulse [animation-delay:1100ms]" />
      </svg>
      <div
        className="absolute inset-0 rounded-full motion-safe:animate-spin [animation-duration:2.6s]"
        style={{
          background: "conic-gradient(from 0deg, transparent 0deg, transparent 290deg, color-mix(in srgb, currentColor 28%, transparent) 360deg)",
        }}
      />
      <svg viewBox="0 0 100 100" className="absolute inset-0 h-full w-full motion-safe:animate-spin [animation-duration:2.6s]">
        <line x1="50" y1="50" x2="50" y2="2" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      </svg>
      <span className="absolute left-1/2 top-1/2 h-1.5 w-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-current" />
    </div>
  );
}
