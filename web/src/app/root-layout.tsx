import { Suspense, useEffect, useRef, useState } from "react"
import { NavLink, Outlet, useLocation, useNavigate, useSearchParams } from "react-router"
import { Search } from "lucide-react"

import { Input } from "@/components/ui/input"
import { Empty, Keycap } from "@/components/shared"
import { useJSON } from "@/lib/api"
import type { Overview } from "@/lib/types"
import { cn } from "@/lib/utils"
import { NAV } from "@/modules/shell/nav"
import { Sidebar } from "@/modules/shell/sidebar"
import { ThemeSwitch } from "@/modules/shell/theme-switch"
import type { OverviewContext } from "./use-overview"

export function RootLayout() {
  const { data: ov, error } = useJSON<Overview>("/api/overview")
  const context: OverviewContext = { ov, error }
  return (
    <div className="flex min-h-svh">
      <Sidebar ov={ov} />
      <main className="min-w-0 flex-1">
        <TopBar />
        <div className="mx-auto flex w-full max-w-6xl flex-col gap-4 px-4 py-6 md:px-6 lg:py-8">
          <Suspense fallback={<Empty>Loading…</Empty>}>
            <Outlet context={context} />
          </Suspense>
        </div>
      </main>
    </div>
  )
}

function TopBar() {
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const [params] = useSearchParams()
  const urlQ = pathname.startsWith("/records") ? (params.get("q") ?? "") : ""
  const input = useRef<HTMLInputElement>(null)

  // ⌘K / Ctrl+K or "/" focuses search from anywhere
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && e.target.closest("input, textarea, [contenteditable]")
      if ((e.key === "k" && (e.metaKey || e.ctrlKey)) || (e.key === "/" && !typing)) {
        e.preventDefault()
        input.current?.focus()
      }
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
  }, [])

  return (
    <header className="sticky top-0 z-10 flex min-h-14 flex-wrap items-center gap-x-3 gap-y-2 border-b py-2 sm:flex-nowrap bg-background/95 px-4 backdrop-blur md:px-6">
      <nav className="flex gap-1 lg:hidden" aria-label="Sections">
        {NAV.map((n) => (
          <NavLink key={n.to} to={n.to} end={n.end} className={({ isActive }) => cn("rounded-md px-2 py-1 text-sm transition-colors hover:bg-accent", isActive ? "bg-accent text-foreground" : "text-muted-foreground")}>
            {n.label}
          </NavLink>
        ))}
      </nav>
      {/* keyed so the box resets whenever the URL query changes */}
      <SearchForm key={urlQ} initial={urlQ} inputRef={input} onSearch={(q) => navigate(`/records${q ? `?${new URLSearchParams({ q })}` : ""}`)} />
      <ThemeSwitch />
    </header>
  )
}

function SearchForm({ initial, inputRef, onSearch }: { initial: string; inputRef: React.RefObject<HTMLInputElement | null>; onSearch: (q: string) => void }) {
  const [q, setQ] = useState(initial)
  return (
    <form
      role="search"
      className="relative order-last w-full sm:order-none sm:ml-auto sm:max-w-sm"
      onSubmit={(e) => {
        e.preventDefault()
        onSearch(q.trim())
      }}
    >
      <Search strokeWidth={1.5} className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
      <Input ref={inputRef} value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search records" aria-label="Search records" className="pr-12 pl-8 text-sm" />
      <span className="pointer-events-none absolute top-1/2 right-2 hidden -translate-y-1/2 sm:block"><Keycap>⌘K</Keycap></span>
    </form>
  )
}
