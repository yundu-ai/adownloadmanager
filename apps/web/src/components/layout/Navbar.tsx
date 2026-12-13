import {
  GlobeIcon,
  ListIcon,
  MoonIcon,
  SignOutIcon,
  SunIcon,
  UploadSimpleIcon,
} from "@phosphor-icons/react"
import { Link, useRouter, useRouterState } from "@tanstack/react-router"
import { cn } from "cn"
import { useCallback, useState, useSyncExternalStore } from "react"

import { useI18n } from "../../lib/i18n/context"
import type { PublicUser } from "../../lib/server/auth"
import { Avatar, AvatarFallback, AvatarImage } from "../ui/avatar"
import { Button } from "../ui/button"
import { Separator } from "../ui/separator"
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "../ui/sheet"

interface NavbarProps {
  user: PublicUser | null
}

const themeListeners = new Set<() => void>()

function subscribeTheme(listener: () => void): () => void {
  themeListeners.add(listener)
  return () => {
    themeListeners.delete(listener)
  }
}

function getIsLightSnapshot(): boolean {
  if (typeof document === "undefined") {
    return false
  }
  return document.documentElement.classList.contains("light")
}

function getServerIsLightSnapshot(): boolean {
  return false
}

export function Navbar({ user }: NavbarProps) {
  const { locale, toggleLocale, t } = useI18n()
  const router = useRouter()
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  const [sheetOpen, setSheetOpen] = useState(false)
  const [signingOut, setSigningOut] = useState(false)
  const isLight = useSyncExternalStore(
    subscribeTheme,
    getIsLightSnapshot,
    getServerIsLightSnapshot,
  )

  const toggleTheme = useCallback(() => {
    const nextLight = !document.documentElement.classList.contains("light")
    document.documentElement.classList.toggle("light", nextLight)
    for (const listener of themeListeners) {
      listener()
    }
  }, [])

  async function handleSignOut() {
    setSigningOut(true)
    try {
      await fetch("/api/auth/logout", { method: "POST" })
      await router.invalidate()
      window.location.href = "/"
    } finally {
      setSigningOut(false)
    }
  }

  const navLinks = [
    { to: "/" as const, label: locale === "zh-CN" ? "工作流" : "Pipeline", active: pathname === "/" },
    { to: "/plugins" as const, label: t.nav.plugins, active: pathname.startsWith("/plugins") },
    { to: "/download" as const, label: t.nav.download, active: pathname === "/download" },
    { to: "/docs" as const, label: t.nav.docs, active: pathname.startsWith("/docs") },
  ]

  return (
    <header className="sticky top-0 z-40 border-b border-border bg-background/95 backdrop-blur-xs">
      <div className="mx-auto flex h-15 max-w-[1320px] items-center justify-between gap-4 px-4 sm:px-8">
        {/* Left: Brand + version chip + quiet inline nav */}
        <div className="flex items-center gap-6">
          <Link to="/" className="flex items-center gap-2.5 text-foreground no-underline">
            <img src="/favicon.svg" alt="ADM" className="size-5 rounded-xs" />
            <span className="text-sm font-medium tracking-tight">ADM</span>
            <span className="rounded-xs border border-border px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground">
              0.1.0
            </span>
          </Link>

          <nav className="hidden items-center gap-5 md:flex" aria-label="Main">
            {navLinks.map((item) => (
              <Link
                key={item.to}
                to={item.to}
                className={cn(
                  "text-xs transition-colors no-underline",
                  item.active
                    ? "font-medium text-foreground"
                    : "text-muted-foreground hover:text-foreground",
                )}
              >
                {item.label}
              </Link>
            ))}
          </nav>
        </div>

        {/* Right: Crisp rectangular outline + solid primary button */}
        <div className="flex items-center gap-2">
          <Button
            variant="ghost"
            size="icon-xs"
            onClick={toggleTheme}
            aria-label={isLight ? "Switch to dark theme" : "Switch to light theme"}
          >
            {isLight ? <MoonIcon /> : <SunIcon />}
          </Button>

          <Button
            variant="ghost"
            size="xs"
            onClick={toggleLocale}
            aria-label={locale === "zh-CN" ? "Switch to English" : "切换到中文"}
            className="font-mono text-xs text-muted-foreground hover:text-foreground"
          >
            <GlobeIcon data-icon="inline-start" />
            {locale === "zh-CN" ? "EN" : "中文"}
          </Button>

          {user ? (
            <div className="hidden items-center gap-1.5 rounded-xs border border-border bg-card py-0.5 pr-1 pl-1.5 sm:flex">
              <Avatar className="size-5">
                <AvatarImage src={user.avatarUrl} alt={user.login} />
                <AvatarFallback>{user.login.slice(0, 2).toUpperCase()}</AvatarFallback>
              </Avatar>
              <span className="max-w-20 truncate font-mono text-xs">@{user.login}</span>
              <Button
                variant="ghost"
                size="icon-xs"
                disabled={signingOut}
                onClick={handleSignOut}
                aria-label="Sign out"
              >
                <SignOutIcon />
              </Button>
            </div>
          ) : (
            <Button
              variant="outline"
              size="sm"
              className="hidden rounded-xs sm:inline-flex"
              render={<Link to="/submit" />}
              nativeButton={false}
            >
              {t.nav.submit}
            </Button>
          )}

          <Button
            size="sm"
            className="hidden rounded-xs sm:inline-flex"
            render={<Link to="/download" />}
            nativeButton={false}
          >
            {t.nav.primaryAction}
          </Button>

          <Sheet open={sheetOpen} onOpenChange={setSheetOpen}>
            <SheetTrigger
              render={
                <Button
                  variant="outline"
                  size="icon-sm"
                  className="rounded-xs md:hidden"
                  aria-label="Toggle menu"
                />
              }
            >
              <ListIcon />
            </SheetTrigger>
            <SheetContent side="right">
              <SheetHeader>
                <SheetTitle>ADM</SheetTitle>
              </SheetHeader>
              <nav className="flex flex-col gap-1.5 px-4" aria-label="Mobile Navigation">
                {navLinks.map((item) => (
                  <Button
                    key={item.to}
                    variant={item.active ? "secondary" : "ghost"}
                    className="justify-start rounded-xs"
                    onClick={() => setSheetOpen(false)}
                    render={<Link to={item.to} />}
                    nativeButton={false}
                  >
                    {item.label}
                  </Button>
                ))}
                <Separator className="my-2" />
                <Button
                  variant="outline"
                  className="justify-start rounded-xs"
                  onClick={() => setSheetOpen(false)}
                  render={<Link to="/submit" />}
                  nativeButton={false}
                >
                  <UploadSimpleIcon data-icon="inline-start" />
                  {t.nav.submit}
                </Button>
                <Button
                  className="justify-start rounded-xs"
                  onClick={() => setSheetOpen(false)}
                  render={<Link to="/download" />}
                  nativeButton={false}
                >
                  {t.nav.primaryAction}
                </Button>
                {user ? (
                  <Button
                    variant="ghost"
                    className="justify-start text-muted-foreground"
                    disabled={signingOut}
                    onClick={handleSignOut}
                  >
                    <SignOutIcon data-icon="inline-start" />
                    @{user.login}
                  </Button>
                ) : null}
              </nav>
            </SheetContent>
          </Sheet>
        </div>
      </div>
    </header>
  )
}
