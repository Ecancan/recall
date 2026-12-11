import { Link, NavLink, useLocation, useSearchParams } from "react-router"

import { ScrollArea } from "@/components/ui/scroll-area"
import { ago, num } from "@/lib/format"
import type { Overview } from "@/lib/types"
import { cn } from "@/lib/utils"
import { NAV } from "./nav"

const row = "flex h-8 w-full items-center rounded-md px-2 text-left text-sm transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none"
const on = "bg-accent text-foreground ring-1 ring-border"

export function Sidebar({ ov }: { ov: Overview | null }) {
  const counts: Record<string, number | undefined> = { "/records": ov?.docs, "/queries": ov?.events_total }
  return (
    <aside className="sticky top-0 hidden h-svh w-64 shrink-0 flex-col border-r bg-sidebar lg:flex">
      <Link to="/" className="flex h-14 items-center gap-2.5 border-b px-5">
        <svg viewBox="0 0 16 16" className="size-4 text-brand" aria-hidden="true"><rect x="1.5" y="3" width="13" height="10" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.5" /><path d="M4.5 6.5h7M4.5 9.5h4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" /></svg>
        <span className="font-medium">Recall</span>
        <span className="ml-auto font-mono text-xs text-muted-foreground">central</span>
      </Link>
      <ScrollArea className="min-h-0 flex-1">
        <nav className="flex flex-col gap-6 p-3" aria-label="Main">
          <div className="flex flex-col gap-0.5">
            {NAV.map((n) => (
              <NavLink key={n.to} to={n.to} end={n.end} className={({ isActive }) => cn(row, isActive ? on : "text-muted-foreground")}>
                {n.label}
                {counts[n.to] != null && <span className="ml-auto font-mono text-xs tabular-nums">{num.format(counts[n.to]!)}</span>}
              </NavLink>
            ))}
          </div>
          {ov && <FilterList title="Kinds" param="kind" items={ov.by_kind} />}
          {ov && <FilterList title="Projects" param="project" items={ov.by_project} />}
        </nav>
      </ScrollArea>
      {ov && (
        <div className="flex flex-col gap-1 border-t px-5 py-4 font-mono text-xs text-muted-foreground">
          <span>recall.db · {ov.db_mb} MB</span>
          <span>last write {ago(ov.last_update)}</span>
        </div>
      )}
    </aside>
  )
}

// Filters are links into /records, so the active filter lives in the URL and survives reloads.
function FilterList({ title, param, items }: { title: string; param: "kind" | "project"; items: Record<string, number> }) {
  const { pathname } = useLocation()
  const [params] = useSearchParams()
  const current = pathname.startsWith("/records") ? params.get(param) : null
  const href = (k: string) => {
    const sp = new URLSearchParams(pathname.startsWith("/records") ? params : undefined)
    sp.delete("page")
    sp.delete("q")
    if (current === k) sp.delete(param)
    else sp.set(param, k)
    return `/records${sp.size ? `?${sp}` : ""}`
  }
  return (
    <div>
      <div className="mb-2 px-2 text-xs text-muted-foreground">{title}</div>
      <ul className="flex flex-col gap-0.5">
        {Object.entries(items).map(([k, n]) => (
          <li key={k}>
            <Link to={href(k)} aria-current={current === k ? "true" : undefined} title={k} className={cn(row, "gap-2.5", current === k ? on : "text-muted-foreground")}>
              <span className={cn("size-1.5 shrink-0 rounded-full", current === k ? "bg-brand" : "bg-foreground/25")} />
              <span className="truncate">{k}</span>
              <span className="ml-auto font-mono text-xs tabular-nums">{n}</span>
            </Link>
          </li>
        ))}
      </ul>
    </div>
  )
}
