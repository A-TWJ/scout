import { confirm } from "@tauri-apps/plugin-dialog";

/** Native confirmation for destructive actions. Falls back to window.confirm outside Tauri. */
export async function confirmDestructive(message: string, title = "Are you sure?", okLabel = "Delete"): Promise<boolean> {
  try {
    return await confirm(message, { title, kind: "warning", okLabel, cancelLabel: "Cancel" });
  } catch {
    return window.confirm(message);
  }
}
