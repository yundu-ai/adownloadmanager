import { PlusIcon } from "@phosphor-icons/react"
import { Link } from "@tanstack/react-router"
import { cn } from "cn"
import { useState } from "react"

import { useI18n } from "../../lib/i18n/context"

export function FaqAccordion() {
  const { t } = useI18n()
  const [openIndex, setOpenIndex] = useState<number | null>(0)

  return (
    <section id="questions" className="border-t border-border">
      <div className="arch-frame arch-crosshair mx-auto max-w-[1320px] px-6 py-24 sm:px-10 sm:py-28">
        <div className="grid gap-10 lg:grid-cols-12">
          <div className="flex flex-col gap-3 lg:col-span-5">
            <h2 className="text-4xl font-medium tracking-[-0.04em] text-foreground sm:text-5xl">
              {t.home.faqTitle}
            </h2>
            <p className="max-w-xs text-sm leading-relaxed text-muted-foreground">
              {t.home.faqLead}
            </p>
            <div className="pt-1">
              <Link
                to="/docs"
                className="font-mono text-xs text-foreground underline underline-offset-4 hover:opacity-75"
              >
                {t.home.faqLink}
              </Link>
            </div>
          </div>

          <div className="flex flex-col border-t border-border lg:col-span-7">
            {t.home.faqs.map((item, idx) => {
              const isOpen = openIndex === idx
              return (
                <div key={item.q} className="border-b border-border">
                  <button
                    type="button"
                    aria-expanded={isOpen}
                    onClick={() => setOpenIndex((prev) => (prev === idx ? null : idx))}
                    className="flex w-full items-center justify-between gap-4 py-5 text-left text-base font-medium text-foreground transition-opacity hover:opacity-80"
                  >
                    <span>{item.q}</span>
                    <PlusIcon
                      className={cn(
                        "size-4 shrink-0 text-muted-foreground transition-transform duration-200",
                        isOpen ? "rotate-45 text-foreground" : "rotate-0",
                      )}
                    />
                  </button>
                  {isOpen ? (
                    <p className="pb-5 pr-8 text-sm leading-relaxed text-muted-foreground">
                      {item.a}
                    </p>
                  ) : null}
                </div>
              )
            })}
          </div>
        </div>
      </div>
    </section>
  )
}
