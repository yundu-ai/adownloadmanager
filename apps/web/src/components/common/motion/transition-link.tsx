import { Link, useRouter } from "@tanstack/react-router"
import type { LinkComponentProps } from "@tanstack/react-router"
import { addTransitionType, startTransition } from "react"
import type { MouseEvent } from "react"

export type NavigationTransitionType = "nav-forward" | "nav-back"

export type TransitionLinkProps = LinkComponentProps<"a"> & {
  transitionType?: NavigationTransitionType
}

function isPlainLeftClick(event: MouseEvent<HTMLAnchorElement>): boolean {
  return (
    event.button === 0 &&
    !event.metaKey &&
    !event.ctrlKey &&
    !event.shiftKey &&
    !event.altKey &&
    !event.defaultPrevented
  )
}

/**
 * TanStack Router Link wrapper that attaches React 19.3 transition types
 * (`nav-forward` / `nav-back`) inside `startTransition` for directional slides.
 */
export function TransitionLink({ transitionType, onClick, target, ...props }: TransitionLinkProps) {
  const router = useRouter()

  function handleClick(event: MouseEvent<HTMLAnchorElement>) {
    onClick?.(event)
    if (!transitionType || target === "_blank" || !isPlainLeftClick(event)) {
      return
    }
    event.preventDefault()
    startTransition(() => {
      addTransitionType(transitionType)
      void router.navigate({
        to: props.to,
        params: props.params,
        search: props.search,
        hash: props.hash,
        replace: props.replace,
      } as Parameters<typeof router.navigate>[0])
    })
  }

  return <Link {...props} target={target} onClick={handleClick} />
}
