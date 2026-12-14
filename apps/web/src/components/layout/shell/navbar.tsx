import { ArrowRightIcon } from "@phosphor-icons/react/dist/icons/ArrowRight"
import { CaretDownIcon } from "@phosphor-icons/react/dist/icons/CaretDown"
import { GithubLogoIcon } from "@phosphor-icons/react/dist/icons/GithubLogo"
import { ListIcon } from "@phosphor-icons/react/dist/icons/List"
import { SignOutIcon } from "@phosphor-icons/react/dist/icons/SignOut"
import { Link, useRouter, useRouterState } from "@tanstack/react-router"
import { useState } from "react"
import { useTranslation } from "react-i18next"

import { BrandLogo } from "@/components/common/brand/logo"
import { Avatar, AvatarFallback, AvatarImage } from "@/components/ui/avatar"
import { Button } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { Sheet, SheetClose, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet"
import { Spinner } from "@/components/ui/spinner"
import { useLocale } from "@/lib/i18n/context"
import type { PublicUser } from "@/server/auth"
import { GITHUB_REPO_SLUG } from "@adm/plugin-contract/site"

const GITHUB_REPO_URL = `https://github.com/${GITHUB_REPO_SLUG}`

interface NavbarProps {
  user: PublicUser | null
  isHome: boolean
}

export function Navbar({ user, isHome }: NavbarProps) {
  const { t } = useTranslation("common")
  const { switching, toggleLocale } = useLocale()
  const router = useRouter()
  const pathname = useRouterState({ select: (state) => state.location.pathname })
  const [signingOut, setSigningOut] = useState(false)

  async function handleSignOut() {
    setSigningOut(true)
    try {
      await fetch("/api/auth/logout", { method: "POST" })
      await router.invalidate()
      await router.navigate({ to: "/" })
    } finally {
      setSigningOut(false)
    }
  }

  const navLinkClass =
    "relative inline-flex min-h-10 items-center gap-1 rounded-md px-2.5 text-sm font-medium text-muted-foreground hover:text-foreground aria-[current=page]:text-foreground aria-[current=page]:after:absolute aria-[current=page]:after:inset-x-2.5 aria-[current=page]:after:inset-be-0 aria-[current=page]:after:h-0.5 aria-[current=page]:after:rounded-full aria-[current=page]:after:bg-primary motion-safe:transition-colors motion-safe:duration-150 motion-safe:ease-[var(--ease-out)]"

  return (
    <header className="content-grid sticky inset-bs-0 z-50 border-be border-border bg-background/92 [padding-block-start:env(safe-area-inset-top,0px)] backdrop-blur-md [view-transition-name:site-header]">
      <div className="flex h-[var(--nav-height)] items-center gap-6">
        <a
          href="#top"
          className="sr-only focus:not-sr-only focus:rounded-md focus:bg-primary focus:px-3 focus:py-1.5 focus:text-xs focus:font-medium focus:text-primary-foreground"
        >
          {t("nav.skipToContent")}
        </a>

        <Link to="/" className="inline-flex shrink-0 items-center active:scale-[0.98]" aria-label="ADM Home">
          <BrandLogo variant="lockup" animateOnMount interactive className="h-6" />
        </Link>

        <nav className="hidden items-center gap-1 md:flex" aria-label="Main">
          <div className="group/menu relative">
            <a href={isHome ? "#workbench" : "/#workbench"} className={navLinkClass}>
              <span>{t("nav.engine")}</span>
              <CaretDownIcon className="size-3.5 group-focus-within/menu:rotate-180 group-hover/menu:rotate-180 motion-safe:transition-transform motion-safe:duration-150" />
            </a>

            <div className="pointer-events-none invisible absolute inset-s-0 inset-bs-full z-50 w-[min(36rem,85vw)] pbs-2 opacity-0 group-focus-within/menu:pointer-events-auto group-focus-within/menu:visible group-focus-within/menu:opacity-100 group-hover/menu:pointer-events-auto group-hover/menu:visible group-hover/menu:opacity-100 motion-safe:transition-[opacity,transform] motion-safe:duration-150 motion-safe:ease-[var(--ease-out)]">
              <div className="grid grid-cols-2 gap-6 rounded-xl border border-border bg-popover p-5 shadow-2xl">
                <div className="flex flex-col gap-1">
                  <p className="px-2 pbe-1.5 font-mono text-[11px] font-medium tracking-wider text-muted-foreground uppercase">
                    {t("nav.menuCoreGroup")}
                  </p>
                  <a
                    href={isHome ? "#workbench" : "/#workbench"}
                    className="flex flex-col gap-0.5 rounded-lg p-2 hover:bg-accent"
                  >
                    <span className="text-sm font-medium text-foreground">{t("nav.menuWorkbench")}</span>
                    <span className="text-xs text-muted-foreground">{t("nav.menuWorkbenchDesc")}</span>
                  </a>
                  <a
                    href={isHome ? "#architecture" : "/#architecture"}
                    className="flex flex-col gap-0.5 rounded-lg p-2 hover:bg-accent"
                  >
                    <span className="text-sm font-medium text-foreground">{t("nav.menuSegments")}</span>
                    <span className="text-xs text-muted-foreground">{t("nav.menuSegmentsDesc")}</span>
                  </a>
                  <a
                    href={isHome ? "#statement" : "/#statement"}
                    className="flex flex-col gap-0.5 rounded-lg p-2 hover:bg-accent"
                  >
                    <span className="text-sm font-medium text-foreground">{t("nav.menuMedia")}</span>
                    <span className="text-xs text-muted-foreground">{t("nav.menuMediaDesc")}</span>
                  </a>
                </div>

                <div className="flex flex-col gap-1">
                  <p className="px-2 pbe-1.5 font-mono text-[11px] font-medium tracking-wider text-muted-foreground uppercase">
                    {t("nav.menuEcosystemGroup")}
                  </p>
                  <Link to="/plugins" className="flex flex-col gap-0.5 rounded-lg p-2 hover:bg-accent">
                    <span className="text-sm font-medium text-foreground">{t("nav.menuHub")}</span>
                    <span className="text-xs text-muted-foreground">{t("nav.menuHubDesc")}</span>
                  </Link>
                  <Link
                    to="/docs/$slug"
                    params={{ slug: "browser-extension" }}
                    className="flex flex-col gap-0.5 rounded-lg p-2 hover:bg-accent"
                  >
                    <span className="text-sm font-medium text-foreground">{t("nav.menuExtension")}</span>
                    <span className="text-xs text-muted-foreground">{t("nav.menuExtensionDesc")}</span>
                  </Link>
                  <Link
                    to="/docs/$slug"
                    params={{ slug: "portable-mode" }}
                    className="flex flex-col gap-0.5 rounded-lg p-2 hover:bg-accent"
                  >
                    <span className="text-sm font-medium text-foreground">{t("nav.menuPortable")}</span>
                    <span className="text-xs text-muted-foreground">{t("nav.menuPortableDesc")}</span>
                  </Link>
                </div>
              </div>
            </div>
          </div>

          <Link
            to="/plugins"
            className={navLinkClass}
            aria-current={!isHome && pathname.startsWith("/plugins") ? "page" : undefined}
          >
            {t("nav.plugins")}
          </Link>

          <Link
            to="/download"
            className={navLinkClass}
            aria-current={!isHome && pathname === "/download" ? "page" : undefined}
          >
            {t("nav.download")}
          </Link>

          <Link
            to="/docs"
            className={navLinkClass}
            aria-current={!isHome && pathname.startsWith("/docs") ? "page" : undefined}
          >
            {t("nav.docs")}
          </Link>
        </nav>

        <div className="ms-auto flex items-center gap-2">
          <Button
            variant="ghost"
            size="icon-sm"
            className="hidden md:inline-flex"
            aria-label={t("nav.github")}
            render={<a href={GITHUB_REPO_URL} target="_blank" rel="noreferrer" />}
            nativeButton={false}
          >
            <GithubLogoIcon className="size-4" />
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="sm"
            disabled={switching}
            onClick={() => void toggleLocale()}
            aria-label={t("nav.switchLocaleLabel")}
            className="hidden font-mono text-xs md:inline-flex"
            data-locale-toggle=""
          >
            {switching ? <Spinner className="size-3.5" /> : t("nav.switchLocaleText")}
          </Button>

          {user ? (
            <div className="hidden items-center gap-2 md:flex">
              <Avatar className="size-6">
                {user.avatarUrl ? <AvatarImage src={user.avatarUrl} alt={user.login} /> : null}
                <AvatarFallback className="text-[10px]">{user.login.slice(0, 2).toUpperCase()}</AvatarFallback>
              </Avatar>
              <span className="font-mono text-xs text-muted-foreground">@{user.login}</span>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                disabled={signingOut}
                onClick={() => void handleSignOut()}
                aria-label={t("nav.signOutLabel")}
              >
                <SignOutIcon />
              </Button>
            </div>
          ) : (
            <Button
              variant="ghost"
              size="sm"
              className="hidden md:inline-flex"
              render={<Link to="/submit" />}
              nativeButton={false}
            >
              {t("nav.submit")}
            </Button>
          )}

          <Button size="sm" render={<Link to="/download" />} nativeButton={false}>
            {t("nav.primaryAction")}
            <ArrowRightIcon data-icon="inline-end" />
          </Button>

          <Sheet>
            <SheetTrigger
              render={
                <Button variant="outline" size="icon-sm" className="md:hidden" aria-label="Menu">
                  <ListIcon />
                </Button>
              }
            />
            <SheetContent
              side="right"
              className="w-[min(20rem,88vw)] [padding-block-end:calc(1rem+env(safe-area-inset-bottom,0px))]"
            >
              <SheetHeader>
                <SheetTitle>
                  <BrandLogo variant="lockup" className="h-5" />
                </SheetTitle>
              </SheetHeader>
              <nav className="flex flex-col gap-1 px-4" aria-label="Mobile navigation">
                <SheetClose
                  nativeButton={false}
                  render={<Link to="/plugins" className="rounded-lg px-3 py-2.5 text-sm font-medium hover:bg-muted" />}
                >
                  {t("nav.plugins")}
                </SheetClose>
                <SheetClose
                  nativeButton={false}
                  render={<Link to="/download" className="rounded-lg px-3 py-2.5 text-sm font-medium hover:bg-muted" />}
                >
                  {t("nav.download")}
                </SheetClose>
                <SheetClose
                  nativeButton={false}
                  render={<Link to="/docs" className="rounded-lg px-3 py-2.5 text-sm font-medium hover:bg-muted" />}
                >
                  {t("nav.docs")}
                </SheetClose>
                <SheetClose
                  nativeButton={false}
                  render={<Link to="/submit" className="rounded-lg px-3 py-2.5 text-sm font-medium hover:bg-muted" />}
                >
                  {t("nav.submit")}
                </SheetClose>
                <SheetClose
                  nativeButton={false}
                  render={
                    <a
                      href={GITHUB_REPO_URL}
                      target="_blank"
                      rel="noreferrer"
                      className="inline-flex items-center gap-2 rounded-lg px-3 py-2.5 text-sm font-medium hover:bg-muted"
                    />
                  }
                >
                  <GithubLogoIcon className="size-4" />
                  {t("nav.github")}
                </SheetClose>
              </nav>
              <Separator className="my-2" />
              <div className="flex flex-col gap-2 px-4">
                <Button
                  type="button"
                  variant="outline"
                  disabled={switching}
                  onClick={() => void toggleLocale()}
                  aria-label={t("nav.switchLocaleLabel")}
                >
                  {switching ? <Spinner data-icon="inline-start" /> : null}
                  {t("nav.switchLocaleText")}
                </Button>
                {user ? (
                  <Button
                    type="button"
                    variant="ghost"
                    disabled={signingOut}
                    onClick={() => void handleSignOut()}
                    aria-label={t("nav.signOutLabel")}
                  >
                    <SignOutIcon data-icon="inline-start" />@{user.login} · {t("nav.signOut")}
                  </Button>
                ) : null}
              </div>
            </SheetContent>
          </Sheet>
        </div>
      </div>
    </header>
  )
}
