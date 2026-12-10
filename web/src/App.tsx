import { useEffect, useMemo, useRef, useState } from "react"
import { Bar, BarChart, CartesianGrid, XAxis, YAxis } from "recharts"
import { ArrowDown, ArrowUp, ChevronLeft, ChevronRight, Search, X } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { ChartContainer, ChartTooltip, ChartTooltipContent, type ChartConfig } from "@/components/ui/chart"
import { Input } from "@/components/ui/input"
import { ScrollArea } from "@/components/ui/scroll-area"
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet"
import { Skeleton } from "@/components/ui/skeleton"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { cn } from "@/lib/utils"

type Day = { day: string; searches: number; contexts: number; delivered: number; full_tokens: number }
type Query = { ts: number; tool: string; kind: string; q: string; hits: number; out_tokens: number; full_tokens: number; cached: number; ms: number }
type DocRef = { id: string; title: string; kind: string; project: string; tool?: string; tokens?: number; updated?: number; uses?: number; last_used?: number | null }
type Overview = {
  docs: number; chunks: number; db_mb: number; searches: number; search_cache_hits: number; search_avg_ms: number
  contexts: number; tokens_delivered: number; tokens_if_full_notes: number; tokens_saved: number; saved_percent: number
  never_used: number; used_once_plus: number; tokens_total: number; last_update: number | null; added_7d: number
  vocab: number; events_total: number; first_event: number | null
  by_kind: Record<string, number>; by_project: Record<string, number>; by_tool: Record<string, number>; events_by_tool: Record<string, number>
  days: Day[]; recent_queries: Query[]; top_used: DocRef[]; recent_docs: DocRef[]; largest: DocRef[]
  top_queries: { q: string; n: number; hits: number; last: number; tools: string }[]
  zero_hit: { q: string; n: number; last: number }[]
}
type Doc = {
  id: string; title: string; source: string; kind: string; project: string; tags: string; tool: string
  tokens: number; size: number; created: number; updated: number; uses: number; last_used: number | null
  snippet?: string; score?: number; coverage?: number; head?: string
}
type FullDoc = Doc & { text: string; status: string; lang: string; replaces: string | null; chunks: { n: number; head: string; chars: number }[] }
type View = "overview" | "records" | "queries"

const num = new Intl.NumberFormat("en-US")
const compact = new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 })
const rtf = new Intl.RelativeTimeFormat("en", { numeric: "auto" })
const dateFmt = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" })
const pct = (a: number, b: number) => (b ? Math.round((a / b) * 100) : 0)

function ago(ts?: number | null) {
  if (!ts) return "never"
  const s = ts - Date.now() / 1000
  const steps: [number, Intl.RelativeTimeFormatUnit][] = [[60, "second"], [3600, "minute"], [86400, "hour"], [604800, "day"], [2629800, "week"], [Infinity, "month"]]
  const div = [1, 60, 3600, 86400, 604800, 2629800]
  const i = steps.findIndex(([lim]) => Math.abs(s) < lim)
  return rtf.format(Math.round(s / div[i]), steps[i][1])
}

function useJSON<T>(url: string | null) {
  const [data, setData] = useState<T | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (!url) return setData(null)
    const ctl = new AbortController()
    setError(null)
    fetch(url, { signal: ctl.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status} ${r.statusText}`))))
      .then(setData)
      .catch((e) => e.name !== "AbortError" && setError(String(e.message ?? e)))
    return () => ctl.abort()
  }, [url])
  return { data, error }
}

const shortId = (id: string) => (id.startsWith("file:") ? id.split("/").pop() ?? id : id)
const writer = (d: { kind: string; tool?: string; source?: string }) => (d.kind === "file" ? "vault" : d.tool || d.source || "—")

function Keycap({ children }: { children: React.ReactNode }) {
  return <kbd className="rounded border border-border bg-muted px-1.5 font-mono text-[11px] leading-5 text-muted-foreground">{children}</kbd>
}

function Meta({ label, children, mono }: { label: string; children: React.ReactNode; mono?: boolean }) {
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className={cn("text-sm break-words", mono && "font-mono text-xs tabular-nums")}>{children || "—"}</dd>
    </div>
  )
}

function Empty({ children }: { children: React.ReactNode }) {
  return <p className="py-6 text-center text-sm text-muted-foreground">{children}</p>
}

/* ---------- sidebar ---------- */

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

/* ---------- overview ---------- */

function Stat({ label, value, note }: { label: string; value: string; note: React.ReactNode }) {
  return (
    <Card size="sm" className="gap-1 px-4">
      <div className="text-sm text-muted-foreground">{label}</div>
      <div className="font-mono text-2xl font-medium tracking-tight tabular-nums">{value}</div>
      <div className="text-xs text-muted-foreground">{note}</div>
    </Card>
  )
}

const chartConfig = {
  searches: { label: "Searches", color: "var(--chart-3)" },
  contexts: { label: "Context deliveries", color: "var(--chart-1)" },
} satisfies ChartConfig

function ActivityCard({ days }: { days: Day[] }) {
  const [range, setRange] = useState("14")
  const series = useMemo(() => {
    const n = Number(range)
    const byDay = new Map(days.map((d) => [d.day, d]))
    return Array.from({ length: n }, (_, i) => {
      const d = new Date(Date.now() - (n - 1 - i) * 86400000)
      const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`
      const row = byDay.get(key)
      return { label: d.toLocaleDateString("en-GB", { day: "numeric", month: "short" }), searches: row?.searches ?? 0, contexts: row?.contexts ?? 0 }
    })
  }, [days, range])
  const total = series.reduce((a, d) => a + d.searches + d.contexts, 0)
  const active = series.filter((d) => d.searches + d.contexts > 0).length
  return (
    <Card>
      <CardHeader>
        <CardTitle>Activity</CardTitle>
        <CardDescription>
          <span className="font-mono tabular-nums">{num.format(total)}</span> requests on {active} of {range} days
        </CardDescription>
        <CardAction>
          <Tabs value={range} onValueChange={(v) => setRange(String(v))}>
            <TabsList>
              {["7", "14", "30", "90"].map((r) => <TabsTrigger key={r} value={r} className="px-2.5 font-mono text-xs">{r}d</TabsTrigger>)}
            </TabsList>
          </Tabs>
        </CardAction>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        <ChartContainer config={chartConfig} className="aspect-auto h-64 w-full">
          <BarChart data={series} margin={{ left: 0, right: 4, top: 8 }} barCategoryGap="22%">
            <CartesianGrid vertical={false} strokeDasharray="2 4" />
            <XAxis dataKey="label" tickLine={false} axisLine={false} tickMargin={8} minTickGap={24} className="font-mono" />
            <YAxis width={32} tickLine={false} axisLine={false} allowDecimals={false} className="font-mono" />
            <ChartTooltip cursor={{ fill: "var(--muted)", opacity: 0.6 }} content={<ChartTooltipContent indicator="dot" />} />
            <Bar dataKey="searches" stackId="a" fill="var(--color-searches)" radius={[0, 0, 2, 2]} />
            <Bar dataKey="contexts" stackId="a" fill="var(--color-contexts)" radius={[2, 2, 0, 0]} />
          </BarChart>
        </ChartContainer>
        <div className="flex gap-4 text-xs text-muted-foreground">
          <span className="flex items-center gap-1.5"><span className="size-2 rounded-sm bg-chart-3" />Searches</span>
          <span className="flex items-center gap-1.5"><span className="size-2 rounded-sm bg-chart-1" />Context deliveries</span>
        </div>
      </CardContent>
    </Card>
  )
}

function Bars({ items, onPick, accent }: { items: Record<string, number>; onPick?: (k: string) => void; accent?: string }) {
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
            {onPick ? <button onClick={() => onPick(k)} className={cn(cls, "transition-colors hover:bg-accent")}>{row}</button> : <div className={cls}>{row}</div>}
          </li>
        )
      })}
    </ul>
  )
}

function BudgetCard({ ov }: { ov: Overview }) {
  const share = ov.tokens_if_full_notes ? (ov.tokens_delivered / ov.tokens_if_full_notes) * 100 : 0
  return (
    <Card>
      <CardHeader>
        <CardTitle>Context budget</CardTitle>
        <CardDescription>What agents received vs. the full notes behind it</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-6">
        <div className="flex flex-col gap-3">
          <div className="flex items-baseline gap-2">
            <span className="font-mono text-3xl font-medium tracking-tight tabular-nums">{ov.saved_percent}%</span>
            <span className="text-sm text-muted-foreground">fewer tokens than full notes</span>
          </div>
          <div className="flex h-2 overflow-hidden rounded-full bg-muted" role="img" aria-label={`${share.toFixed(1)}% of full-note tokens delivered`}>
            <span className="bg-brand" style={{ width: `${Math.max(share, share > 0 ? 1 : 0)}%` }} />
          </div>
          <dl className="grid grid-cols-2 gap-4">
            <Meta label="Delivered" mono>{num.format(ov.tokens_delivered)} tokens</Meta>
            <Meta label="Full notes" mono>{num.format(ov.tokens_if_full_notes)} tokens</Meta>
            <Meta label="Deliveries" mono>{num.format(ov.contexts)}</Meta>
            <Meta label="Avg per delivery" mono>{ov.contexts ? num.format(Math.round(ov.tokens_delivered / ov.contexts)) : 0} tokens</Meta>
          </dl>
        </div>
        <div>
          <h3 className="mb-2 text-xs text-muted-foreground">Requests by client</h3>
          <Bars items={ov.events_by_tool} />
        </div>
      </CardContent>
    </Card>
  )
}

function DocList({ docs, onOpen, right }: { docs: DocRef[]; onOpen: (id: string) => void; right: (d: DocRef) => React.ReactNode }) {
  if (!docs.length) return <Empty>Nothing here yet</Empty>
  return (
    <ul className="-mx-2 flex flex-col">
      {docs.map((d) => (
        <li key={d.id}>
          <button onClick={() => onOpen(d.id)} className="flex w-full items-center gap-3 rounded-md px-2 py-2 text-left transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none">
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm">{d.title}</span>
              <span className="block truncate text-xs text-muted-foreground">{d.kind} · {d.project || "no project"}</span>
            </span>
            <span className="shrink-0 font-mono text-xs text-muted-foreground tabular-nums">{right(d)}</span>
          </button>
        </li>
      ))}
    </ul>
  )
}

function OverviewView({ ov, onOpen, onSearch, onFilter }: { ov: Overview; onOpen: (id: string) => void; onSearch: (q: string) => void; onFilter: (k: "kind" | "project", v: string) => void }) {
  const cacheRate = pct(ov.search_cache_hits, ov.searches)
  const kinds = Object.entries(ov.by_kind)
  const kindTone = ["bg-foreground/70", "bg-foreground/50", "bg-foreground/35", "bg-foreground/25", "bg-foreground/18", "bg-foreground/12"]
  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-2 gap-4 xl:grid-cols-4">
        <Stat label="Records" value={num.format(ov.docs)} note={`${num.format(ov.added_7d)} added in 7 days · ${num.format(ov.chunks)} chunks`} />
        <Stat label="Tokens saved" value={num.format(ov.tokens_saved)} note={`across ${num.format(ov.contexts)} context deliveries`} />
        <Stat label="Searches" value={num.format(ov.searches)} note={`${cacheRate}% served from cache · ${ov.search_avg_ms} ms avg`} />
        <Stat label="Never retrieved" value={`${pct(ov.never_used, ov.docs)}%`} note={`${num.format(ov.never_used)} of ${num.format(ov.docs)} records`} />
      </div>

      <div className="grid gap-4 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <ActivityCard days={ov.days} />
        <BudgetCard ov={ov} />
      </div>

      <div className="grid gap-4 lg:grid-cols-3">
        {ov.used_once_plus ? (
          <Card size="sm">
            <CardHeader><CardTitle>Most retrieved</CardTitle><CardDescription>Records agents pulled most often</CardDescription></CardHeader>
            <CardContent><DocList docs={ov.top_used.filter((d) => d.uses)} onOpen={onOpen} right={(d) => `${d.uses}×`} /></CardContent>
          </Card>
        ) : (
          <Card size="sm">
            <CardHeader><CardTitle>Largest records</CardTitle><CardDescription>No record retrieved yet, so these weigh most on the index</CardDescription></CardHeader>
            <CardContent><DocList docs={ov.largest} onOpen={onOpen} right={(d) => `${compact.format(d.tokens ?? 0)} tok`} /></CardContent>
          </Card>
        )}
        <Card size="sm">
          <CardHeader><CardTitle>Recently written</CardTitle><CardDescription>Latest records from any client</CardDescription></CardHeader>
          <CardContent><DocList docs={ov.recent_docs} onOpen={onOpen} right={(d) => ago(d.updated)} /></CardContent>
        </Card>
        <Card size="sm">
          <CardHeader><CardTitle>Frequent queries</CardTitle><CardDescription>Repeated searches, with average hits</CardDescription></CardHeader>
          <CardContent>
            {ov.top_queries.length ? (
              <ul className="-mx-2 flex flex-col">
                {ov.top_queries.map((t) => (
                  <li key={t.q}>
                    <button onClick={() => onSearch(t.q)} className="flex w-full items-center gap-3 rounded-md px-2 py-2 text-left transition-colors hover:bg-accent">
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-sm">{t.q}</span>
                        <span className="block truncate text-xs text-muted-foreground">{t.tools} · {t.hits} hits avg · {ago(t.last)}</span>
                      </span>
                      <span className="shrink-0 font-mono text-xs text-muted-foreground tabular-nums">{t.n}×</span>
                    </button>
                  </li>
                ))}
              </ul>
            ) : <Empty>No queries yet</Empty>}
          </CardContent>
        </Card>
      </div>

      <div className="grid gap-4 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <Card size="sm">
          <CardHeader><CardTitle>Composition</CardTitle><CardDescription>{num.format(ov.docs)} records · {compact.format(ov.tokens_total)} tokens stored</CardDescription></CardHeader>
          <CardContent className="grid gap-6 md:grid-cols-2">
            <div className="flex flex-col gap-3">
              <h3 className="text-xs text-muted-foreground">By kind</h3>
              <div className="flex h-2 gap-px overflow-hidden rounded-full" role="img" aria-label="Records by kind">
                {kinds.map(([k, n], i) => <span key={k} className={kindTone[Math.min(i, kindTone.length - 1)]} style={{ width: `${(n / ov.docs) * 100}%` }} title={`${k}: ${n}`} />)}
              </div>
              <ul className="grid grid-cols-2 gap-x-4 gap-y-1">
                {kinds.map(([k, n], i) => (
                  <li key={k}>
                    <button onClick={() => onFilter("kind", k)} className="flex h-7 w-full items-center gap-2 rounded-md px-1 text-sm transition-colors hover:bg-accent">
                      <span className={cn("size-2 shrink-0 rounded-sm", kindTone[Math.min(i, kindTone.length - 1)])} />
                      <span className="truncate text-muted-foreground">{k}</span>
                      <span className="ml-auto font-mono text-xs tabular-nums">{n}</span>
                    </button>
                  </li>
                ))}
              </ul>
              <h3 className="mt-2 text-xs text-muted-foreground">Written by</h3>
              <Bars items={Object.fromEntries(Object.entries(ov.by_tool).map(([k, n]) => [k === "-" ? "vault index" : k, n]))} />
            </div>
            <div className="flex flex-col gap-3">
              <h3 className="text-xs text-muted-foreground">By project</h3>
              <Bars items={ov.by_project} onPick={(k) => onFilter("project", k)} />
            </div>
          </CardContent>
        </Card>

        <Card size="sm">
          <CardHeader><CardTitle>Index health</CardTitle><CardDescription>Store, search index and request log</CardDescription></CardHeader>
          <CardContent className="flex flex-col gap-6">
            <dl className="grid grid-cols-2 gap-x-6 gap-y-4 sm:grid-cols-3">
              <Meta label="Database" mono>{ov.db_mb} MB</Meta>
              <Meta label="Chunks" mono>{num.format(ov.chunks)}</Meta>
              <Meta label="Index terms" mono>{num.format(ov.vocab)}</Meta>
              <Meta label="Last write" mono>{ago(ov.last_update)}</Meta>
              <Meta label="Requests logged" mono>{num.format(ov.events_total)}</Meta>
              <Meta label="Logging since" mono>{ov.first_event ? new Date(ov.first_event * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short" }) : "—"}</Meta>
              <Meta label="Retrieved once+" mono>{num.format(ov.used_once_plus)}</Meta>
              <Meta label="Cache hit rate" mono>{cacheRate}%</Meta>
              <Meta label="Search latency" mono>{ov.search_avg_ms} ms</Meta>
            </dl>
            <div>
              <h3 className="mb-2 text-xs text-muted-foreground">Queries with no hits</h3>
              {ov.zero_hit.length ? (
                <ul className="-mx-1 flex flex-col">
                  {ov.zero_hit.map((z) => (
                    <li key={z.q}>
                      <button onClick={() => onSearch(z.q)} className="flex h-7 w-full items-center gap-3 rounded-md px-1 text-left text-sm transition-colors hover:bg-accent">
                        <span className="size-1.5 shrink-0 rounded-full bg-destructive/70" />
                        <span className="min-w-0 flex-1 truncate">{z.q}</span>
                        <span className="font-mono text-xs text-muted-foreground tabular-nums">{z.n > 1 ? `${z.n}× · ` : ""}{ago(z.last)}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              ) : <p className="text-sm text-muted-foreground">Every query found something</p>}
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  )
}

/* ---------- tables ---------- */

function Pager({ page, size, total, onPage }: { page: number; size: number; total: number; onPage: (p: number) => void }) {
  const pages = Math.max(1, Math.ceil(total / size))
  return (
    <div className="flex items-center gap-3 border-t px-4 py-3 text-xs text-muted-foreground">
      <span className="font-mono tabular-nums">{total ? `${page * size + 1}–${Math.min(total, (page + 1) * size)} of ${num.format(total)}` : "0 rows"}</span>
      <div className="ml-auto flex items-center gap-1">
        <Button variant="ghost" size="icon-sm" aria-label="Previous page" disabled={page === 0} onClick={() => onPage(page - 1)}><ChevronLeft strokeWidth={1.5} /></Button>
        <span className="w-14 text-center font-mono tabular-nums">{page + 1} / {pages}</span>
        <Button variant="ghost" size="icon-sm" aria-label="Next page" disabled={page >= pages - 1} onClick={() => onPage(page + 1)}><ChevronRight strokeWidth={1.5} /></Button>
      </div>
    </div>
  )
}

type SortKey = "title" | "kind" | "project" | "tokens" | "uses" | "updated" | "score"

function SortHead({ k, sort, onSort, className, children }: { k: SortKey; sort: [SortKey, 1 | -1]; onSort: (k: SortKey) => void; className?: string; children: React.ReactNode }) {
  const on = sort[0] === k
  const right = className?.includes("text-right")
  return (
    <TableHead className={className} aria-sort={on ? (sort[1] > 0 ? "ascending" : "descending") : "none"}>
      <button onClick={() => onSort(k)} className={cn("inline-flex items-center gap-1 transition-colors hover:text-foreground", right && "flex-row-reverse", on && "text-foreground")}>
        {children}
        {on ? (sort[1] > 0 ? <ArrowUp className="size-3" /> : <ArrowDown className="size-3" />) : <span className="size-3" />}
      </button>
    </TableHead>
  )
}

const PAGE = 25

function RecordsView({ docs, error, q, filters, onOpen }: { docs: Doc[] | null; error: string | null; q: string; filters: { k: string; v: string; clear: () => void }[]; onOpen: (id: string) => void }) {
  const [sort, setSort] = useState<[SortKey, 1 | -1]>(q ? ["score", -1] : ["updated", -1]) // parent remounts on new query/filters
  const [page, setPage] = useState(0)
  const rows = useMemo(() => {
    if (!docs) return []
    const [k, dir] = sort
    return [...docs].sort((a, b) => {
      const x = a[k] ?? "", y = b[k] ?? ""
      return (typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y))) * dir
    })
  }, [docs, sort])
  const onSort = (k: SortKey) => setSort(([s, d]) => [k, s === k ? (d === 1 ? -1 : 1) : k === "title" || k === "kind" || k === "project" ? 1 : -1])
  const tokens = docs?.reduce((a, d) => a + (d.tokens ?? 0), 0) ?? 0

  return (
    <Card className="gap-0 py-0">
      <CardHeader className="border-b py-4">
        <CardTitle>{q ? `Results for “${q}”` : "Records"}</CardTitle>
        <CardDescription>
          {q ? "Ranked by relevance, one row per record" : "Every stored note, file and session record"}
          {docs && <> · <span className="font-mono tabular-nums">{num.format(docs.length)}</span> rows · <span className="font-mono tabular-nums">{compact.format(tokens)}</span> tokens</>}
        </CardDescription>
        {filters.length > 0 && (
          <CardAction className="flex gap-2">
            {filters.map((f) => (
              <button key={f.k} onClick={f.clear} className="flex h-7 items-center gap-1.5 rounded-md bg-muted px-2.5 text-xs transition-colors hover:bg-accent">
                <span className="text-muted-foreground">{f.k}</span>{f.v}<X className="size-3.5 text-muted-foreground" strokeWidth={1.5} />
              </button>
            ))}
          </CardAction>
        )}
      </CardHeader>
      {error && <p className="p-6 text-sm text-destructive">{error}</p>}
      {docs?.length === 0 && <Empty>{q ? "No record matches this search. Try fewer words or clear a filter" : "No records match these filters"}</Empty>}
      {!docs && !error && <div className="flex flex-col gap-2 p-4">{Array.from({ length: 8 }, (_, i) => <Skeleton key={i} className="h-11" />)}</div>}
      {rows.length > 0 && (
        <>
          <Table className="table-fixed">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <SortHead k="title" sort={sort} onSort={onSort} className="pl-4 md:w-[44%]">Record</SortHead>
                <SortHead k="kind" sort={sort} onSort={onSort} className="hidden w-[10%] md:table-cell">Kind</SortHead>
                <SortHead k="project" sort={sort} onSort={onSort} className="hidden w-[15%] md:table-cell">Project</SortHead>
                <TableHead className="hidden w-[8%] xl:table-cell">Writer</TableHead>
                <SortHead k="tokens" sort={sort} onSort={onSort} className="hidden w-[8%] text-right lg:table-cell">Tokens</SortHead>
                <SortHead k="uses" sort={sort} onSort={onSort} className="hidden w-[7%] text-right lg:table-cell">Uses</SortHead>
                {q ? <SortHead k="score" sort={sort} onSort={onSort} className="w-28 pr-4 text-right md:w-[12%]">Score</SortHead>
                  : <SortHead k="updated" sort={sort} onSort={onSort} className="w-28 pr-4 text-right md:w-[12%]">Updated</SortHead>}
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.slice(page * PAGE, (page + 1) * PAGE).map((d) => (
                <TableRow key={d.id} onClick={() => onOpen(d.id)} className="cursor-pointer">
                  <TableCell className="py-2.5 pl-4 whitespace-normal">
                    <button className="block w-full text-left focus-visible:outline-none" onClick={(e) => { e.stopPropagation(); onOpen(d.id) }}>
                      <span className="block truncate font-medium">{d.title}</span>
                      <span className="mt-0.5 line-clamp-1 text-xs text-muted-foreground">{d.head && d.head !== d.title ? `${d.head} · ` : ""}{d.snippet}</span>
                    </button>
                  </TableCell>
                  <TableCell className="hidden md:table-cell"><Badge variant="secondary" className="font-normal">{d.kind}</Badge></TableCell>
                  <TableCell className="hidden truncate text-muted-foreground md:table-cell" title={d.project}>{d.project || "—"}</TableCell>
                  <TableCell className="hidden text-muted-foreground xl:table-cell">{writer(d)}</TableCell>
                  <TableCell className="hidden text-right font-mono text-xs tabular-nums lg:table-cell">{num.format(d.tokens ?? 0)}</TableCell>
                  <TableCell className={cn("hidden text-right font-mono text-xs tabular-nums lg:table-cell", d.uses ? "text-foreground" : "text-muted-foreground")}>{d.uses || "—"}</TableCell>
                  <TableCell className="pr-4 text-right font-mono text-xs tabular-nums text-muted-foreground" title={dateFmt.format(d.updated * 1000)}>
                    {q ? <span className="flex items-center justify-end gap-2"><span className="h-1 w-10 rounded-full bg-muted"><span className="block h-full rounded-full bg-brand" style={{ width: `${Math.round((d.coverage ?? 0) * 100)}%` }} /></span>{d.score?.toFixed(2)}</span> : ago(d.updated)}
                  </TableCell>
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

function QueriesView({ ov, onSearch }: { ov: Overview; onSearch: (q: string) => void }) {
  const [kind, setKind] = useState("all")
  const [client, setClient] = useState("all")
  const [page, setPage] = useState(0)
  const rows = useMemo(() => {
    const out: (Query & { n: number; first: number })[] = []
    for (const e of ov.recent_queries) {
      if ((kind !== "all" && e.kind !== kind) || (client !== "all" && (e.tool || "-") !== client)) continue
      const last = out[out.length - 1] // collapse back-to-back repeats (e.g. a dashboard reloading the same search)
      if (last && last.q === e.q && last.tool === e.tool && last.kind === e.kind && last.hits === e.hits) { last.n++; last.first = e.ts; last.cached = last.cached && e.cached }
      else out.push({ ...e, n: 1, first: e.ts })
    }
    return out
  }, [ov.recent_queries, kind, client])
  const total = rows.reduce((a, e) => a + e.n, 0)
  const hitless = rows.filter((e) => !e.hits).reduce((a, e) => a + e.n, 0)
  const cached = ov.recent_queries.filter((e) => e.cached && (kind === "all" || e.kind === kind) && (client === "all" || (e.tool || "-") === client)).length
  return (
    <Card className="gap-0 py-0">
      <CardHeader className="border-b py-4">
        <CardTitle>Request log</CardTitle>
        <CardDescription>
          {num.format(total)} of the last {num.format(ov.recent_queries.length)} requests · repeats folded into {num.format(rows.length)} rows · {pct(cached, total)}% cached · {hitless} with no hits
        </CardDescription>
        <CardAction className="flex flex-wrap justify-end gap-2">
          <Tabs value={kind} onValueChange={(v) => { setKind(String(v)); setPage(0) }}>
            <TabsList>{["all", "search", "context"].map((k) => <TabsTrigger key={k} value={k} className="px-2.5 text-xs capitalize">{k}</TabsTrigger>)}</TabsList>
          </Tabs>
          <Tabs value={client} onValueChange={(v) => { setClient(String(v)); setPage(0) }}>
            <TabsList>{["all", ...Object.keys(ov.events_by_tool)].map((k) => <TabsTrigger key={k} value={k} className="px-2.5 text-xs">{k === "all" ? "All clients" : k}</TabsTrigger>)}</TabsList>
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
              {rows.slice(page * 50, (page + 1) * 50).map((e, i) => (
                <TableRow key={`${e.ts}-${i}`}>
                  <TableCell className="pl-4 font-mono text-xs text-muted-foreground" title={e.n > 1 ? `${dateFmt.format(e.first * 1000)} – ${dateFmt.format(e.ts * 1000)}` : dateFmt.format(e.ts * 1000)}>{ago(e.ts)}</TableCell>
                  <TableCell className="text-muted-foreground">{e.tool || "—"}</TableCell>
                  <TableCell className="text-muted-foreground">
                    <span className="flex items-center gap-1.5"><span className={cn("size-1.5 rounded-full", e.kind === "context" ? "bg-brand" : "bg-foreground/30")} />{e.kind}</span>
                  </TableCell>
                  <TableCell>
                    <span className="flex min-w-0 items-center gap-2">
                      <button onClick={() => onSearch(e.q)} className="truncate text-left hover:underline" title={e.q}>{e.q}</button>
                      {e.n > 1 && <span className="shrink-0 rounded bg-muted px-1.5 font-mono text-[11px] leading-5 text-muted-foreground tabular-nums">×{e.n}</span>}
                    </span>
                  </TableCell>
                  <TableCell className={cn("text-right font-mono text-xs tabular-nums", !e.hits && "text-destructive")}>{e.hits}</TableCell>
                  <TableCell className="hidden text-right font-mono text-xs tabular-nums text-muted-foreground md:table-cell">{e.full_tokens ? `${num.format(e.out_tokens)} / ${num.format(e.full_tokens)}` : "—"}</TableCell>
                  <TableCell className="pr-4 text-right font-mono text-xs tabular-nums text-muted-foreground">{e.cached ? "cache" : `${e.ms.toFixed(1)} ms`}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
          <Pager page={page} size={50} total={rows.length} onPage={setPage} />
        </>
      )}
    </Card>
  )
}

/* ---------- record sheet ---------- */

function DocSheet({ id, onClose }: { id: string | null; onClose: () => void }) {
  const { data: d, error } = useJSON<FullDoc>(id ? `api/doc?id=${encodeURIComponent(id)}` : null)
  return (
    <Sheet open={!!id} onOpenChange={(o) => !o && onClose()}>
      <SheetContent className="w-full gap-0 data-[side=right]:sm:max-w-2xl">
        <SheetHeader className="border-b p-6">
          <SheetDescription className="font-mono text-xs break-all">{id && shortId(id)}</SheetDescription>
          <SheetTitle className="text-lg leading-snug">{d?.title ?? (error ? "Record not found" : "Loading")}</SheetTitle>
        </SheetHeader>
        {error && <p className="p-6 text-sm text-destructive">{error}</p>}
        {d && (
          <ScrollArea className="min-h-0 flex-1">
            <div className="flex flex-col gap-6 p-6">
              <dl className="grid grid-cols-2 gap-x-6 gap-y-4 sm:grid-cols-3">
                <Meta label="Kind">{d.kind}</Meta>
                <Meta label="Project">{d.project}</Meta>
                <Meta label="Written by">{writer(d)}</Meta>
                <Meta label="Tokens" mono>{num.format(d.tokens)}</Meta>
                <Meta label="Size" mono>{compact.format(d.size || d.text.length)} chars</Meta>
                <Meta label="Retrieved" mono>{d.uses ? `${d.uses}× · ${ago(d.last_used)}` : "never"}</Meta>
                <Meta label="Created" mono>{dateFmt.format(d.created * 1000)}</Meta>
                <Meta label="Updated" mono>{dateFmt.format(d.updated * 1000)}</Meta>
                <Meta label="Language">{d.lang}</Meta>
                {d.tags && <Meta label="Tags">{d.tags}</Meta>}
                {d.replaces && <Meta label="Replaces" mono>{d.replaces}</Meta>}
                {d.status !== "active" && <Meta label="Status">{d.status}</Meta>}
              </dl>
              {d.kind === "file" && <Meta label="Source" mono>{d.source}</Meta>}
              {d.chunks.length > 0 && (
                <section>
                  <h3 className="mb-2 text-xs text-muted-foreground">Chunks <span className="font-mono">{d.chunks.length}</span> · how search sees this record</h3>
                  <ol className="flex flex-col border-l">
                    {d.chunks.map((c) => (
                      <li key={c.n} className="flex items-center gap-3 py-1 pl-3 text-sm">
                        <span className="w-6 shrink-0 font-mono text-xs text-muted-foreground tabular-nums">{c.n + 1}</span>
                        <span className="min-w-0 flex-1 truncate text-muted-foreground">{c.head || "—"}</span>
                        <span className="font-mono text-xs text-muted-foreground tabular-nums">{compact.format(c.chars)}</span>
                      </li>
                    ))}
                  </ol>
                </section>
              )}
              <section>
                <h3 className="mb-2 text-xs text-muted-foreground">Stored text</h3>
                <pre className="rounded-lg bg-muted/60 p-4 font-mono text-[12.5px] leading-relaxed break-words whitespace-pre-wrap">{d.text}</pre>
              </section>
            </div>
          </ScrollArea>
        )}
      </SheetContent>
    </Sheet>
  )
}

/* ---------- app ---------- */

const TITLES: Record<View, string> = { overview: "Overview", records: "Records", queries: "Queries" }

export default function App() {
  const { data: ov, error: ovError } = useJSON<Overview>("api/overview")
  const [view, setView] = useState<View>(() => (location.hash.slice(1) as View) in TITLES ? (location.hash.slice(1) as View) : "overview")
  const [kind, setKind] = useState("")
  const [project, setProject] = useState("")
  const [input, setInput] = useState("")
  const [q, setQ] = useState("")
  const [open, setOpen] = useState<string | null>(null)
  const searchRef = useRef<HTMLInputElement>(null)

  const go = (v: View) => { setView(v); history.replaceState(null, "", `#${v}`); window.scrollTo({ top: 0 }) }

  useEffect(() => {
    const t = setTimeout(() => setQ(input.trim().length >= 2 ? input.trim() : ""), 350) // each search is logged; don't fire per keystroke
    return () => clearTimeout(t)
  }, [input])

  useEffect(() => {
    const dark = matchMedia("(prefers-color-scheme: dark)")
    const apply = () => document.documentElement.classList.toggle("dark", dark.matches)
    apply()
    dark.addEventListener("change", apply)
    const onKey = (e: KeyboardEvent) => {
      if ((e.key === "k" && (e.metaKey || e.ctrlKey)) || (e.key === "/" && !["INPUT", "TEXTAREA"].includes(document.activeElement?.tagName ?? ""))) {
        e.preventDefault()
        searchRef.current?.focus()
      }
    }
    window.addEventListener("keydown", onKey)
    return () => { dark.removeEventListener("change", apply); window.removeEventListener("keydown", onKey) }
  }, [])

  const params = new URLSearchParams({ limit: "1000", ...(q && { q }), ...(kind && { kind }), ...(project && { project }) })
  const { data: docs, error: docsError } = useJSON<Doc[]>(view === "records" ? `api/docs?${params}` : null)
  const filters = [kind && { k: "Kind", v: kind, clear: () => setKind("") }, project && { k: "Project", v: project, clear: () => setProject("") }].filter(Boolean) as { k: string; v: string; clear: () => void }[]
  const search = (s: string) => { setInput(s); go("records") }
  const filter = (k: "kind" | "project", v: string) => { (k === "kind" ? setKind : setProject)(v); go("records") }

  return (
    <div className="flex min-h-svh">
      <aside className="sticky top-0 hidden h-svh w-64 shrink-0 flex-col border-r bg-sidebar lg:flex">
        <div className="flex h-14 items-center gap-2.5 border-b px-5">
          <svg viewBox="0 0 16 16" className="size-4 text-brand" aria-hidden="true"><rect x="1.5" y="3" width="13" height="10" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.5" /><path d="M4.5 6.5h7M4.5 9.5h4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" /></svg>
          <span className="font-medium">Recall</span>
          <span className="ml-auto font-mono text-xs text-muted-foreground">central</span>
        </div>
        <ScrollArea className="min-h-0 flex-1">
          <nav className="flex flex-col gap-6 p-3">
            <div className="flex flex-col gap-0.5">
              <NavItem active={view === "overview"} label="Overview" onClick={() => go("overview")} />
              <NavItem active={view === "records"} label="Records" count={ov?.docs} onClick={() => go("records")} />
              <NavItem active={view === "queries"} label="Queries" count={ov?.events_total} onClick={() => go("queries")} />
            </div>
            {ov && <FilterList title="Kinds" items={ov.by_kind} value={kind} onChange={(v) => { setKind(v); go("records") }} />}
            {ov && <FilterList title="Projects" items={ov.by_project} value={project} onChange={(v) => { setProject(v); go("records") }} />}
          </nav>
        </ScrollArea>
        {ov && (
          <div className="flex flex-col gap-1 border-t px-5 py-4 font-mono text-xs text-muted-foreground">
            <span>recall.db · {ov.db_mb} MB</span>
            <span>last write {ago(ov.last_update)}</span>
          </div>
        )}
      </aside>

      <main className="min-w-0 flex-1">
        <header className="sticky top-0 z-10 flex flex-wrap items-center gap-x-4 gap-y-2 border-b bg-background/90 px-4 py-2 backdrop-blur sm:h-14 sm:flex-nowrap sm:py-0 lg:px-8">
          <h1 className="hidden font-medium lg:block">{TITLES[view]}</h1>
          <Tabs value={view} onValueChange={(v) => go(v as View)} className="lg:hidden">
            <TabsList>{(Object.keys(TITLES) as View[]).map((v) => <TabsTrigger key={v} value={v} className="px-2.5 text-xs">{TITLES[v]}</TabsTrigger>)}</TabsList>
          </Tabs>
          <div className="relative w-full sm:ml-auto sm:max-w-md">
            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" strokeWidth={1.5} />
            <Input ref={searchRef} value={input} onChange={(e) => { setInput(e.target.value); if (view !== "records") go("records") }} placeholder="Search records" aria-label="Search records" className="h-9 pr-14 pl-8" />
            <span className="absolute top-1/2 right-2 -translate-y-1/2">{input ? <button onClick={() => setInput("")} aria-label="Clear search" className="flex text-muted-foreground hover:text-foreground"><X className="size-4" strokeWidth={1.5} /></button> : <Keycap>⌘K</Keycap>}</span>
          </div>
        </header>

        <div className="mx-auto flex max-w-[1480px] flex-col gap-4 p-4 lg:p-8">
          {ovError && <p className="text-sm text-destructive">Could not load overview: {ovError}</p>}
          {view === "overview" && (ov ? <OverviewView ov={ov} onOpen={setOpen} onSearch={search} onFilter={filter} /> : (
            <div className="grid grid-cols-2 gap-4 xl:grid-cols-4">{Array.from({ length: 4 }, (_, i) => <Skeleton key={i} className="h-[104px] rounded-xl" />)}<Skeleton className="col-span-full h-80 rounded-xl" /></div>
          ))}
          {view === "records" && <RecordsView key={params.toString()} docs={docs} error={docsError} q={q} filters={filters} onOpen={setOpen} />}
          {view === "queries" && (ov ? <QueriesView ov={ov} onSearch={search} /> : <Skeleton className="h-96 rounded-xl" />)}
        </div>
      </main>

      <DocSheet id={open} onClose={() => setOpen(null)} />
    </div>
  )
}
