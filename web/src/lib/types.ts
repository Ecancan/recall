export type Day = { day: string; searches: number; contexts: number; delivered: number; full_tokens: number }
export type Query = { ts: number; tool: string; kind: string; q: string; hits: number; out_tokens: number; full_tokens: number; cached: number; ms: number }
export type DocRef = { id: string; title: string; kind: string; project: string; tool?: string; tokens?: number; updated?: number; uses?: number; last_used?: number | null }
export type Overview = {
  docs: number; chunks: number; db_mb: number; searches: number; search_cache_hits: number; search_avg_ms: number
  contexts: number; tokens_delivered: number; tokens_if_full_notes: number; tokens_saved: number; saved_percent: number
  never_used: number; used_once_plus: number; tokens_total: number; last_update: number | null; added_7d: number
  vocab: number; events_total: number; first_event: number | null
  by_kind: Record<string, number>; by_project: Record<string, number>; by_tool: Record<string, number>; events_by_tool: Record<string, number>
  days: Day[]; recent_queries: Query[]; top_used: DocRef[]; recent_docs: DocRef[]; largest: DocRef[]
  top_queries: { q: string; n: number; hits: number; last: number; tools: string }[]
  zero_hit: { q: string; n: number; last: number }[]
}
export type Doc = {
  id: string; title: string; source: string; kind: string; project: string; tags: string; tool: string
  tokens: number; size: number; created: number; updated: number; uses: number; last_used: number | null
  snippet?: string; score?: number; coverage?: number; head?: string
}
export type FullDoc = Doc & { text: string; status: string; lang: string; replaces: string | null; chunks: { n: number; head: string; chars: number }[] }
export type View = "overview" | "records" | "queries"
