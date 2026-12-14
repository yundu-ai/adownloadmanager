import { GithubLogoIcon } from "@phosphor-icons/react/dist/icons/GithubLogo"
import { WarningIcon } from "@phosphor-icons/react/dist/icons/Warning"
import { WrenchIcon } from "@phosphor-icons/react/dist/icons/Wrench"
import { useRouter } from "@tanstack/react-router"
import { useState } from "react"
import { useTranslation } from "react-i18next"

import { PageTransition } from "@/components/common/motion/page-transition"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Spinner } from "@/components/ui/spinner"
import type { DeveloperDashboardPayload } from "@/server/fns"

import { ReviewQueuePanel } from "./review-queue-panel"
import { UploadCard } from "./upload-card"

interface SubmitPluginPageProps {
  data: DeveloperDashboardPayload
  authError?: string
}

export function SubmitPluginPage({ data, authError }: SubmitPluginPageProps) {
  const { t } = useTranslation("submit")
  const router = useRouter()
  const [devLoggingIn, setDevLoggingIn] = useState(false)

  async function handleDevLogin() {
    setDevLoggingIn(true)
    try {
      const resp = await fetch("/api/auth/dev-login", { method: "POST" })
      if (resp.ok) {
        await router.invalidate()
      }
    } finally {
      setDevLoggingIn(false)
    }
  }

  const user = data.auth.user

  return (
    <PageTransition mode="lateral">
      <div className="flex flex-col gap-8 py-[clamp(2.5rem,1.5rem+2.5vw,4rem)]">
        <div className="flex flex-col gap-2">
          <h1 className="font-display text-[length:var(--text-page)] leading-tight font-semibold tracking-tight">
            {t("title")}
          </h1>
          <p className="max-w-3xl text-sm leading-relaxed text-muted-foreground">{t("subtitle")}</p>
        </div>

        {authError ? (
          <Alert variant="destructive">
            <WarningIcon weight="duotone" />
            <AlertTitle>Authentication notice: {authError}</AlertTitle>
            {authError === "github_oauth_not_configured" ? (
              <AlertDescription>{t("oauthNotConfigured")}</AlertDescription>
            ) : null}
          </Alert>
        ) : null}

        {!user ? (
          <Card>
            <CardHeader>
              <CardTitle>{t("signInPromptTitle")}</CardTitle>
              <CardDescription>{t("signInPromptDesc")}</CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-4">
              {!data.auth.oauthConfigured ? (
                <Alert>
                  <WarningIcon weight="duotone" />
                  <AlertDescription>{t("oauthNotConfigured")}</AlertDescription>
                </Alert>
              ) : null}

              <div className="flex flex-wrap items-center gap-3">
                <Button size="lg" render={<a href="/api/auth/github?returnTo=/submit" />} nativeButton={false}>
                  <GithubLogoIcon data-icon="inline-start" weight="fill" />
                  {t("signInGitHub")}
                </Button>

                {data.auth.localDevAuthAvailable ? (
                  <Button size="lg" variant="outline" disabled={devLoggingIn} onClick={() => void handleDevLogin()}>
                    {devLoggingIn ? <Spinner data-icon="inline-start" /> : <WrenchIcon data-icon="inline-start" />}
                    {t("devLoginBtn")}
                  </Button>
                ) : null}
              </div>
            </CardContent>
          </Card>
        ) : (
          <div className="flex flex-col gap-8">
            <UploadCard
              user={user}
              onUploaded={async () => {
                await router.invalidate()
              }}
            />

            <ReviewQueuePanel
              myPlugins={data.myPlugins}
              pendingReviews={data.pendingReviews}
              canModerate={user.role === "admin" || user.role === "reviewer"}
              onModerated={async () => {
                await router.invalidate()
              }}
            />
          </div>
        )}
      </div>
    </PageTransition>
  )
}
