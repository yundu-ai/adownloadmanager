import { CheckIcon } from "@phosphor-icons/react/dist/icons/Check"
import { CopyIcon } from "@phosphor-icons/react/dist/icons/Copy"
import { cn } from "cn"
import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"

interface CodeBlockProps {
  code: string
  language?: string
  className?: string
  maxHeightClass?: string
}

async function copyText(text: string): Promise<boolean> {
  if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text)
      return true
    } catch {
      // Fallback below for restricted clipboard contexts
    }
  }
  if (typeof document === "undefined") {
    return false
  }
  const textarea = document.createElement("textarea")
  textarea.value = text
  textarea.setAttribute("readonly", "")
  textarea.style.position = "fixed"
  textarea.style.opacity = "0"
  document.body.appendChild(textarea)
  textarea.select()
  let copied = false
  try {
    copied = document.execCommand("copy")
  } catch {
    copied = false
  } finally {
    document.body.removeChild(textarea)
  }
  return copied
}

export function CodeBlock({ code, language, className, maxHeightClass }: CodeBlockProps) {
  const { t } = useTranslation("common")
  const [copied, setCopied] = useState(false)
  const timerRef = useRef<number | null>(null)

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current)
      }
    }
  }, [])

  async function handleCopy() {
    const ok = await copyText(code)
    if (!ok) {
      return
    }
    setCopied(true)
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current)
    }
    timerRef.current = window.setTimeout(() => {
      setCopied(false)
      timerRef.current = null
    }, 1800)
  }

  return (
    <div
      className={cn(
        "overflow-clip rounded-lg border border-terminal-border bg-terminal text-terminal-foreground",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 border-be border-terminal-border bg-background/50 px-3.5 py-1.5">
        <span className="font-mono text-[11px] font-medium tracking-wider text-terminal-muted uppercase">
          {language || "code"}
        </span>
        <button
          type="button"
          onClick={() => void handleCopy()}
          aria-label={copied ? t("codeBlock.copied") : t("codeBlock.copy")}
          data-copy-code=""
          className={cn(
            "inline-flex h-7 items-center gap-1.5 rounded-md border px-2 font-mono text-[11px] font-medium motion-safe:transition-colors motion-safe:duration-150",
            copied
              ? "border-primary/40 bg-primary/15 text-primary"
              : "border-terminal-border bg-terminal text-terminal-muted hover:border-foreground/25 hover:text-terminal-foreground",
          )}
        >
          {copied ? (
            <CheckIcon className="size-3.5 text-primary" weight="bold" aria-hidden="true" />
          ) : (
            <CopyIcon className="size-3.5" aria-hidden="true" />
          )}
          <span aria-live="polite">{copied ? t("codeBlock.copied") : t("codeBlock.copy")}</span>
        </button>
      </div>

      <pre
        className={cn(
          "overflow-x-auto p-4 font-mono text-xs leading-relaxed text-terminal-foreground",
          maxHeightClass && `${maxHeightClass} overflow-y-auto overscroll-contain`,
        )}
      >
        <code>{code}</code>
      </pre>
    </div>
  )
}
