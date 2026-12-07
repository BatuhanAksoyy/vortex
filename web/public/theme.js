// The look of the app: Vortex's theme as it sends it, and the user's choice of
// light, dark or the system's. Colors are only taken as `#rrggbb`, and only
// set through the style object, which the page's policy allows; text from
// Vortex is never made into style rules.

export const SCHEME_KEY = 'vortex-remote-scheme';
export const THEME_KEY = 'vortex-remote-theme';

const HEX = /^#[0-9a-f]{6}$/i;
/** What Vortex calls each color, and the variable the style sheet reads. */
const TOKENS = /** @type {const} */ ({
  background: 'bg',
  surface: 'surface',
  text: 'text',
  muted: 'muted',
  border: 'border',
  accent: 'accent',
  on_accent: 'on-accent',
  danger: 'danger',
  success: 'success',
});
/**
 * Colors a newer app knows and an older Vortex does not send: without one, the
 * style sheet mixes its own from the others, and one that is not plain hex is
 * left out rather than refusing the theme.
 */
const OPTIONAL = /** @type {const} */ ({ fill: 'fill', field: 'field' });
const LOOKS = /** @type {const} */ (['light', 'dark']);

/**
 * The style variables a theme message sets, or null if any color is not a
 * plain hex color.
 * @param {{ light?: Record<string, unknown>, dark?: Record<string, unknown> }} message
 * @returns {Record<string, string> | null}
 */
export function themeVars(message) {
  /** @type {Record<string, string>} */
  const vars = {};
  for (const look of LOOKS) {
    const own = lookVars(look, message[look]);
    if (!own) return null;
    Object.assign(vars, own);
  }
  return vars;
}

/**
 * The style variables of one look's palette, or null if a color is not plain hex.
 * @param {'light' | 'dark'} look
 * @param {unknown} palette
 * @returns {Record<string, string> | null}
 */
export function lookVars(look, palette) {
  if (!palette || typeof palette !== 'object') return null;
  const colors = /** @type {Record<string, unknown>} */ (palette);
  /** @type {Record<string, string>} */
  const vars = {};
  for (const [token, name] of Object.entries(TOKENS)) {
    const value = colors[token];
    if (typeof value !== 'string' || !HEX.test(value)) return null;
    vars[`--${name}-${look}`] = value.toLowerCase();
  }
  for (const [token, name] of Object.entries(OPTIONAL)) {
    const value = colors[token];
    if (typeof value === 'string' && HEX.test(value)) vars[`--${name}-${look}`] = value.toLowerCase();
  }
  return vars;
}

export const CHOICE_KEY = 'vortex-remote-theme-choice';

/**
 * The theme the person picked for each look, by name; empty is Vortex's own.
 * @param {string | null} saved
 * @returns {{ light: string, dark: string }}
 */
export function readChoice(saved) {
  try {
    const kept = JSON.parse(saved ?? 'null');
    return { light: typeof kept?.light === 'string' ? kept.light : '', dark: typeof kept?.dark === 'string' ? kept.dark : '' };
  } catch {
    return { light: '', dark: '' };
  }
}

/**
 * What the app wears: Vortex's theme, and over it the theme picked for a look
 * (one no longer offered is not worn).
 * @param {Record<string, string> | null} vortex
 * @param {{ light: string, dark: string }} choice
 * @param {{ name: string, look: string, palette: unknown }[]} themes
 * @returns {Record<string, string>}
 */
export function wornVars(vortex, choice, themes) {
  const vars = { ...vortex };
  for (const look of LOOKS) {
    const theme = choice[look] ? themes.find((one) => one.look === look && one.name === choice[look]) : undefined;
    const own = theme ? lookVars(look, theme.palette) : null;
    if (own) Object.assign(vars, own);
  }
  return vars;
}

/**
 * @param {{ setProperty(name: string, value: string): void }} style
 * @param {Record<string, string>} vars
 */
export function applyVars(style, vars) {
  for (const [name, value] of Object.entries(vars)) style.setProperty(name, value);
}

/** @param {unknown} value @returns {'system' | 'light' | 'dark'} */
export function readScheme(value) {
  return value === 'light' || value === 'dark' ? value : 'system';
}

/**
 * Pins the color scheme, or follows the system's. The meta tag is what the
 * style sheet reads.
 * @param {'system' | 'light' | 'dark'} scheme
 */
export function setScheme(scheme) {
  const meta = document.querySelector('meta[name="color-scheme"]');
  meta?.setAttribute('content', scheme === 'system' ? 'light dark' : scheme);
  try {
    if (scheme === 'system') localStorage.removeItem(SCHEME_KEY);
    else localStorage.setItem(SCHEME_KEY, scheme);
  } catch {
    // Storage may be blocked; the choice holds until the page closes.
  }
}

/** @param {Record<string, string>} vars */
export function keepVars(vars) {
  try {
    localStorage.setItem(THEME_KEY, JSON.stringify(vars));
  } catch {
    // The built-in look is used next time.
  }
}
