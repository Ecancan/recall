import { useLocation, useNavigate, useParams } from "react-router"

import { Sheet, SheetContent, SheetHeader, SheetTitle } from "@/components/ui/sheet"
import { Badge } from "@/components/ui/badge"
import { Separator } from "@/components/ui/separator"
import { Meta } from "@/components/shared"
import { dateFmt, ago, num } from "@/lib/format"
import { useJSON } from "@/lib/api"
import type { FullDoc } from "@/lib/types"

export function RecordSheet() {
  const { id = "" } = useParams()
  const navigate = useNavigate()
  const location = useLocation()
  const { data: doc, error } = useJSON<FullDoc>(`/api/doc?id=${encodeURIComponent(id)}`)
  // Return to wherever the record was opened from; a direct link falls back to the list.
  const close = () => (location.key !== "default" ? navigate(-1) : navigate({ pathname: "/records", search: location.search }))
  return (
    <Sheet open onOpenChange={(o) => !o && close()}>
      <SheetContent className="flex w-full flex-col gap-0 overflow-hidden p-0 sm:max-w-xl">
        {doc ? (
          <>
            <SheetHeader className="border-b px-6 py-5">
              <div className="mb-1 flex flex-wrap gap-1.5">
                <Badge variant="secondary">{doc.kind}</Badge>
                {doc.project && <Badge variant="outline">{doc.project}</Badge>}
                {doc.tool && doc.tool !== "-" && <Badge variant="outline" className="font-mono text-[11px]">{doc.tool}</Badge>}
              </div>
              <SheetTitle className="text-lg leading-snug">{doc.title}</SheetTitle>
            </SheetHeader>
            <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
              <dl className="grid grid-cols-2 gap-x-6 gap-y-4">
                <Meta label="Source" mono>{doc.source}</Meta>
                <Meta label="Updated" mono>{dateFmt.format(doc.updated * 1000)}</Meta>
                <Meta label="Tokens" mono>{num.format(doc.tokens)}</Meta>
                <Meta label="Size" mono>{num.format(doc.size)} chars</Meta>
                <Meta label="Retrievals" mono>{doc.uses}{doc.last_used ? ` · last ${ago(doc.last_used)}` : ""}</Meta>
                <Meta label="Written" mono>{dateFmt.format(doc.created * 1000)}</Meta>
                {doc.replaces ? <Meta label="Replaces" mono className="col-span-2">{doc.replaces}</Meta> : null}
                {doc.status && doc.status !== "-" ? <Meta label="Status">{doc.status}</Meta> : null}
                {doc.lang ? <Meta label="Language" mono>{doc.lang}</Meta> : null}
              </dl>
              {doc.tags && doc.tags !== "-" ? <div className="mt-4 flex flex-wrap gap-1">{doc.tags.split(",").filter(Boolean).map((t) => <Badge key={t} variant="outline" className="font-normal text-muted-foreground">{t.trim()}</Badge>)}</div> : null}
              <Separator className="my-5" />
              <h3 className="mb-2 text-xs text-muted-foreground">Full text</h3>
              <pre className="max-h-[60vh] overflow-auto rounded-lg bg-muted p-4 font-mono text-xs leading-relaxed whitespace-pre-wrap break-words">{doc.text}</pre>
              {doc.chunks.length > 1 ? (
                <>
                  <h3 className="mt-6 mb-2 text-xs text-muted-foreground">{doc.chunks.length} chunks</h3>
                  <ol className="flex flex-col gap-2">
                    {doc.chunks.map((c, i) => (
                      <li key={i} className="rounded-md border px-3 py-2 font-mono text-xs text-muted-foreground">
                        <span className="text-foreground">{c.n}</span> · {c.chars} chars · {c.head}…
                      </li>
                    ))}
                  </ol>
                </>
              ) : null}
            </div>
          </>
        ) : (
          <div className="flex flex-1 items-center justify-center text-sm text-muted-foreground">{error ?? "Loading…"}</div>
        )}
      </SheetContent>
    </Sheet>
  )
}
