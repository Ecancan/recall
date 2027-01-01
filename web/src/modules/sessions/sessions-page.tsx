import { useMemo } from "react"
import { Link } from "react-router"

import { Badge } from "@/components/ui/badge"
import { Card, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Skeleton } from "@/components/ui/skeleton"
import { Empty } from "@/components/shared"
import { useJSON } from "@/lib/api"
import { ago, dateFmt } from "@/lib/format"
import type { SessionNote } from "@/lib/types"
import { useSearchState } from "@/lib/use-search-state"
import { cn } from "@/lib/utils"

type Session = { key: string; tool: string; id: string; project: string; notes: SessionNote[]; last: number }

// source is "session:<tool>:<id>"; the id may itself contain colons
const parse = (source: string) => {
  const [, tool = "", ...rest] = source.split(":")
  return { tool, id: rest.join(":") }
}

export function SessionsPage() {
  const { params, update } = useSearchState()
  const selected = params.get("s")
  const project = params.get("project") ?? ""
  const { data, error } = useJSON<SessionNote[]>("/api/sessions")

  const sessions = useMemo(() => {
    const by = new Map<string, Session>()
    for (const n of data ?? []) {
      const { tool, id } = parse(n.source)
      const s = by.get(n.source) ?? { key: n.source, tool, id, project: n.project, notes: [], last: 0 }
      s.notes.push(n)
      s.last = Math.max(s.last, n.updated)
      by.set(n.source, s)
    }
    return [...by.values()].sort((a, b) => b.last - a.last)
  }, [data])
  const projects = useMemo(() => [...new Set(sessions.map((s) => s.project).filter(Boolean))].sort(), [sessions])
  const shown = sessions.filter((s) => !project || s.project === project)
  const current = shown.find((s) => s.key === selected) ?? shown[0]

  return (
    <div className="grid gap-4 lg:grid-cols-[20rem_1fr]">
      <Card className="gap-0 py-0">
        <CardHeader className="border-b py-4">
          <CardTitle className="text-base">Sessions</CardTitle>
          <CardDescription>Notes the agents saved, grouped by chat session</CardDescription>
          {projects.length > 0 && (
            <div className="flex flex-wrap gap-1.5 pt-2">
              {["", ...projects].map((p) => (
                <button key={p || "all"} onClick={() => update({ project: p || null, s: null })} className={cn("h-6 rounded-md px-2 text-xs transition-colors hover:bg-accent", project === p ? "bg-accent ring-1 ring-border" : "bg-muted text-muted-foreground")}>
                  {p || "all"}
                </button>
              ))}
            </div>
          )}
        </CardHeader>
        {error && <p className="p-4 text-sm text-destructive">{error}</p>}
        {!data && !error && <div className="flex flex-col gap-2 p-4">{Array.from({ length: 5 }, (_, i) => <Skeleton key={i} className="h-14" />)}</div>}
        {data && shown.length === 0 && <div className="py-10"><Empty>No session notes yet. Hooks save them when an agent ends a turn with a Recall: line</Empty></div>}
        <div className="flex flex-col">
          {shown.map((s) => (
            <button key={s.key} onClick={() => update({ s: s.key })} className={cn("flex flex-col gap-1 border-b px-4 py-3 text-left transition-colors last:border-b-0 hover:bg-accent", current?.key === s.key && "bg-accent")}>
              <span className="flex items-center gap-2 text-sm">
                <span className="font-medium">{s.project || "no project"}</span>
                <Badge variant="secondary">{s.tool}</Badge>
                <span className="ml-auto font-mono text-xs tabular-nums text-muted-foreground">{s.notes.length}</span>
              </span>
              <span className="truncate font-mono text-xs text-muted-foreground">{s.id}</span>
              <span className="text-xs text-muted-foreground">{ago(s.last)}</span>
            </button>
          ))}
        </div>
      </Card>

      <Card className="gap-0 py-0">
        {current ? (
          <>
            <CardHeader className="border-b py-4">
              <CardTitle className="text-base">{current.project || "no project"} · {current.tool}</CardTitle>
              <CardDescription className="font-mono text-xs">{current.id}</CardDescription>
            </CardHeader>
            <ol className="flex flex-col gap-4 p-4">
              {current.notes.map((n) => (
                <li key={n.id} className="flex flex-col gap-1.5">
                  <div className="flex items-center gap-2 text-xs text-muted-foreground">
                    <Badge variant="outline">{n.kind}</Badge>
                    <time dateTime={new Date(n.created * 1000).toISOString()}>{dateFmt.format(n.created * 1000)}</time>
                    <Link to={`/records/${encodeURIComponent(n.id)}`} className="ml-auto font-mono hover:underline">{n.id}</Link>
                  </div>
                  <p className="max-w-prose whitespace-pre-wrap rounded-lg rounded-tl-none bg-muted px-3 py-2 text-sm">{n.text}</p>
                </li>
              ))}
            </ol>
          </>
        ) : (
          <div className="py-16"><Empty>Select a session</Empty></div>
        )}
      </Card>
    </div>
  )
}
