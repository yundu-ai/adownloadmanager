import {
  CheckCircleIcon,
  CpuIcon,
  FileCodeIcon,
  FileJsIcon,
  FileTsIcon,
  GlobeIcon,
  ShieldCheckIcon,
  ShieldWarningIcon,
  TerminalWindowIcon,
} from "@phosphor-icons/react"

import type { PermissionRiskReport, PluginRuntime } from "@adm/plugin-contract"

import { useI18n } from "../../lib/i18n/context"
import { Alert, AlertDescription, AlertTitle } from "../ui/alert"
import { Badge } from "../ui/badge"

export function RuntimeBadge({ runtime }: { runtime: PluginRuntime }) {
  const labels: Record<PluginRuntime, string> = {
    declarative: "Declarative JSON",
    js: "JS Sandbox",
    ts: "TS (oxc + boa)",
    wasm: "Wasm WIT",
  }

  return (
    <Badge variant="secondary" className="font-mono">
      {runtime === "wasm" ? (
        <CpuIcon data-icon="inline-start" weight="duotone" />
      ) : runtime === "ts" ? (
        <FileTsIcon data-icon="inline-start" weight="duotone" />
      ) : runtime === "js" ? (
        <FileJsIcon data-icon="inline-start" weight="duotone" />
      ) : (
        <FileCodeIcon data-icon="inline-start" weight="duotone" />
      )}
      {labels[runtime]}
    </Badge>
  )
}

export function RiskBadge({ riskLevel }: { riskLevel: "safe" | "review_required" }) {
  const { t } = useI18n()
  if (riskLevel === "safe") {
    return (
      <Badge variant="outline">
        <ShieldCheckIcon data-icon="inline-start" weight="duotone" className="text-status-ok" />
        {t.plugins.safeBadge}
      </Badge>
    )
  }
  return (
    <Badge variant="outline">
      <ShieldWarningIcon data-icon="inline-start" weight="duotone" className="text-status-warn" />
      {t.plugins.reviewBadge}
    </Badge>
  )
}

export function PermissionDetailsList({ report }: { report: PermissionRiskReport }) {
  const { t } = useI18n()

  if (report.findings.length === 0) {
    return (
      <Alert>
        <CheckCircleIcon weight="duotone" className="text-status-ok" />
        <AlertTitle>{t.plugins.safeBadge}</AlertTitle>
        <AlertDescription>{t.plugins.detail.permissionsSafe}</AlertDescription>
      </Alert>
    )
  }

  return (
    <div className="flex flex-col gap-3">
      {report.findings.map((finding) => (
        <Alert key={`${finding.category}-${finding.scope.join(",")}`}>
          {finding.category === "network" ? (
            <GlobeIcon weight="duotone" className="text-status-warn" />
          ) : (
            <TerminalWindowIcon weight="duotone" className="text-status-warn" />
          )}
          <AlertTitle className="flex flex-wrap items-center gap-2 font-mono text-xs uppercase">
            <span>{finding.category}</span>
            {finding.scope.map((item) => (
              <Badge key={item} variant="secondary" className="font-mono normal-case">
                {item}
              </Badge>
            ))}
          </AlertTitle>
          <AlertDescription>{finding.reason}</AlertDescription>
        </Alert>
      ))}
    </div>
  )
}
