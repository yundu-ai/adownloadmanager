import { ArrowRightIcon } from "@phosphor-icons/react/dist/icons/ArrowRight"
import { Link } from "@tanstack/react-router"
import { useTranslation } from "react-i18next"

import { Button } from "@/components/ui/button"

interface FaqItem {
  q: string
  a: string
}

export function FaqSection() {
  const { t } = useTranslation("home")
  const rawFaqs = t("faqs", { returnObjects: true })
  const faqs = Array.isArray(rawFaqs) ? (rawFaqs as FaqItem[]) : []

  return (
    <section
      id="questions"
      aria-labelledby="questions-h"
      className="full-width border-bs border-border bg-card/35 py-[var(--space-section)]"
    >
      <div className="flex flex-wrap items-start gap-10">
        <div className="flex basis-72 grow flex-col items-start gap-3">
          <h2
            id="questions-h"
            className="font-display text-[length:var(--text-section)] leading-tight font-semibold tracking-tight"
          >
            {t("faqTitle")}
          </h2>
          <p className="text-sm leading-relaxed text-muted-foreground">{t("faqLead")}</p>
          <Button variant="link" className="h-auto px-0" render={<Link to="/docs" />} nativeButton={false}>
            {t("faqLink")}
            <ArrowRightIcon data-icon="inline-end" />
          </Button>
        </div>

        <div className="flex basis-0 grow-[999] [min-inline-size:min(100%,54%)] flex-col divide-y divide-border border-y border-border">
          {faqs.map((item) => (
            <div key={item.q} className="flex flex-col gap-2 py-5">
              <h3 className="text-base font-semibold text-foreground">{item.q}</h3>
              <p className="text-sm leading-relaxed text-muted-foreground">{item.a}</p>
            </div>
          ))}
        </div>
      </div>
    </section>
  )
}
