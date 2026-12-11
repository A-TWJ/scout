import { useState } from "react";
import { cx } from "../ui";

/** The Scout mark: public/logo.png, with a vector fallback until the asset exists. */
export function Logo({ size = 22, className }: { size?: number; className?: string }) {
  const [failed, setFailed] = useState(false);
  if (!failed) {
    return (
      <img
        src="/logo.png"
        alt=""
        width={size}
        height={size}
        draggable={false}
        onError={() => setFailed(true)}
        className={cx("shrink-0 rounded-[6px]", className)}
      />
    );
  }
  return <LogoGlyph size={size} className={className} />;
}

/** Radar rings over a folded document corner, white on black. */
export function LogoGlyph({ size = 22, className }: { size?: number; className?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" className={cx("shrink-0", className)} aria-hidden>
      <rect width="24" height="24" rx="6" fill="#0a0a0a" />
      <g fill="none" stroke="#fff" strokeLinecap="round">
        <path d="M7.5 5.5h6.5l3.5 3.5v9.5h-10z" strokeWidth="1.4" strokeLinejoin="round" />
        <path d="M14 5.5V9h3.5" strokeWidth="1.4" strokeLinejoin="round" />
        <path d="M10 15.5a2.5 2.5 0 0 1 2.5-2.5" strokeWidth="1.3" />
        <path d="M10 15.5a5 5 0 0 1 5-5" strokeWidth="1.3" opacity="0.55" />
      </g>
      <circle cx="10" cy="15.5" r="1.1" fill="#fff" />
    </svg>
  );
}
