import { Link } from "react-router"

import { cn } from "@/lib/utils"
import { num } from "@/lib/format"

export function Bars({ items, href, accent }: { items: Record<string, number>; href?: (k: string) => string; accent?: string }) {
  const max = Math.max(1, ...Object.values(items))
  return (
    <ul className="flex flex-col gap-1">
      {Object.entries(items).map(([k, n]) => {
        const row = (
          <>
            <span className="truncate text-left text-muted-foreground" title={k}>{k}</span>
            <span className="h-1.5 rounded-full bg-muted"><span className={cn("block h-full rounded-full", k === accent ? "bg-brand" : "bg-foreground/35")} style={{ width: `${(n / max) * 100}%` }} /></span>
            <span className="text-right font-mono text-xs tabular-nums">{num.format(n)}</span>
          </>
        )
        const cls = "grid h-7 w-full grid-cols-[minmax(0,9rem)_1fr_3rem] items-center gap-3 rounded-md px-1 text-sm"
        return (
          <li key={k}>
            {href ? <Link to={href(k)} className={cn(cls, "transition-colors hover:bg-accent")}>{row}</Link> : <div className={cls}>{row}</div>}
          </li>
        )
      })}
    </ul>
  )
}
