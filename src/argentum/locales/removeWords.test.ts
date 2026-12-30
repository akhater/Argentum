import { describe, expect, it } from 'vitest';
import i18n from 'i18next';
import '../../i18n';
import { AG_NS, registerArgentumTranslations } from '.';
import { LANGUAGES, switchLanguage } from './languages';

registerArgentumTranslations();

const read = (key: string, options = {}) => i18n.t(key as never, options) as unknown as string;

describe('one word for removing something', () => {
  it('is Remove on the button, the choice and a new name', async () => {
    await switchLanguage('en');
    expect(read('editor.ai.settings.inpaintSelectionButton')).toBe('Remove');
    expect(read('editor.ai.settings.generativeReplaceTitle')).toBe('Remove');
    expect(read('editor.ai.patches.aiEdit', { count: 2 })).toBe('Remove 2');
    expect(read('maskRemove', { ns: AG_NS })).toBe('Remove');
    expect(read('editor.ai.settings.useBasicInpaint')).toBe('Fill from the surroundings');
  });

  it('is the same word in every place, in every language', async () => {
    const old = /inpaint|generativ|génératif|génération|生成|生成式|생성/i;
    for (const lng of LANGUAGES) {
      await switchLanguage(lng);
      const word = read('maskRemove', { ns: AG_NS });
      expect(read('editor.ai.settings.inpaintSelectionButton'), lng).toBe(word);
      expect(read('editor.ai.settings.generativeReplaceTitle'), lng).toBe(word);
      for (const count of [1, 2, 5]) expect(read('editor.ai.patches.aiEdit', { count }), lng).toBe(`${word} ${count}`);
      for (const key of ['useBasicInpaint', 'basicInpaintTooltipEnabled', 'basicInpaintTooltipDisabled'])
        expect(read(`editor.ai.settings.${key}`), `${lng} ${key}`).not.toMatch(old);
      if (lng !== 'en') expect(word, lng).not.toBe('Remove');
    }
    await switchLanguage('en');
  });
});
