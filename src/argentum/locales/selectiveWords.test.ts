import { describe, expect, it } from 'vitest';
import i18n from 'i18next';
import '../../i18n';
import { AG_NS, registerArgentumTranslations } from '.';
import en from './en.json';
import { LANGUAGES, switchLanguage } from './languages';

registerArgentumTranslations();

/** The wording of the Selective tab. */
const KEYS = Object.keys(en).filter((key) => /^(selective|brushRemove|mwTabLocal|mwTabMasks|mwTabRetouch)/.test(key));

describe('the Selective tab’s wording', () => {
  it('is there in every language', async () => {
    for (const lng of LANGUAGES.filter((l) => l !== 'en')) {
      await switchLanguage(lng);
      const words = (i18n.getResourceBundle(lng, AG_NS) ?? {}) as Record<string, string>;
      expect(
        KEYS.filter((key) => !words[key]),
        lng,
      ).toEqual([]);
      expect(words.brushRemoveName, lng).toContain('{{count}}');
    }
    await switchLanguage('en');
  });
});
