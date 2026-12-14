import { useTranslation } from "react-i18next"

import { Card, CardContent, CardHeader } from "@/components/ui/card"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"

export function DetailPendingView() {
  const { t } = useTranslation(["plugins", "common"])

  return (
    <div
      className="flex flex-col gap-8 py-[clamp(2rem,1.5rem+2vw,3.5rem)]"
      aria-busy="true"
      aria-live="polite"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Skeleton className="h-8 w-36" />
        <div className="inline-flex items-center gap-2 font-mono text-xs text-primary">
          <Spinner className="size-3.5" />
          <span>{t("plugins:loadingDetail", { defaultValue: t("common:loading.fetchingData") })}</span>
        </div>
      </div>

      <Card>
        <CardContent className="flex flex-wrap justify-between gap-6 pbs-6">
          <div className="flex basis-0 grow-[999] [min-inline-size:min(100%,56%)] flex-col gap-3">
            <Skeleton className="h-8 w-64" />
            <Skeleton className="h-3.5 w-48" />
            <Skeleton className="h-4 w-full max-w-2xl" />
            <div className="flex gap-2 pbs-1">
              <Skeleton className="h-5 w-24" />
              <Skeleton className="h-5 w-28" />
              <Skeleton className="h-5 w-20" />
            </div>
          </div>
          <div className="flex basis-60 grow flex-col gap-2.5 sm:max-w-72">
            <Skeleton className="h-10 w-full" />
            <Skeleton className="h-9 w-full" />
          </div>
        </CardContent>
      </Card>

      <div className="flex flex-wrap items-start gap-6">
        <div className="flex basis-0 grow-[999] [min-inline-size:min(100%,58%)] flex-col gap-6">
          <Card>
            <CardHeader>
              <Skeleton className="h-5 w-48" />
            </CardHeader>
            <CardContent>
              <Skeleton className="h-24 w-full" />
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <Skeleton className="h-5 w-52" />
            </CardHeader>
            <CardContent>
              <Skeleton className="h-44 w-full" />
            </CardContent>
          </Card>
        </div>
        <aside className="flex basis-80 grow flex-col gap-6">
          <Card>
            <CardHeader>
              <Skeleton className="h-4 w-32" />
            </CardHeader>
            <CardContent className="flex flex-col gap-2">
              <Skeleton className="h-4 w-full" />
              <Skeleton className="h-4 w-5/6" />
              <Skeleton className="h-4 w-4/5" />
            </CardContent>
          </Card>
        </aside>
      </div>
    </div>
  )
}
