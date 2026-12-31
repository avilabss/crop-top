/** The settings in a link, after its #, which browsers never send to a server. The names, the values
 *  and what a missing one means are a promise to every link already shared: `docs/product.md`.
 *  Unit and resolution come first because the largest width and height depend on them. */
const SETTINGS = ['unit', 'dpi', 'width', 'height', 'max', 'min', 'shape', 'format', 'background'];

type Field = HTMLInputElement | HTMLSelectElement;

/** What the link calls a setting. A file size has its unit in its name: "maxkb", "maxmb". */
const nameOf = (setting: string, field: (name: string) => Field) =>
  (setting === 'min' || setting === 'max' ? setting + field('fileUnit').value : setting);

const initial = (field: Field) => ('options' in field ? field.options[0].value : field.defaultValue);

/** Without the settings that are as at the start, but always with the unit: a link with none at all
 *  wouldn't replace what an open page has. */
export function linkFor(field: (name: string) => Field): string {
  const settings = new URLSearchParams();
  for (const name of SETTINGS) {
    const { disabled, value } = field(name);
    if (name !== 'unit' && (disabled || !value || value === initial(field(name)))) continue;
    settings.set(nameOf(name, field), value);
  }
  return `${location.origin}${location.pathname}#${settings}`;
}

/** Fills the fields in, those the link doesn't name with what they start with. `sync` brings the
 *  fields' limits up to date. Says whether everything in the link could be used, or nothing if it
 *  holds no settings and only names a place on the page. */
export function fillFrom(hash: string, field: (name: string) => Field, sync: () => void): boolean | undefined {
  if (!hash.includes('=')) return undefined;
  const link = new URLSearchParams(hash.slice(1).toLowerCase());
  // Both sizes share one unit on the page. KB was there first, so an MB beside it counts as unknown.
  const has = (unit: string) => link.has(`min${unit}`) || link.has(`max${unit}`);
  field('fileUnit').value = has('mb') && !has('kb') ? 'mb' : 'kb';
  sync();
  const names = SETTINGS.map((name) => nameOf(name, field));
  let all = [...link.keys()].every((name) => names.includes(name));
  for (const name of SETTINGS) {
    const at = field(name);
    const wanted = link.get(nameOf(name, field));
    at.value = wanted ?? initial(at);
    sync();
    // The browser empties a field when the value isn't a number or not on the list.
    if (wanted === null || (wanted && at.value === wanted && at.validity.valid)) continue;
    all = false;
    at.value = initial(at);
    sync();
  }
  return all;
}
