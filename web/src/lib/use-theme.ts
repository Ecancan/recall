import { useEffect, useState } from "react"

export type Theme = "light" | "dark" | "system"
const KEY = "recall-theme"
const media = window.matchMedia("(prefers-color-scheme: dark)")

// index.html applies the stored theme before first paint; this keeps it in sync afterwards.
export function useTheme() {
  const [theme, setTheme] = useState<Theme>(() => (localStorage.getItem(KEY) as Theme | null) ?? "system")
  useEffect(() => {
    const apply = () => document.documentElement.classList.toggle("dark", theme === "dark" || (theme === "system" && media.matches))
    apply()
    if (theme === "system") localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, theme)
    if (theme !== "system") return
    media.addEventListener("change", apply)
    return () => media.removeEventListener("change", apply)
  }, [theme])
  return { theme, setTheme }
}
