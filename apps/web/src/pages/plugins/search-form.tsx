import { MagnifyingGlassIcon } from "@phosphor-icons/react/dist/icons/MagnifyingGlass"
import { useTranslation } from "react-i18next"

import { Button } from "@/components/ui/button"
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group"
import { pluginHubActions, pluginHubSelectors, usePluginHubStore } from "@/stores/plugins"

interface SearchFormProps {
  committedQuery?: string
  onSubmitQuery: (query: string | undefined) => void
}

/**
 * Isolated search input subscribed to `queryDraft` so keystrokes never
 * re-render the parent HubPage, Select filters, or plugin card grid.
 */
export function PluginSearchForm({ committedQuery, onSubmitQuery }: SearchFormProps) {
  const { t } = useTranslation("plugins")
  const queryDraft = usePluginHubStore(pluginHubSelectors.queryDraft)
  const queryInput = queryDraft ?? committedQuery ?? ""

  function handleSubmit(event: React.FormEvent) {
    event.preventDefault()
    const trimmed = queryInput.trim() || undefined
    pluginHubActions.setQueryDraft(null)
    onSubmitQuery(trimmed)
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-wrap gap-2.5">
      <InputGroup className="min-w-[min(100%,18rem)] flex-1">
        <InputGroupAddon align="inline-start">
          <MagnifyingGlassIcon />
        </InputGroupAddon>
        <InputGroupInput
          type="search"
          value={queryInput}
          onChange={(event) => pluginHubActions.setQueryDraft(event.target.value)}
          placeholder={t("searchPlaceholder")}
        />
      </InputGroup>
      <Button type="submit">{t("searchAction")}</Button>
    </form>
  )
}
