import { useRef, type PointerEvent as RPointerEvent } from "react";

/**
 * A 1px vertical divider with a wider invisible grab area. Reports the new width
 * (start width + horizontal drag distance) while dragging. Double-click resets.
 */
export function Splitter({
  width,
  onResize,
  onReset,
  label,
}: {
  width: number;
  onResize: (w: number) => void;
  onReset?: () => void;
  label: string;
}) {
  const start = useRef<{ x: number; w: number } | null>(null);

  const onPointerDown = (e: RPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    start.current = { x: e.clientX, w: width };
    document.body.style.cursor = "col-resize";
  };
  const onPointerMove = (e: RPointerEvent<HTMLDivElement>) => {
    if (!start.current) return;
    onResize(start.current.w + e.clientX - start.current.x);
  };
  const end = () => {
    start.current = null;
    document.body.style.cursor = "";
  };

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      tabIndex={-1}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={end}
      onPointerCancel={end}
      onDoubleClick={onReset}
      className="relative z-10 w-px shrink-0 cursor-col-resize bg-border transition-colors delay-75 hover:bg-fg/30 active:bg-fg/50"
    >
      <div className="absolute inset-y-0 -left-[3px] -right-[3px]" />
    </div>
  );
}
