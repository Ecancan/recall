import { cn } from "@/lib/utils"

export function Keycap({ children }: { children: React.ReactNode }) {
  return <kbd className="rounded border border-border bg-muted px-1.5 font-mono text-[11px] leading-5 text-muted-foreground">{children}</kbd>
}

export function Meta({ label, children, mono, className }: { label: string; children: React.ReactNode; mono?: boolean; className?: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className={cn("text-sm break-words", mono && "font-mono text-xs tabular-nums", className)}>{children || "—"}</dd>
    </div>
  )
}

export function Empty({ children }: { children: React.ReactNode }) {
  return <p className="py-6 text-center text-sm text-muted-foreground">{children}</p>
}

export function PageHeader({ title, description }: { title: string; description: React.ReactNode }) {
  return (
    <header className="flex flex-col gap-1">
      <h1 className="text-lg font-medium tracking-tight">{title}</h1>
      <p className="text-sm text-muted-foreground">{description}</p>
    </header>
  )
}
