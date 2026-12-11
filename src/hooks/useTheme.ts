import { useEffect, useState } from "react";
import { applyTheme, useApp } from "../lib/store";

const query = () => window.matchMedia("(prefers-color-scheme: dark)");

/** Applies Settings.theme to <html>, follows the OS live in "system" mode, and returns the resolved theme. */
export function useTheme(): "light" | "dark" {
  const theme = useApp((s) => s.settings?.theme ?? "system");
  const [osDark, setOsDark] = useState(() => query().matches);

  useEffect(() => {
    const mq = query();
    const onChange = (e: MediaQueryListEvent) => setOsDark(e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    applyTheme(theme);
  }, [theme, osDark]);

  return theme === "dark" || (theme === "system" && osDark) ? "dark" : "light";
}

/** The theme currently shown, read from <html>. */
export function isDarkNow(): boolean {
  return document.documentElement.classList.contains("dark");
}
