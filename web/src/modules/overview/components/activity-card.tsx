import { useMemo, useState } from "react"
import { Bar, BarChart, CartesianGrid, XAxis, YAxis } from "recharts"

import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { ChartContainer, ChartTooltip, ChartTooltipContent, type ChartConfig } from "@/components/ui/chart"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { num } from "@/lib/format"
import type { Day } from "@/lib/types"

const chartConfig = {
  searches: { label: "Searches", color: "var(--chart-3)" },
  contexts: { label: "Context deliveries", color: "var(--chart-1)" },
} satisfies ChartConfig

export function ActivityCard({ days }: { days: Day[] }) {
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
