/**
 * Suppresses native WebView2 browser context menus ("Back", "Reload", "Print",
 * "Save as", "Inspect", etc.) and browser-only shortcuts so the launcher
 * behaves like a native desktop application while keeping Ctrl+C/V/X/A intact.
 */
export function installDesktopGuards(target: Window = window): () => void {
  const onContextMenu = (event: MouseEvent) => {
    event.preventDefault();
  };

  const onKeyDown = (event: KeyboardEvent) => {
    const key = event.key.toLowerCase();
    const ctrlOrMeta = event.ctrlKey || event.metaKey;

    // Block browser reload / print / save / history navigation shortcuts
    if (
      event.key === 'F5' ||
      (ctrlOrMeta && (key === 'r' || key === 'p' || key === 's')) ||
      (event.altKey && (event.key === 'ArrowLeft' || event.key === 'ArrowRight'))
    ) {
      event.preventDefault();
    }
  };

  target.addEventListener('contextmenu', onContextMenu, { capture: true });
  target.addEventListener('keydown', onKeyDown, { capture: true });

  return () => {
    target.removeEventListener('contextmenu', onContextMenu, { capture: true });
    target.removeEventListener('keydown', onKeyDown, { capture: true });
  };
}
