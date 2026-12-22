import { FileUp } from "lucide-react";

/** Full-window hint shown only while a PDF is dragged over Scout. */
export function DropOverlay() {
  return (
    <div className="pointer-events-none fixed inset-0 z-[60] flex items-center justify-center bg-black/40 p-6 backdrop-blur-[2px] animate-fade-in">
      <div className="flex flex-col items-center rounded-xl border-2 border-dashed border-accent bg-elevated px-10 py-8 text-center shadow-pop">
        <FileUp size={28} className="text-accent" />
        <div className="mt-3 text-[15px] font-semibold text-fg">Drop a PDF to look it up</div>
        <div className="mt-1 text-[12.5px] text-muted">Scout reads it and finds the paper online.</div>
      </div>
    </div>
  );
}
