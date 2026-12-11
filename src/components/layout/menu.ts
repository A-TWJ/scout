// Shared class names for Radix context menus, dropdown menus and popovers so all
// floating surfaces look identical.

export const menuContent =
  "z-50 min-w-[200px] overflow-hidden rounded-lg border border-border bg-elevated p-1 text-[13px] text-fg shadow-pop animate-scale-in focus:outline-none";

export const menuItem =
  "relative flex h-7 cursor-default select-none items-center gap-2 rounded-md px-2 text-fg outline-none " +
  "data-[highlighted]:bg-hover data-[disabled]:pointer-events-none data-[disabled]:opacity-40 [&>svg]:text-muted";

export const menuItemDanger = "text-bad data-[highlighted]:bg-bad/10 [&>svg]:text-bad";

export const menuSeparator = "my-1 h-px bg-border";

export const menuLabel = "px-2 pb-1 pt-1.5 text-[11px] font-medium text-faint";

export const menuShortcut = "ml-auto pl-4 font-mono text-[11px] text-faint";

export const popoverContent =
  "z-50 rounded-lg border border-border bg-elevated p-3 text-[13px] text-fg shadow-pop animate-scale-in focus:outline-none";
