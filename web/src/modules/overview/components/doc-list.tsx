import { Link } from "react-router"

import { Empty } from "@/components/shared"
import type { DocRef } from "@/lib/types"

export function DocList({ docs, right }: { docs: DocRef[]; right: (d: DocRef) => React.ReactNode }) {
  if (!docs.length) return <Empty>Nothing here yet</Empty>
  return (
    <ul className="-mx-2 flex flex-col">
      {docs.map((d) => (
        <li key={d.id}>
          <Link to={`/records/${encodeURIComponent(d.id)}`} className="flex w-full items-center gap-3 rounded-md px-2 py-2 text-left transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none">
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm">{d.title}</span>
              <span className="block truncate text-xs text-muted-foreground">{d.kind} · {d.project || "no project"}</span>
            </span>
            <span className="shrink-0 font-mono text-xs text-muted-foreground tabular-nums">{right(d)}</span>
          </Link>
        </li>
      ))}
    </ul>
  )
}
