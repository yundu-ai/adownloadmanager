import { useTranslation } from "react-i18next"

import { Card, CardContent, CardFooter, CardHeader } from "@/components/ui/card"
import { ShineBorder } from "@/components/ui/shine-border"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"

export function DownloadPendingView() {
  const { t } = useTranslation(["download", "common"])

  return (
    <div
      className="flex flex-col gap-10 py-[clamp(2.5rem,1.5rem+2.5vw,4rem)]"
      aria-busy="true"
      aria-live="polite"
    >
      <div className="flex flex-col gap-3">
        <div className="inline-flex w-fit items-center gap-2 rounded-full border border-primary/30 bg-primary/10 px-3 py-1 font-mono text-xs text-primary">
          <Spinner className="size-3.5" />
          <span>{t("download:loadingRelease", { defaultValue: t("common:loading.fetchingData") })}</span>
        </div>
        <Skeleton className="h-9 w-56" />
        <Skeleton className="h-4 w-full max-w-2xl" />
      </div>

      <Card className="relative overflow-clip border-primary/30">
        <ShineBorder />
        <CardHeader className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex flex-col gap-2">
            <Skeleton className="h-3.5 w-36" />
            <Skeleton className="h-6 w-52" />
            <Skeleton className="h-3.5 w-64" />
          </div>
          <div className="flex flex-wrap gap-3">
            <Skeleton className="h-10 w-40" />
            <Skeleton className="h-10 w-44" />
          </div>
        </CardHeader>
      </Card>

      <section className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <Skeleton className="h-6 w-44" />
          <Skeleton className="h-8 w-44" />
        </div>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,22rem),1fr))] gap-4">
          {[0, 1, 2, 3, 4, 5].map((index) => (
            <Card key={index}>
              <CardHeader className="flex flex-col gap-2">
                <div className="flex items-center justify-between">
                  <Skeleton className="h-4 w-36" />
                  <Skeleton className="h-5 w-14" />
                </div>
                <Skeleton className="h-3.5 w-48" />
              </CardHeader>
              <CardFooter className="flex items-center justify-between">
                <Skeleton className="h-3.5 w-16" />
                <Skeleton className="h-3.5 w-20" />
              </CardFooter>
            </Card>
          ))}
        </div>
      </section>

      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,24rem),1fr))] gap-6">
        {[0, 1].map((index) => (
          <Card key={index}>
            <CardHeader className="flex flex-col gap-2">
              <Skeleton className="h-5 w-48" />
              <Skeleton className="h-4 w-full" />
            </CardHeader>
            <CardContent className="flex flex-col gap-3">
              <Skeleton className="h-20 w-full" />
            </CardContent>
          </Card>
        ))}
      </div>
    </div>
  )
}
