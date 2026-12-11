import { isRouteErrorResponse, Link, useRouteError } from "react-router"

import { buttonVariants } from "@/components/ui/button"

export function RouteError() {
  const error = useRouteError()
  const notFound = isRouteErrorResponse(error) && error.status === 404
  const message = isRouteErrorResponse(error) ? error.statusText : error instanceof Error ? error.message : String(error)
  return (
    <div className="flex flex-col items-start gap-3 px-4 py-16 md:px-6">
      <h1 className="text-lg font-medium">{notFound ? "Page not found" : "This page failed to load"}</h1>
      {!notFound && <p className="font-mono text-xs text-muted-foreground">{message}</p>}
      <Link to="/" className={buttonVariants({ variant: "outline", size: "sm" })}>Back to overview</Link>
    </div>
  )
}
