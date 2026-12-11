import { useEffect, useState } from "react"

// Fetches JSON for `url`; data is only returned for the URL it was fetched with, so a
// changed URL never shows the previous response.
export function useJSON<T>(url: string | null) {
  const [state, setState] = useState<{ url: string; data: T | null; error: string | null } | null>(null)
  useEffect(() => {
    if (!url) return
    const ctl = new AbortController()
    fetch(url, { signal: ctl.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status} ${r.statusText}`))))
      .then((data: T) => setState({ url, data, error: null }))
      .catch((e) => e.name !== "AbortError" && setState({ url, data: null, error: String(e.message ?? e) }))
    return () => ctl.abort()
  }, [url])
  const current = state && state.url === url ? state : null
  return { data: current?.data ?? null, error: current?.error ?? null }
}
