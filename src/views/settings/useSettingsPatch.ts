import { useCallback } from "react";
import { toast } from "sonner";
import { errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Settings } from "../../lib/types";

/** Saves a partial settings change, reporting failures with a toast. Resolves true on success. */
export function useSettingsPatch() {
  const updateSettings = useApp((s) => s.updateSettings);
  return useCallback(
    async (patch: Partial<Settings>): Promise<boolean> => {
      try {
        await updateSettings(patch);
        return true;
      } catch (e) {
        toast.error(`Couldn't save settings: ${errMsg(e)}`);
        return false;
      }
    },
    [updateSettings],
  );
}
