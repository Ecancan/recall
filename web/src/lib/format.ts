const num = new Intl.NumberFormat("en-US")
const compact = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 })
const rtf = new Intl.RelativeTimeFormat("en", { numeric: "auto" })
export const dateFmt = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" })

export const pct = (a: number, b: number) => (b ? Math.round((a / b) * 100) : 0)
export { num, compact }

export function ago(ts?: number | null) {
  if (!ts) return "never"
  const s = ts - Date.now() / 1000
  const steps: [number, Intl.RelativeTimeFormatUnit][] = [[60, "second"], [3600, "minute"], [86400, "hour"], [604800, "day"], [2629800, "week"], [Infinity, "month"]]
  const div = [1, 60, 3600, 86400, 604800, 2629800]
  const i = steps.findIndex(([lim]) => Math.abs(s) < lim)
  return rtf.format(Math.round(s / div[i]), steps[i][1])
}

export const shortId = (id: string) => (id.startsWith("file:") ? id.split("/").pop() ?? id : id)
export const writer = (d: { kind: string; tool?: string; source?: string }) => (d.kind === "file" ? "vault" : d.tool || d.source || "—")
