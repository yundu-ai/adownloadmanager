import { HeadContent, Scripts } from "@tanstack/react-router"
import type { ReactNode } from "react"

import type { Locale } from "@/lib/i18n/resources"

export function RootDocument({ locale, children }: { locale: Locale; children: ReactNode }) {
  return (
    <html lang={locale} suppressHydrationWarning>
      <head>
        <HeadContent />
      </head>
      <body>
        {children}
        <Scripts />
      </body>
    </html>
  )
}
