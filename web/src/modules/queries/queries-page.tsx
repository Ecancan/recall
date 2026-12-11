import { useCallback, useMemo } from "react"
import { Link } from "react-router"

import { Card, CardAction, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { Pager } from "@/components/pager"
import { Empty } from "@/components/shared"
import { useOverview } from "@/app/use-overview"
import { ago, dateFmt, num, pct } from "@/lib/format"
import type { Overview, Query } from "@/lib/types"
import { useSearchState } from "@/lib/use-search-state"
import { cn } from "@/lib/utils"

const PAGE = 50
const ALL = "all"

export function QueriesPage() {
  const { ov, error } = useOverview()
  if (error) return <p className="py-12 text-center text-sm text-destructive">{error}</p>
  return ov ? <RequestLog ov={ov} /> : <Empty>Loading…</Empty>
}

function RequestLog({ ov }: { ov: Overview }) {
  const { params, update, page, setPage } = useSearchState()
  const kind = params.get("kind") ?? ALL
  const client = params.get("client") ?? ALL
  const match = useCallback((e: Query) => (kind === ALL || e.kind === kind) && (client === ALL || (e.tool || "-") === client), [kind, client])

  // shortcut: overview carries the newest 300 requests; add a paged /api/events if the full log is needed
  const rows = useMemo(() => {
    const out: (Query & { n: number; first: number })[] = []
    for (const e of ov.recent_queries) {
      if (!match(e)) continue
      const last = out[out.length - 1] // fold back-to-back repeats (e.g. a dashboard reloading the same search)
      if (last && last.q === e.q && last.tool === e.tool && last.kind === e.kind && last.hits === e.hits) {
        last.n++
        last.first = e.ts
        last.cached = last.cached && e.cached
      } else out.push({ ...e, n: 1, first: e.ts })
    }
    return out
  }, [ov.recent_queries, match])
  const total = rows.reduce((a, e) => a + e.n, 0)
  const hitless = rows.filter((e) => !e.hits).reduce((a, e) => a + e.n, 0)
  const cached = ov.recent_queries.filter((e) => e.cached && match(e)).length

  return (
    <Card className="gap-0 py-0">
      <CardHeader className="border-b py-4">
        <CardTitle className="text-base">Request log</CardTitle>
        <CardDescription>
          {num.format(total)} of the last {num.format(ov.recent_queries.length)} requests · repeats folded into {num.format(rows.length)} rows · {pct(cached, total)}% cached · {hitless} with no hits
        </CardDescription>
        <CardAction className="flex flex-wrap justify-end gap-2">
          <Tabs value={kind} onValueChange={(v) => update({ kind: v === ALL ? null : String(v) })}>
            <TabsList>{[ALL, "search", "context"].map((k) => <TabsTrigger key={k} value={k} className="px-2.5 text-xs capitalize">{k}</TabsTrigger>)}</TabsList>
          </Tabs>
          <Tabs value={client} onValueChange={(v) => update({ client: v === ALL ? null : String(v) })}>
            <TabsList>{[ALL, ...Object.keys(ov.events_by_tool)].map((k) => <TabsTrigger key={k} value={k} className="px-2.5 text-xs">{k === ALL ? "All clients" : k}</TabsTrigger>)}</TabsList>
          </Tabs>
        </CardAction>
      </CardHeader>
      {rows.length === 0 ? <Empty>No requests match these filters</Empty> : (
        <>
          <Table className="table-fixed">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead className="w-[15%] pl-4">When</TableHead>
                <TableHead className="w-[9%]">Client</TableHead>
                <TableHead className="w-[10%]">Type</TableHead>
                <TableHead>Query</TableHead>
                <TableHead className="w-[7%] text-right">Hits</TableHead>
                <TableHead className="hidden w-[17%] text-right md:table-cell">Tokens out / full</TableHead>
                <TableHead className="w-[10%] pr-4 text-right">Time</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.slice(page * PAGE, (page + 1) * PAGE).map((e, i) => (
                <TableRow key={`${e.ts}-${i}`}>
                  <TableCell className="pl-4 font-mono text-xs text-muted-foreground" title={e.n > 1 ? `${dateFmt.format(e.first * 1000)} – ${dateFmt.format(e.ts * 1000)}` : dateFmt.format(e.ts * 1000)}>{ago(e.ts)}</TableCell>
                  <TableCell className="text-muted-foreground">{e.tool || "—"}</TableCell>
                  <TableCell className="text-muted-foreground">
                    <span className="flex items-center gap-1.5"><span className={cn("size-1.5 rounded-full", e.kind === "context" ? "bg-brand" : "bg-foreground/30")} />{e.kind}</span>
                  </TableCell>
                  <TableCell>
                    <span className="flex min-w-0 items-center gap-2">
                      <Link to={`/records?${new URLSearchParams({ q: e.q })}`} className="truncate text-left hover:underline" title={e.q}>{e.q}</Link>
                      {e.n > 1 && <span className="shrink-0 rounded bg-muted px-1.5 font-mono text-[11px] leading-5 text-muted-foreground tabular-nums">×{e.n}</span>}
                    </span>
                  </TableCell>
                  <TableCell className={cn("text-right font-mono text-xs tabular-nums", !e.hits && "text-destructive")}>{e.hits}</TableCell>
                  <TableCell className="hidden text-right font-mono text-xs text-muted-foreground tabular-nums md:table-cell">{e.full_tokens ? `${num.format(e.out_tokens)} / ${num.format(e.full_tokens)}` : "—"}</TableCell>
                  <TableCell className="pr-4 text-right font-mono text-xs text-muted-foreground tabular-nums">{e.cached ? "cache" : `${e.ms.toFixed(1)} ms`}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          <Pager page={page} size={PAGE} total={rows.length} onPage={setPage} />
        </>
      )}
    </Card>
  )
}
