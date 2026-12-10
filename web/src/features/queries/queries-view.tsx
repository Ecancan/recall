import { useEffect, useMemo, useState } from "react"
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { useJSON } from "@/lib/api"
import { dateFmt, shortId } from "@/lib/format"
import { num } from "@/lib/format"
import { cn } from "@/lib/utils"
import { Pager } from "@/features/records/pager"

const size = 50
export function QueriesView() {
  const [page, setPage] = useState(0)
  const [client, setClient] = useState("all")
  const [kind, setKind] = useState("all")
  const { data, error } = useJSON<{ total: number; events: { ts: number; tool: string; kind: string; q: string; hits: number; out_tokens: number; full_tokens: number; cached: number; ms: number }[] }>(`/api/events?limit=${size}&offset=${page * size}`)
  useEffect(() => setPage(0), [client, kind])
  const rows = useMemo(() => (data?.events ?? []).filter((e) => (client === "all" || e.tool === client) && (kind === "all" || e.kind === kind)), [data, client, kind])
  const clients = useMemo(() => [...new Set((data?.events ?? []).map((e) => e.tool))], [data])
  const kinds = useMemo(() => [...new Set((data?.events ?? []).map((e) => e.kind))], [data])
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-2">
        <Select value={client} onValueChange={(v) => setClient(v ?? "all")}>
          <SelectTrigger className="w-40 text-sm"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem value="all">All clients</SelectItem>
            {clients.map((c) => <SelectItem key={c} value={c}>{c}</SelectItem>)}
          </SelectContent>
        </Select>
        <Select value={kind} onValueChange={(v) => setKind(v ?? "all")}>
          <SelectTrigger className="w-36 text-sm"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem value="all">All kinds</SelectItem>
            {kinds.map((k) => <SelectItem key={k} value={k}>{k}</SelectItem>)}
          </SelectContent>
        </Select>
      </div>
      {error ? <p className="py-6 text-center text-sm text-destructive">{error}</p> : null}
      <div className="overflow-hidden rounded-lg border bg-card">
        <Table>
          <TableHeader className="bg-muted/50">
            <TableRow>
              <TableHead className="w-40">Time</TableHead>
              <TableHead className="w-28">Client</TableHead>
              <TableHead className="w-20">Kind</TableHead>
              <TableHead>Query</TableHead>
              <TableHead className="w-16 text-right">Hits</TableHead>
              <TableHead className="w-24 text-right">Out tokens</TableHead>
              <TableHead className="hidden w-24 text-right md:table-cell">Full</TableHead>
              <TableHead className="w-16 text-right">Ms</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((e, i) => (
              <TableRow key={`${e.ts}-${i}`}>
                <TableCell className="font-mono text-xs text-muted-foreground tabular-nums">{dateFmt.format(e.ts * 1000)}</TableCell>
                <TableCell className="text-muted-foreground">{e.tool === "-" ? "vault index" : e.tool}</TableCell>
                <TableCell><span className={cn("font-mono text-xs", e.kind === "search" ? "text-brand" : "text-muted-foreground")}>{e.kind}</span></TableCell>
                <TableCell className="max-w-sm"><span className="block truncate font-mono text-xs">{shortId(e.q)}</span></TableCell>
                <TableCell className="text-right font-mono text-xs tabular-nums">{e.hits}</TableCell>
                <TableCell className="text-right font-mono text-xs tabular-nums text-muted-foreground">{num.format(e.out_tokens)}</TableCell>
                <TableCell className="hidden text-right font-mono text-xs tabular-nums text-muted-foreground md:table-cell">{e.full_tokens ? num.format(e.full_tokens) : "—"}</TableCell>
                <TableCell className="text-right font-mono text-xs tabular-nums text-muted-foreground">{e.ms}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
        {!rows.length && !error && <p className="px-4 py-16 text-center text-sm text-muted-foreground">No queries yet</p>}
        <Pager page={page} size={size} total={data?.total ?? 0} onPage={setPage} />
      </div>
    </div>
  )
}
