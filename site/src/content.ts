import type en from './text/en.json';

/** What people get: the languages in `text/`. One comes there from `text/unread/` once a fluent speaker
 *  has read all of it. For that reader, `UNREAD=hi npm run build` makes a site that has it too. */
const read = import.meta.glob<typeof en>('./text/*.json', { eager: true, import: 'default' });
const unread = import.meta.glob<typeof en>('./text/unread/*.json', { eager: true, import: 'default' });
const wanted = import.meta.env.UNREAD;
if (wanted && !(`./text/unread/${wanted}.json` in unread)) throw new Error(`UNREAD=${wanted}: there is no site/src/text/unread/${wanted}.json`);
const texts = { ...read, ...Object.fromEntries(Object.entries(unread).filter(([path]) => code(path) === wanted)) };

function code(path: string) {
  return path.split('/').pop()!.replace('.json', '');
}

export interface Language {
  /** As in BCP 47: "en", "pt-BR". */
  code: string;
  /** In the language itself. */
  name: string;
  t: typeof en;
  /** The address of a page in this language. English is at the root, another one gets a folder. */
  to: (path: string) => string;
}

export const languages: Language[] = Object.entries(texts).map(([path, t]) => {
  const lang = code(path);
  return {
    code: lang,
    name: new Intl.DisplayNames([lang], { type: 'language' }).of(lang)!,
    t,
    to: (page) => (lang === 'en' ? page : `/${lang}${page}`),
  };
});

/** For `getStaticPaths` of a page that every language has. */
export const inEveryLanguage = languages.map((lang) => ({ params: { lang: lang.code === 'en' ? undefined : lang.code }, props: { lang } }));
