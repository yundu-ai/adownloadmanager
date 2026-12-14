import { useTranslation } from "react-i18next"

import { Card, CardContent, CardFooter, CardHeader } from "@/components/ui/card"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"

export function HubPendingView() {
  const { t } = useTranslation(["plugins", "common"])

  return (
    <div
      className="flex flex-col gap-8 py-[clamp(2.5rem,1.5rem+2.5vw,4rem)]"
      aria-busy="true"
      aria-live="polite"
    >
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div className="flex flex-col gap-2.5">
          <div className="inline-flex w-fit items-center gap-2 rounded-full border border-primary/30 bg-primary/10 px-3 py-1 font-mono text-xs text-primary">
            <Spinner className="size-3.5" />
            <span>{t("plugins:loadingHub", { defaultValue: t("common:loading.fetchingData") })}</span>
          </div>
          <Skeleton className="h-9 w-56" />
          <Skeleton className="h-4 w-full max-w-xl" />
        </div>
        <div className="flex flex-wrap gap-2">
          <Skeleton className="h-8 w-28" />
          <Skeleton className="h-8 w-32" />
          <Skeleton className="h-8 w-28" />
        </div>
      </div>

      <Card>
        <CardContent className="flex flex-col gap-3 pbs-4">
          <Skeleton className="h-9 w-full" />
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,14rem),1fr))] gap-2.5">
            {[0, 1, 2, 3].map((i) => (
              <Skeleton key={i} className="h-9 w-full" />
            ))}
          </div>
        </CardContent>
      </Card>

      <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,26rem),1fr))] gap-4">
        {[0, 1, 2, 3].map((i) => (
          <Card key={i}>
            <CardHeader className="flex flex-col gap-2">
              <Skeleton className="h-5 w-44" />
              <Skeleton className="h-3.5 w-36" />
              <Skeleton className="h-4 w-full" />
            </CardHeader>
            <CardContent className="flex gap-2">
              <Skeleton className="h-5 w-24" />
              <Skeleton className="h-5 w-28" />
            </CardContent>
            <CardFooter className="flex justify-between pbs-3">
              <Skeleton className="h-3.5 w-24" />
              <Skeleton className="h-3.5 w-20" />
            </CardFooter>
          </Card>
        ))}
      </div>
    </div>
  )
}
