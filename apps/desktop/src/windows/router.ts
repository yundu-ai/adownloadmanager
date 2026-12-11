export type WindowRoute =
  | { kind: 'main' }
  | { kind: 'offer'; offerId: string }
  | { kind: 'drop' }
  | { kind: 'progress'; taskId: string }
  | { kind: 'complete'; taskId: string };

/** Parse independent child window routing from URL query parameters. */
export function parseWindowRoute(search: string): WindowRoute {
  const params = new URLSearchParams(search);
  const rawKind = (params.get('window') ?? '').trim().toLowerCase();

  switch (rawKind) {
    case 'offer':
      return {
        kind: 'offer',
        offerId: (params.get('offerId') ?? params.get('id') ?? '').trim(),
      };
    case 'drop':
    case 'drop_target':
      return { kind: 'drop' };
    case 'progress':
      return {
        kind: 'progress',
        taskId: (params.get('taskId') ?? params.get('id') ?? '').trim(),
      };
    case 'complete':
      return {
        kind: 'complete',
        taskId: (params.get('taskId') ?? params.get('id') ?? '').trim(),
      };
    default:
      return { kind: 'main' };
  }
}

export function getCurrentWindowRoute(): WindowRoute {
  if (typeof window === 'undefined') {
    return { kind: 'main' };
  }
  return parseWindowRoute(window.location.search);
}

export function isMainWindowRoute(): boolean {
  return getCurrentWindowRoute().kind === 'main';
}
