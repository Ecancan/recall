import { useCallback, useEffect, useState } from "react"

import { useJSON } from "@/lib/api"
import type { Overview, View } from "@/lib/types"
import { Sidebar } from "@/features/sidebar/sidebar"
import { OverviewView } from "@/features/overview/overview-view"
import { RecordsView } from "@/features/records/records-view"
import { QueriesView } from "@/features/queries/queries-view"
import { DocSheet } from "@/features/doc-sheet/doc-sheet"
import { Empty } from "@/components/shared"

export default function App() {
  const [view, setView] = useState<View>("overview")
  const [kind, setKind] = useState("")
  const [project, setProject] = useState("")
  const [openId, setOpenId] = useState<string | null>(null)
  const [searchSeed, setSearchSeed] = useState("")

  const { data: ov, error } = useJSON<Overview>("/api/overview")

  // Jump to Records pre-searched
  const openWithSearch = useCallback((q: string) => {
    setSearchSeed(q)
    setView("records")
  }, [])

  useEffect(() => {
    if (searchSeed) {
      // let RecordsView mount first
      const t = setTimeout(() => setSearchSeed(""), 0)
      return () => clearTimeout(t)
    }
  }, [searchSeed])

  const clearFilters = useCallback(() => { setKind(""); setProject("") }, [])
  const filter = useCallback((k: "kind" | "project", v: string) => { if (k === "kind") setKind(v); else setProject(v) }, [])

  return (
    <div className="flex min-h-svh">
      <Sidebar view={view} ov={ov ?? null} kind={kind} project={project} onNavigate={setView} onFilter={filter} />
      <main className="min-w-0 flex-1">
        <div className="mx-auto flex w-full max-w-6xl flex-col gap-4 px-4 py-6 md:px-6 lg:py-8">
          <header className="flex flex-col gap-1">
            <h1 className="text-lg font-medium tracking-tight">
              {view === "overview" ? "Overview" : view === "records" ? "Records" : "Queries"}
            </h1>
            <p className="text-sm text-muted-foreground">
              {view === "overview" && "Index and usage at a glance"}
              {view === "records" && "Every stored record, searchable"}
              {view === "queries" && "Request log, newest first"}
            </p>
          </header>
          {error ? (
            <p className="py-12 text-center text-sm text-destructive">{error}</p>
          ) : !ov ? (
            <Empty>Loading…</Empty>
          ) : view === "overview" ? (
            <OverviewView ov={ov} onOpen={setOpenId} onSearch={openWithSearch} onFilter={filter} />
          ) : view === "records" ? (
            <RecordsView
              kind={kind}
              project={project}
              onOpen={setOpenId}
              onNavigate={setView}
              onClearFilters={clearFilters}
              seedQuery={searchSeed}
            />
          ) : (
            <QueriesView />
          )}
        </div>
      </main>
      <DocSheet id={openId} onClose={() => setOpenId(null)} />
    </div>
  )
}
