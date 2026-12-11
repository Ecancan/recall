import { Button } from "@/components/ui/button"
import { ChevronLeft, ChevronRight } from "lucide-react"
import { num } from "@/lib/format"

export function Pager({ page, size, total, onPage }: { page: number; size: number; total: number; onPage: (p: number) => void }) {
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
