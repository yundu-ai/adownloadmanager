import { CheckCircleIcon } from "@phosphor-icons/react/dist/icons/CheckCircle"
import { ClockIcon } from "@phosphor-icons/react/dist/icons/Clock"
import { PackageIcon } from "@phosphor-icons/react/dist/icons/Package"
import { ShieldWarningIcon } from "@phosphor-icons/react/dist/icons/ShieldWarning"
import { XCircleIcon } from "@phosphor-icons/react/dist/icons/XCircle"
import { useState } from "react"
import { useTranslation } from "react-i18next"

import type { PendingReviewItem } from "@adm/db"
import type { RegistryPluginSummary } from "@adm/plugin-contract"

import { TransitionLink } from "@/components/common/motion/transition-link"
import { PermissionDetailsList, RiskBadge, RuntimeBadge } from "@/components/common/plugins/permission-badges"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
import { reviewPluginVersionFn } from "@/server/fns"

interface ReviewQueuePanelProps {
  myPlugins: RegistryPluginSummary[]
  pendingReviews: PendingReviewItem[]
  canModerate: boolean
  onModerated: () => Promise<void>
}

export function ReviewQueuePanel({ myPlugins, pendingReviews, canModerate, onModerated }: ReviewQueuePanelProps) {
  const { t } = useTranslation("submit")
  const [busyId, setBusyId] = useState<string | null>(null)
  const [notesById, setNotesById] = useState<Record<string, string>>({})
  const [feedback, setFeedback] = useState<string | null>(null)

  async function handleDecision(versionId: string, decision: "approved" | "rejected") {
    setBusyId(versionId)
    setFeedback(null)
    try {
      const result = await reviewPluginVersionFn({
        data: {
          versionId,
          decision,
          notes: notesById[versionId]?.trim() || undefined,
        },
      })
      setFeedback(`Updated ${result.pluginId} v${result.version} -> ${result.decision}`)
      await onModerated()
    } catch (error) {
      setFeedback(error instanceof Error ? error.message : "Moderation failed.")
    } finally {
      setBusyId(null)
    }
  }

  return (
    <div className="flex flex-col gap-6">
      <Card>
        <CardHeader>
          <CardTitle>{t("myPluginsTitle")}</CardTitle>
        </CardHeader>
        <CardContent>
          {myPlugins.length === 0 ? (
            <Empty className="border border-dashed py-8">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <PackageIcon weight="duotone" />
                </EmptyMedia>
                <EmptyTitle>{t("myPluginsTitle")}</EmptyTitle>
                <EmptyDescription>{t("myPluginsEmpty")}</EmptyDescription>
              </EmptyHeader>
            </Empty>
          ) : (
            <div className="flex flex-col gap-3">
              {myPlugins.map((plugin) => (
                <div
                  key={plugin.id}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border bg-muted/30 px-4 py-3"
                >
                  <div className="flex min-w-0 flex-col gap-0.5">
                    <TransitionLink
                      to="/plugins/$pluginId"
                      params={{ pluginId: plugin.id }}
                      transitionType="nav-forward"
                      className="text-sm font-semibold text-foreground hover:text-primary"
                    >
                      {plugin.name}
                    </TransitionLink>
                    <span className="font-mono text-xs text-muted-foreground">
                      {plugin.id} · v{plugin.latestVersion}
                    </span>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <RuntimeBadge runtime={plugin.runtime} />
                    <RiskBadge riskLevel={plugin.riskLevel} />
                    <Badge variant="outline" className="font-mono">
                      <ClockIcon data-icon="inline-start" />
                      {plugin.status}
                    </Badge>
                  </div>
                </div>
              ))}
            </div>
          )}
        </CardContent>
      </Card>

      {canModerate ? (
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <ShieldWarningIcon className="size-4 text-status-warn" weight="duotone" />
              <span>
                {t("reviewQueueTitle")} ({pendingReviews.length})
              </span>
            </CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            {feedback ? (
              <Alert>
                <CheckCircleIcon weight="duotone" className="text-status-ok" />
                <AlertDescription>{feedback}</AlertDescription>
              </Alert>
            ) : null}

            {pendingReviews.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t("reviewQueueEmpty")}</p>
            ) : (
              <div className="flex flex-col gap-4">
                {pendingReviews.map((item) => {
                  const isBusy = busyId === item.versionId
                  return (
                    <div
                      key={item.versionId}
                      className="flex flex-col gap-3 rounded-lg border border-border bg-muted/20 p-4"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex flex-col gap-0.5">
                          <span className="text-sm font-semibold text-foreground">
                            {item.pluginName}{" "}
                            <span className="font-mono text-xs font-normal text-muted-foreground">
                              ({item.pluginId} v{item.version})
                            </span>
                          </span>
                          <span className="font-mono text-xs text-muted-foreground">
                            by {item.author} · SHA-256: {item.sha256.slice(0, 16)}…
                          </span>
                        </div>
                        <RuntimeBadge runtime={item.runtime} />
                      </div>

                      <PermissionDetailsList report={item.riskReport} />

                      <div className="flex flex-wrap gap-2">
                        <Input
                          type="text"
                          value={notesById[item.versionId] ?? ""}
                          onChange={(event) =>
                            setNotesById((prev) => ({
                              ...prev,
                              [item.versionId]: event.target.value,
                            }))
                          }
                          placeholder="Optional review note..."
                          className="min-w-[min(100%,14rem)] flex-1"
                        />
                        <Button
                          size="sm"
                          disabled={isBusy}
                          onClick={() => void handleDecision(item.versionId, "approved")}
                        >
                          {isBusy ? <Spinner data-icon="inline-start" /> : <CheckCircleIcon data-icon="inline-start" />}
                          {t("approveBtn")}
                        </Button>
                        <Button
                          size="sm"
                          variant="destructive"
                          disabled={isBusy}
                          onClick={() => void handleDecision(item.versionId, "rejected")}
                        >
                          <XCircleIcon data-icon="inline-start" />
                          {t("rejectBtn")}
                        </Button>
                      </div>
                    </div>
                  )
                })}
              </div>
            )}
          </CardContent>
        </Card>
      ) : null}
    </div>
  )
}
