import { Card } from "@/components/ui/card"

export function Stat({ label, value, note }: { label: string; value: string; note: React.ReactNode }) {
  return (
    <Card size="sm" className="gap-1 px-4">
      <div className="text-sm text-muted-foreground">{label}</div>
      <div className="font-mono text-2xl font-medium tracking-tight tabular-nums">{value}</div>
      <div className="text-xs text-muted-foreground">{note}</div>
    </Card>
  )
}
