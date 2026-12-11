import { useSearchParams } from "react-router"

// URL search params as page state. Changing anything but `page` returns to the first page.
export function useSearchState() {
  const [params, setParams] = useSearchParams()
  const update = (patch: Record<string, string | null>) =>
    setParams((prev) => {
      const sp = new URLSearchParams(prev)
      for (const [k, v] of Object.entries(patch)) {
        if (v) sp.set(k, v)
        else sp.delete(k)
      }
      if (!("page" in patch)) sp.delete("page")
      return sp
    })
  const page = Math.max(0, Number(params.get("page")) || 0)
  const setPage = (p: number) => update({ page: p ? String(p) : null })
  return { params, update, page, setPage }
}
