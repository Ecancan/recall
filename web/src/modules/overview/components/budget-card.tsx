import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Meta } from "@/components/shared"
import { Bars } from "./bars"
import { num } from "@/lib/format"
import type { Overview } from "@/lib/types"

export function BudgetCard({ ov }: { ov: Overview }) {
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
