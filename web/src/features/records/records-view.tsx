import { useEffect, useMemo, useState } from "react"
import { ArrowDown, ArrowUp, X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { cn } from "@/lib/utils"
import { useJSON } from "@/lib/api"
import { num, dateFmt, shortId } from "@/lib/format"
import type { Doc, View } from "@/lib/types"
import { Pager } from "./pager"

const size = 40
type Sort = { key: "updated" | "uses" | "tokens"; dir: 1 | -1 }

export function RecordsView({ kind, project, onOpen, onNavigate, onClearFilters, seedQuery }: {
  kind: string
  project: string
  onOpen: (id: string) => void
  onNavigate: (v: View) => void
  onClearFilters: () => void
  seedQuery?: string
}) {
  const [q, setQ] = useState(seedQuery ?? "")
  const [search, setSearch] = useState<string | null>(seedQuery || null)
  const [page, setPage] = useState(0)
  const [sort, setSort] = useState<Sort>({ key: "updated", dir: -1 })
  useEffect(() => setPage(0), [kind, project])

  const url = useMemo(() => {
    const sp = new URLSearchParams({ limit: String(size), offset: String(page * size) })
    sp.set("sort", sort.key)
    sp.set("dir", sort.dir === 1 ? "asc" : "desc")
    if (search) sp.set("q", search)
    else { if (kind) sp.set("kind", kind); if (project) sp.set("project", project) }
    return `/api/docs?${sp}`
  }, [search, page, sort, kind, project])

  const { data, error } = useJSON<{ total: number; docs: Doc[] }>(url)
  useEffect(() => setPage(0), [search])
  const docs = data?.docs ?? []
  const cols = [
    { key: "updated", label: "Updated", className: "w-36" },
    { key: "uses", label: "Uses", className: "w-16" },
    { key: "tokens", label: "Tokens", className: "w-20" },
  ] as const

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <form className="relative max-w-md min-w-56 flex-1" onSubmit={(e) => { e.preventDefault(); setSearch(q || null) }}>
          <Input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search records…" aria-label="Search records" className="pr-9 text-sm" />
          <Button type="submit" variant="ghost" size="icon-sm" aria-label="Search" className="absolute top-1/2 right-1 -translate-y-1/2"><svg width="14" height="14" viewBox="0 0 15 15" fill="none" className="text-muted-foreground"><circle cx="6.5" cy="6.5" r="4.5" stroke="currentColor" strokeWidth="1.5" /><path d="M10 10l3.5 3.5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" /></svg></Button>
        </form>
        {search ? <Button variant="ghost" size="sm" className="text-muted-foreground" onClick={() => { setSearch(null); setQ("") }}><X strokeWidth={1.5} /> Clear search</Button> : null}
        {kind ? <Button variant="ghost" size="sm" onClick={() => onClearFilters()}><X strokeWidth={1.5} /> Kind: {kind}</Button> : null}
        {project ? <Button variant="ghost" size="sm" onClick={() => onClearFilters()}><X strokeWidth={1.5} /> Project: {project}</Button> : null}
      </div>
      {error ? <p className="py-6 text-center text-sm text-destructive">{error}</p> : null}
      <div className="overflow-hidden rounded-lg border bg-card">
        <Table>
          <TableHeader className="bg-muted/50">
            <TableRow>
              <TableHead className="min-w-56">Record</TableHead>
              <TableHead className="hidden w-32 md:table-cell">Kind</TableHead>
              <TableHead className="hidden w-36 lg:table-cell">Project</TableHead>
              <TableHead className="hidden w-32 xl:table-cell">Source</TableHead>
              {cols.map((c) => (
                <TableHead key={c.key} className={cn(c.className, "text-right")}>
                  <button onClick={() => setSort((s) => ({ key: c.key, dir: s.key === c.key && s.dir === -1 ? 1 : -1 }))} className="inline-flex items-center gap-1 rounded-sm font-normal hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none">
                    {c.label}
                    {sort.key === c.key && (sort.dir === 1 ? <ArrowUp className="size-3" /> : <ArrowDown className="size-3" />)}
                  </button>
                </TableHead>
              ))}
            </TableRow>
          </TableHeader>
          <TableBody>
            {docs.map((d) => (
              <TableRow key={d.id} onClick={() => onOpen(d.id)} className="cursor-pointer">
                <TableCell className="max-w-xs">
                  <div className="truncate font-medium">{d.title}</div>
                  <div className="truncate text-xs text-muted-foreground">{shortId(d.id)}</div>
                </TableCell>
                <TableCell className="hidden text-muted-foreground md:table-cell">{d.kind}</TableCell>
                <TableCell className="hidden text-muted-foreground lg:table-cell">{d.project || "—"}</TableCell>
                <TableCell className="hidden max-w-32 truncate font-mono text-xs text-muted-foreground xl:table-cell">{d.tool || d.source}</TableCell>
                <TableCell className="text-right font-mono text-xs tabular-nums text-muted-foreground">{dateFmt.format(d.updated * 1000)}</TableCell>
                <TableCell className="text-right font-mono text-xs tabular-nums text-muted-foreground">{d.uses}</TableCell>
                <TableCell className="text-right font-mono text-xs tabular-nums text-muted-foreground">{num.format(d.tokens)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
        {!docs.length && !error && (
          <div className="flex flex-col items-center gap-3 px-4 py-16 text-center">
            <p className="text-sm text-muted-foreground">No records {search ? `matching “${search}”` : "match the current filters"}</p>
            {search && <Button variant="outline" size="sm" onClick={() => { setSearch(null); setQ("") }}>Clear search</Button>}
            <Button variant="link" size="sm" className="text-brand" onClick={() => onNavigate("overview")}>View overview</Button>
          </div>
        )}
        <Pager page={page} size={size} total={data?.total ?? 0} onPage={setPage} />
      </div>
    </div>
  )
}
