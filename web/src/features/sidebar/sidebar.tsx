import { ScrollArea } from "@/components/ui/scroll-area"
import { cn } from "@/lib/utils"
import { num, ago } from "@/lib/format"
import type { Overview, View } from "@/lib/types"

function NavItem({ active, label, count, onClick }: { active: boolean; label: string; count?: number; onClick: () => void }) {
  return (
    <button
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={cn(
        "flex h-8 w-full items-center rounded-md px-2 text-left text-sm transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none",
        active ? "bg-accent text-foreground ring-1 ring-border" : "text-muted-foreground",
      )}
    >
      {label}
      {count != null && <span className="ml-auto font-mono text-xs tabular-nums">{num.format(count)}</span>}
    </button>
  )
}

function FilterList({ title, items, value, onChange }: { title: string; items: Record<string, number>; value: string; onChange: (v: string) => void }) {
  return (
    <div>
      <div className="mb-2 px-2 text-xs text-muted-foreground">{title}</div>
      <ul className="flex flex-col gap-0.5">
        {Object.entries(items).map(([k, n]) => (
          <li key={k}>
            <button
              onClick={() => onChange(value === k ? "" : k)}
              aria-pressed={value === k}
              title={k}
              className={cn(
                "flex h-8 w-full items-center gap-2.5 rounded-md px-2 text-left text-sm transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none",
                value === k ? "bg-accent text-foreground ring-1 ring-border" : "text-muted-foreground",
              )}
            >
              <span className={cn("size-1.5 shrink-0 rounded-full", value === k ? "bg-brand" : "bg-foreground/25")} />
              <span className="truncate">{k}</span>
              <span className="ml-auto font-mono text-xs tabular-nums">{n}</span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  )
}

export function Sidebar({ view, ov, kind, project, onNavigate, onFilter }: {
  view: View
  ov: Overview | null
  kind: string
  project: string
  onNavigate: (v: View) => void
  onFilter: (k: "kind" | "project", v: string) => void
}) {
  return (
    <aside className="sticky top-0 hidden h-svh w-64 shrink-0 flex-col border-r bg-sidebar lg:flex">
      <div className="flex h-14 items-center gap-2.5 border-b px-5">
        <svg viewBox="0 0 16 16" className="size-4 text-brand" aria-hidden="true"><rect x="1.5" y="3" width="13" height="10" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.5" /><path d="M4.5 6.5h7M4.5 9.5h4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" /></svg>
        <span className="font-medium">Recall</span>
        <span className="ml-auto font-mono text-xs text-muted-foreground">central</span>
      </div>
      <ScrollArea className="min-h-0 flex-1">
        <nav className="flex flex-col gap-6 p-3">
          <div className="flex flex-col gap-0.5">
            <NavItem active={view === "overview"} label="Overview" onClick={() => onNavigate("overview")} />
            <NavItem active={view === "records"} label="Records" count={ov?.docs} onClick={() => onNavigate("records")} />
            <NavItem active={view === "queries"} label="Queries" count={ov?.events_total} onClick={() => onNavigate("queries")} />
          </div>
          {ov && <FilterList title="Kinds" items={ov.by_kind} value={kind} onChange={(v) => onFilter("kind", v)} />}
          {ov && <FilterList title="Projects" items={ov.by_project} value={project} onChange={(v) => onFilter("project", v)} />}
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
