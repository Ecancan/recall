import { useMemo } from "react"
import { Link, Outlet, useLocation, useNavigate } from "react-router"
import { ArrowDown, ArrowUp, X } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { Card, CardAction, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Skeleton } from "@/components/ui/skeleton"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { Pager } from "@/components/pager"
import { Empty } from "@/components/shared"
import { useJSON } from "@/lib/api"
import { ago, compact, dateFmt, num, writer } from "@/lib/format"
import type { Doc } from "@/lib/types"
import { useSearchState } from "@/lib/use-search-state"
import { cn } from "@/lib/utils"

const PAGE = 25
const SORT_KEYS = ["title", "kind", "project", "tokens", "uses", "updated", "score"] as const
type SortKey = (typeof SORT_KEYS)[number]
const TEXT_KEYS: SortKey[] = ["title", "kind", "project"]

export function RecordsPage() {
  const { params, update, page, setPage } = useSearchState()
  const navigate = useNavigate()
  const { search } = useLocation()
  const q = params.get("q") ?? ""
  const kind = params.get("kind") ?? ""
  const project = params.get("project") ?? ""
  const sortParam = params.get("sort") as SortKey | null
  const sort: SortKey = sortParam && SORT_KEYS.includes(sortParam) && (sortParam !== "score" || q) ? sortParam : q ? "score" : "updated"
  const dir = (params.get("dir") ?? (TEXT_KEYS.includes(sort) ? "asc" : "desc")) === "asc" ? 1 : -1

  // shortcut: the API has no paging, so up to 1000 rows are sorted and paged here; move to server paging past that
  const api = new URLSearchParams({ limit: "1000", ...(q && { q }), ...(kind && { kind }), ...(project && { project }) })
  const { data: docs, error } = useJSON<Doc[]>(`/api/docs?${api}`)
  const rows = useMemo(() => {
    if (!docs) return []
    return [...docs].sort((a, b) => {
      const x = a[sort] ?? "", y = b[sort] ?? ""
      return (typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y))) * dir
    })
  }, [docs, sort, dir])
  const tokens = docs?.reduce((a, d) => a + (d.tokens ?? 0), 0) ?? 0
  const onSort = (k: SortKey) => update({ sort: k, dir: k === sort ? (dir === 1 ? "desc" : "asc") : TEXT_KEYS.includes(k) ? "asc" : "desc" })
  const open = (id: string) => navigate({ pathname: encodeURIComponent(id), search })
  const filters = [
    { k: "search", v: q, param: "q" },
    { k: "kind", v: kind, param: "kind" },
    { k: "project", v: project, param: "project" },
  ].filter((f) => f.v)

  return (
    <>
      <Card className="gap-0 py-0">
        <CardHeader className="border-b py-4">
          <CardTitle className="text-base">{q ? `Results for “${q}”` : "Records"}</CardTitle>
          <CardDescription>
            {q ? "Ranked by relevance, one row per record" : "Every stored note, file and session record"}
            {docs && <> · <span className="font-mono tabular-nums">{num.format(docs.length)}</span> rows · <span className="font-mono tabular-nums">{compact.format(tokens)}</span> tokens</>}
          </CardDescription>
          {filters.length > 0 && (
            <CardAction className="flex flex-wrap justify-end gap-2">
              {filters.map((f) => (
                <button key={f.k} onClick={() => update({ [f.param]: null, ...(f.param === "q" && { sort: null, dir: null }) })} className="flex h-7 items-center gap-1.5 rounded-md bg-muted px-2.5 text-xs transition-colors hover:bg-accent">
                  <span className="text-muted-foreground">{f.k}</span>{f.v}<X className="size-3.5 text-muted-foreground" strokeWidth={1.5} aria-label={`Clear ${f.k}`} />
                </button>
              ))}
            </CardAction>
          )}
        </CardHeader>
        {error && <p className="p-6 text-sm text-destructive">{error}</p>}
        {docs?.length === 0 && (
          <div className="flex flex-col items-center gap-3 py-10">
            <Empty>{q ? "No record matches this search. Try fewer words or clear a filter" : "No records match these filters"}</Empty>
            <Link to="/records" className="text-sm text-brand hover:underline">Show all records</Link>
          </div>
        )}
        {!docs && !error && <div className="flex flex-col gap-2 p-4">{Array.from({ length: 8 }, (_, i) => <Skeleton key={i} className="h-11" />)}</div>}
        {rows.length > 0 && (
          <>
            <Table className="table-fixed">
              <TableHeader>
                <TableRow className="hover:bg-transparent">
                  <SortHead k="title" sort={sort} dir={dir} onSort={onSort} className="pl-4 md:w-[44%]">Record</SortHead>
                  <SortHead k="kind" sort={sort} dir={dir} onSort={onSort} className="hidden w-[10%] md:table-cell">Kind</SortHead>
                  <SortHead k="project" sort={sort} dir={dir} onSort={onSort} className="hidden w-[15%] md:table-cell">Project</SortHead>
                  <TableHead className="hidden w-[8%] xl:table-cell">Writer</TableHead>
                  <SortHead k="tokens" sort={sort} dir={dir} onSort={onSort} className="hidden w-[8%] text-right lg:table-cell">Tokens</SortHead>
                  <SortHead k="uses" sort={sort} dir={dir} onSort={onSort} className="hidden w-[7%] text-right lg:table-cell">Uses</SortHead>
                  {q ? <SortHead k="score" sort={sort} dir={dir} onSort={onSort} className="w-28 pr-4 text-right md:w-[12%]">Score</SortHead>
                    : <SortHead k="updated" sort={sort} dir={dir} onSort={onSort} className="w-28 pr-4 text-right md:w-[12%]">Updated</SortHead>}
                </TableRow>
              </TableHeader>
              <TableBody>
                {rows.slice(page * PAGE, (page + 1) * PAGE).map((d) => (
                  <TableRow key={d.id} onClick={() => open(d.id)} className="cursor-pointer">
                    <TableCell className="py-2.5 pl-4 whitespace-normal">
                      <Link to={{ pathname: encodeURIComponent(d.id), search }} onClick={(e) => e.stopPropagation()} className="block focus-visible:outline-none focus-visible:[&>span:first-child]:underline">
                        <span className="block truncate font-medium">{d.title}</span>
                        <span className="mt-0.5 line-clamp-1 text-xs text-muted-foreground">{d.head && d.head !== d.title ? `${d.head} · ` : ""}{d.snippet}</span>
                      </Link>
                    </TableCell>
                    <TableCell className="hidden md:table-cell"><Badge variant="secondary" className="font-normal">{d.kind}</Badge></TableCell>
                    <TableCell className="hidden truncate text-muted-foreground md:table-cell" title={d.project}>{d.project || "—"}</TableCell>
                    <TableCell className="hidden text-muted-foreground xl:table-cell">{writer(d)}</TableCell>
                    <TableCell className="hidden text-right font-mono text-xs tabular-nums lg:table-cell">{num.format(d.tokens ?? 0)}</TableCell>
                    <TableCell className={cn("hidden text-right font-mono text-xs tabular-nums lg:table-cell", d.uses ? "text-foreground" : "text-muted-foreground")}>{d.uses || "—"}</TableCell>
                    <TableCell className="pr-4 text-right font-mono text-xs text-muted-foreground tabular-nums" title={dateFmt.format(d.updated * 1000)}>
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
      <Outlet />
    </>
  )
}

function SortHead({ k, sort, dir, onSort, className, children }: { k: SortKey; sort: SortKey; dir: 1 | -1; onSort: (k: SortKey) => void; className?: string; children: React.ReactNode }) {
  const on = sort === k
  const right = className?.includes("text-right")
  return (
    <TableHead className={className} aria-sort={on ? (dir > 0 ? "ascending" : "descending") : "none"}>
      <button onClick={() => onSort(k)} className={cn("inline-flex items-center gap-1 transition-colors hover:text-foreground", right && "flex-row-reverse", on && "text-foreground")}>
        {children}
        {on ? (dir > 0 ? <ArrowUp className="size-3" /> : <ArrowDown className="size-3" />) : <span className="size-3" />}
      </button>
    </TableHead>
  )
}
