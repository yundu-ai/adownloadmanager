import { SlidersHorizontalIcon } from "@phosphor-icons/react"

import type { PluginSettingsSchema } from "@adm/plugin-contract"

import { useI18n } from "../../lib/i18n/context"
import { Badge } from "../ui/badge"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "../ui/empty"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "../ui/table"

export function SettingsSchemaPreview({ schema }: { schema: PluginSettingsSchema | null }) {
  const { t } = useI18n()
  const entries = schema?.properties ? Object.entries(schema.properties) : []

  if (entries.length === 0) {
    return (
      <Empty className="border border-dashed py-8">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <SlidersHorizontalIcon weight="duotone" />
          </EmptyMedia>
          <EmptyTitle>{t.plugins.detail.settingsTitle}</EmptyTitle>
          <EmptyDescription>{t.plugins.detail.settingsEmpty}</EmptyDescription>
        </EmptyHeader>
      </Empty>
    )
  }

  return (
    <div className="overflow-hidden rounded-lg border border-border">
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
              <TableCell className="align-top">
                <div className="flex flex-col gap-0.5">
                  <span className="flex items-center gap-1.5 text-sm font-medium text-foreground">
                    <SlidersHorizontalIcon className="size-3.5 text-primary" weight="duotone" />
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
              <TableCell className="align-top font-mono text-xs">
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
