import { Link } from "react-router"

import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Empty, Meta, PageHeader } from "@/components/shared"
import { useOverview } from "@/app/use-overview"
import { compact, num, pct, ago } from "@/lib/format"
import { cn } from "@/lib/utils"
import type { Overview } from "@/lib/types"
import { Stat } from "./components/stat"
import { ActivityCard } from "./components/activity-card"
import { BudgetCard } from "./components/budget-card"
import { Bars } from "./components/bars"
import { DocList } from "./components/doc-list"

const recordsWith = (key: string, value: string) => `/records?${new URLSearchParams({ [key]: value })}`

export function OverviewPage() {
  const { ov, error } = useOverview()
  return (
    <>
      <PageHeader title="Overview" description="Index and usage at a glance" />
      {error ? <p className="py-12 text-center text-sm text-destructive">{error}</p> : ov ? <OverviewBody ov={ov} /> : <Empty>Loading…</Empty>}
    </>
  )
}

function OverviewBody({ ov }: { ov: Overview }) {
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
            <CardContent><DocList docs={ov.top_used.filter((d) => d.uses)} right={(d) => `${d.uses}×`} /></CardContent>
          </Card>
        ) : (
          <Card size="sm">
            <CardHeader><CardTitle>Largest records</CardTitle><CardDescription>No record retrieved yet, so these weigh most on the index</CardDescription></CardHeader>
            <CardContent><DocList docs={ov.largest} right={(d) => `${compact.format(d.tokens ?? 0)} tok`} /></CardContent>
          </Card>
        )}
        <Card size="sm">
          <CardHeader><CardTitle>Recently written</CardTitle><CardDescription>Latest records from any client</CardDescription></CardHeader>
          <CardContent><DocList docs={ov.recent_docs} right={(d) => ago(d.updated)} /></CardContent>
        </Card>
        <Card size="sm">
          <CardHeader><CardTitle>Frequent queries</CardTitle><CardDescription>Repeated searches, with average hits</CardDescription></CardHeader>
          <CardContent>
            {ov.top_queries.length ? (
              <ul className="-mx-2 flex flex-col">
                {ov.top_queries.map((t) => (
                  <li key={t.q}>
                    <Link to={recordsWith("q", t.q)} className="flex w-full items-center gap-3 rounded-md px-2 py-2 text-left transition-colors hover:bg-accent">
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-sm">{t.q}</span>
                        <span className="block truncate text-xs text-muted-foreground">{t.tools} · {t.hits} hits avg · {ago(t.last)}</span>
                      </span>
                      <span className="shrink-0 font-mono text-xs text-muted-foreground tabular-nums">{t.n}×</span>
                    </Link>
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
                    <Link to={recordsWith("kind", k)} className="flex h-7 w-full items-center gap-2 rounded-md px-1 text-sm transition-colors hover:bg-accent">
                      <span className={cn("size-2 shrink-0 rounded-sm", kindTone[Math.min(i, kindTone.length - 1)])} />
                      <span className="truncate text-muted-foreground">{k}</span>
                      <span className="ml-auto font-mono text-xs tabular-nums">{n}</span>
                    </Link>
                  </li>
                ))}
              </ul>
              <h3 className="mt-2 text-xs text-muted-foreground">Written by</h3>
              <Bars items={Object.fromEntries(Object.entries(ov.by_tool).map(([k, n]) => [k === "-" ? "vault index" : k, n]))} />
            </div>
            <div className="flex flex-col gap-3">
              <h3 className="text-xs text-muted-foreground">By project</h3>
              <Bars items={ov.by_project} href={(k) => recordsWith("project", k)} />
            </div>
          </CardContent>
        </Card>

        <Card size="sm">
          <CardHeader><CardTitle>Index health</CardTitle><CardDescription>Store, search index and request log</CardDescription></CardHeader>
          <CardContent className="flex flex-col gap-6">
            <dl className="grid grid-cols-2 gap-x-6 gap-y-4 sm:grid-cols-3">
              <OverviewHealth ov={ov} cacheRate={cacheRate} />
            </dl>
            <div>
              <h3 className="mb-2 text-xs text-muted-foreground">Queries with no hits</h3>
              {ov.zero_hit.length ? (
                <ul className="-mx-1 flex flex-col">
                  {ov.zero_hit.map((z) => (
                    <li key={z.q}>
                      <Link to={recordsWith("q", z.q)} className="flex h-7 w-full items-center gap-3 rounded-md px-1 text-left text-sm transition-colors hover:bg-accent">
                        <span className="size-1.5 shrink-0 rounded-full bg-destructive/70" />
                        <span className="min-w-0 flex-1 truncate">{z.q}</span>
                        <span className="font-mono text-xs text-muted-foreground tabular-nums">{z.n > 1 ? `${z.n}× · ` : ""}{ago(z.last)}</span>
                      </Link>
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

function OverviewHealth({ ov, cacheRate }: { ov: Overview; cacheRate: number }) {
  return (
    <>
      <Meta label="Database" mono>{ov.db_mb} MB</Meta>
      <Meta label="Chunks" mono>{num.format(ov.chunks)}</Meta>
      <Meta label="Index terms" mono>{num.format(ov.vocab)}</Meta>
      <Meta label="Last write" mono>{ago(ov.last_update)}</Meta>
      <Meta label="Requests logged" mono>{num.format(ov.events_total)}</Meta>
      <Meta label="Logging since" mono>{ov.first_event ? new Date(ov.first_event * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short" }) : "—"}</Meta>
      <Meta label="Retrieved once+" mono>{num.format(ov.used_once_plus)}</Meta>
      <Meta label="Cache hit rate" mono>{cacheRate}%</Meta>
      <Meta label="Search latency" mono>{ov.search_avg_ms} ms</Meta>
    </>
  )
}
