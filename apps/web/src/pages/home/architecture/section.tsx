import { useTranslation } from "react-i18next"

import { PortableFilesCard } from "./portable-files-card"
import { RemuxTerminalCard } from "./remux-terminal-card"
import { SandboxPermissionsCard } from "./sandbox-permissions-card"
import { WorkStealingCard } from "./work-stealing-card"

interface SubsystemCardCopy {
  title: string
  body: string
}

const EMPTY_CARD: SubsystemCardCopy = { title: "", body: "" }

export function ArchitectureSection() {
  const { t } = useTranslation("home")
  const rawCards = t("cards", { returnObjects: true })
  const cards = Array.isArray(rawCards) ? (rawCards as SubsystemCardCopy[]) : []
  const c1 = cards[0] ?? EMPTY_CARD
  const c2 = cards[1] ?? EMPTY_CARD
  const c3 = cards[2] ?? EMPTY_CARD
  const c4 = cards[3] ?? EMPTY_CARD

  return (
    <section
      id="architecture"
      aria-labelledby="architecture-h"
      className="full-width border-bs border-border bg-card/35 py-[var(--space-section)]"
    >
      <div className="flex flex-col gap-8">
        <div className="max-w-2xl">
          <h2
            id="architecture-h"
            className="font-display text-[length:var(--text-section)] leading-tight font-semibold tracking-tight"
          >
            {t("engineTitle")} <span className="text-muted-foreground">{t("engineMuted")}</span>
          </h2>
        </div>

        <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,26rem),1fr))] gap-6">
          <WorkStealingCard title={c1.title} body={c1.body} />
          <RemuxTerminalCard title={c2.title} body={c2.body} />
          <SandboxPermissionsCard title={c3.title} body={c3.body} />
          <PortableFilesCard title={c4.title} body={c4.body} />
        </div>
      </div>
    </section>
  )
}
