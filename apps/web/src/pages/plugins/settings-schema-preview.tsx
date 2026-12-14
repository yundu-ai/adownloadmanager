import { SlidersHorizontalIcon } from "@phosphor-icons/react/dist/icons/SlidersHorizontal"
import { useTranslation } from "react-i18next"

import type { PluginSettingsSchema } from "@adm/plugin-contract"

import { Badge } from "@/components/ui/badge"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"

export function SettingsSchemaPreview({ schema }: { schema: PluginSettingsSchema | null }) {
  const { t } = useTranslation("plugins")
  const entries = schema?.properties ? Object.entries(schema.properties) : []

  if (entries.length === 0) {
    return (
      <Empty className="border border-dashed py-8">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <SlidersHorizontalIcon weight="duotone" />
          </EmptyMedia>
          <EmptyTitle>{t("detail.settingsTitle")}</EmptyTitle>
          <EmptyDescription>{t("detail.settingsEmpty")}</EmptyDescription>
        </EmptyHeader>
      </Empty>
    )
  }

  return (
    <div className="overflow-x-auto rounded-lg border border-border">
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Key / Field</TableHead>
            <TableHead>Type</TableHead>
            <TableHead>Default</TableHead>
            <TableHead className="hidden sm:table-cell">Description</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {entries.map(([key, prop]) => (
            <TableRow key={key}>
              <TableCell className="align-top [overflow-wrap:anywhere]">
                <div className="flex flex-col gap-0.5">
                  <span className="flex items-center gap-1.5 text-sm font-medium text-foreground">
                    <SlidersHorizontalIcon className="size-3.5 shrink-0 text-primary" weight="duotone" />
                    {prop.title || key}
                  </span>
                  <code className="font-mono text-xs text-muted-foreground">{key}</code>
                </div>
              </TableCell>
              <TableCell className="align-top">
                <Badge variant="secondary" className="font-mono">
                  {Array.isArray(prop.type) ? prop.type.join(" | ") : (prop.type ?? "any")}
                </Badge>
              </TableCell>
              <TableCell className="align-top font-mono text-xs [overflow-wrap:anywhere]">
                {prop.default !== undefined ? JSON.stringify(prop.default) : "—"}
              </TableCell>
              <TableCell className="hidden align-top text-xs whitespace-normal text-muted-foreground sm:table-cell">
                {prop.description || "—"}
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  )
}
