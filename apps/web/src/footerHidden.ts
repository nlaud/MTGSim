export function footerHidden(pathname: string, params: URLSearchParams): boolean {
  if (pathname === '/') return params.has('game');
  if (pathname === '/replays') {
    return params.get('open') === 'file' || (params.has('run') && params.has('game'));
  }
  return false;
}
