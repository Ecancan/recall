import { useOutletContext } from "react-router"

import type { Overview } from "@/lib/types"

export type OverviewContext = { ov: Overview | null; error: string | null }

// The layout fetches /api/overview once and hands it to every page through the outlet.
export const useOverview = () => useOutletContext<OverviewContext>()
