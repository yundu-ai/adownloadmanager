import { useTranslation } from "react-i18next"

import { Card, CardContent, CardHeader } from "@/components/ui/card"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"

export function SubmitPendingView() {
  const { t } = useTranslation(["submit", "common"])

  return (
    <div
      className="flex flex-col gap-8 py-[clamp(2.5rem,1.5rem+2.5vw,4rem)]"
      aria-busy="true"
      aria-live="polite"
    >
      <div className="flex flex-col gap-2.5">
        <div className="inline-flex w-fit items-center gap-2 rounded-full border border-primary/30 bg-primary/10 px-3 py-1 font-mono text-xs text-primary">
          <Spinner className="size-3.5" />
          <span>{t("submit:loadingDashboard", { defaultValue: t("common:loading.fetchingData") })}</span>
        </div>
        <Skeleton className="h-9 w-52" />
        <Skeleton className="h-4 w-full max-w-2xl" />
      </div>

      <Card>
        <CardHeader className="flex flex-col gap-2">
          <Skeleton className="h-6 w-56" />
          <Skeleton className="h-4 w-full max-w-lg" />
        </CardHeader>
        <CardContent className="flex flex-col gap-5">
          <Skeleton className="h-32 w-full rounded-xl" />
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,18rem),1fr))] gap-4">
            <Skeleton className="h-10 w-full" />
            <Skeleton className="h-10 w-full" />
          </div>
          <Skeleton className="h-24 w-full" />
        </CardContent>
      </Card>
    </div>
  )
}
