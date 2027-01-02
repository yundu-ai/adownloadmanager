import { CheckCircleIcon } from "@phosphor-icons/react/dist/icons/CheckCircle"
import { CpuIcon } from "@phosphor-icons/react/dist/icons/Cpu"
import { FileCodeIcon } from "@phosphor-icons/react/dist/icons/FileCode"
import { FileJsIcon } from "@phosphor-icons/react/dist/icons/FileJs"
import { FileTsIcon } from "@phosphor-icons/react/dist/icons/FileTs"
import { GlobeIcon } from "@phosphor-icons/react/dist/icons/Globe"
import { ShieldCheckIcon } from "@phosphor-icons/react/dist/icons/ShieldCheck"
import { ShieldWarningIcon } from "@phosphor-icons/react/dist/icons/ShieldWarning"
import { TerminalWindowIcon } from "@phosphor-icons/react/dist/icons/TerminalWindow"
import { useTranslation } from "react-i18next"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import type { PermissionRiskReport, PluginRuntime } from "@adm/plugin-contract"

const RUNTIME_LABELS: Record<PluginRuntime, string> = {
  declarative: "Declarative JSON",
  js: "JS Sandbox",
  ts: "TS (oxc + boa)",
  wasm: "Wasm WIT",
  sidecar: "Sidecar (JSON-RPC)",
}

export function RuntimeBadge({ runtime }: { runtime: PluginRuntime }) {
  return (
    <Badge variant="secondary" className="font-mono">
      {runtime === "wasm" ? (
        <CpuIcon data-icon="inline-start" weight="duotone" />
      ) : runtime === "sidecar" ? (
        <TerminalWindowIcon data-icon="inline-start" weight="duotone" />
      ) : runtime === "ts" ? (
        <FileTsIcon data-icon="inline-start" weight="duotone" />
      ) : runtime === "js" ? (
        <FileJsIcon data-icon="inline-start" weight="duotone" />
      ) : (
        <FileCodeIcon data-icon="inline-start" weight="duotone" />
      )}
      {RUNTIME_LABELS[runtime]}
    </Badge>
  )
}

export function RiskBadge({ riskLevel }: { riskLevel: "safe" | "review_required" }) {
  const { t } = useTranslation("plugins")
  if (riskLevel === "safe") {
    return (
      <Badge variant="outline">
        <ShieldCheckIcon data-icon="inline-start" weight="duotone" className="text-status-ok" />
        {t("safeBadge")}
      </Badge>
    )
  }
  return (
    <Badge variant="outline">
      <ShieldWarningIcon data-icon="inline-start" weight="duotone" className="text-status-warn" />
      {t("reviewBadge")}
    </Badge>
  )
}

export function PermissionDetailsList({ report }: { report: PermissionRiskReport }) {
  const { t } = useTranslation("plugins")

  if (report.findings.length === 0) {
    return (
      <Alert>
        <CheckCircleIcon weight="duotone" className="text-status-ok" />
        <AlertTitle>{t("safeBadge")}</AlertTitle>
        <AlertDescription>{t("detail.permissionsSafe")}</AlertDescription>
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
