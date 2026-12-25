// Light, dark, or as the device says. This runs before the first frame, and the button in the bar uses it later.
{
  const name = 'mosaic-playground:theme', root = document.documentElement;
  const read = () => {
    try {
      return localStorage.getItem(name);
    } catch {
      return null;
    }
  };
  const theme = {
    /** `light`, `dark`, or `system`. */
    now: 'system',
    /** @param {string | null} to */
    set(to) {
      this.now = to === 'light' || to === 'dark' ? to : 'system';
      if (this.now === 'system') delete root.dataset.theme;
      else root.dataset.theme = this.now;
      try {
        if (this.now === 'system') localStorage.removeItem(name);
        else localStorage.setItem(name, this.now);
      } catch {} // Then it lasts as long as the page.
    },
    get isDark() {
      return this.now === 'dark' || this.now === 'system' && matchMedia('(prefers-color-scheme: dark)').matches;
    },
  };
  theme.set(read());
  Object.assign(window, { theme });
  // Without these two the menu lies over everything, and nothing has a color. The page has a sentence for this.
  if (!('popover' in HTMLElement.prototype) || !CSS.supports('color', 'light-dark(red, red)')) root.classList.add('old');
}
