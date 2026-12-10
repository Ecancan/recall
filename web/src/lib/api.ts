import { useEffect, useState } from "react"

export function useJSON<T>(url: string | null) {
  const [data, setData] = useState<T | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (!url) return setData(null)
    const ctl = new AbortController()
    setError(null)
    fetch(url, { signal: ctl.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status} ${r.statusText}`))))
      .then(setData)
      .catch((e) => e.name !== "AbortError" && setError(String(e.message ?? e)))
    return () => ctl.abort()
  }, [url])
  return { data, error }
}
