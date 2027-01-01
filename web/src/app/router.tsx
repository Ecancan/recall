import { createBrowserRouter } from "react-router"

import { RootLayout } from "./root-layout"
import { RouteError } from "./route-error"

// Each module is its own chunk, so recharts only loads with the overview.
export const router = createBrowserRouter([
  {
    path: "/",
    Component: RootLayout,
    ErrorBoundary: RouteError,
    HydrateFallback: () => null,
    children: [
      {
        ErrorBoundary: RouteError,
        children: [
          { index: true, lazy: async () => ({ Component: (await import("@/modules/overview/overview-page")).OverviewPage }) },
          {
            path: "records",
            lazy: async () => ({ Component: (await import("@/modules/records/records-page")).RecordsPage }),
            children: [{ path: ":id", lazy: async () => ({ Component: (await import("@/modules/records/record-sheet")).RecordSheet }) }],
          },
          { path: "sessions", lazy: async () => ({ Component: (await import("@/modules/sessions/sessions-page")).SessionsPage }) },
          { path: "queries", lazy: async () => ({ Component: (await import("@/modules/queries/queries-page")).QueriesPage }) },
          // unknown paths 404 inside the layout, so the sidebar stays
          { path: "*", loader: () => { throw new Response("", { status: 404, statusText: "Not Found" }) } },
        ],
      },
    ],
  },
])
