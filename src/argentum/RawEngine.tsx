/**
 * The RAW engine, in Settings > Processing. Ours.
 *
 * Classic renders as before. Argentum renders the tools the new engine has
 * taken over through it; for now that is Exposure, and the picture is the
 * same either way. A change is in force from the next render, with no
 * restart (mods/engine_params.rs). The choice is one of our own preferences,
 * as the RAW decoder's is (RawDecoder.tsx): the type is generated from Rust.
 */

import { useEffect, useState } from 'react';
import Dropdown from '../components/ui/Dropdown';
import { ag } from './ag';
import { useAgTranslation } from './locales';
import type { ProcessingEngine } from './ag.generated';

export function RawEngineSetting() {
  const t = useAgTranslation();
  const [value, setValue] = useState<ProcessingEngine | null>(null);

  useEffect(() => {
    ag('processing_engine')
      .then(setValue)
      .catch(() => setValue(null));
  }, []);

  if (!value) {
    return null;
  }

  const change = async (next: ProcessingEngine) => {
    const before = value;
    setValue(next);
    try {
      await ag('set_processing_engine', { engine: next });
    } catch {
      setValue(before);
    }
  };

  return (
    <Dropdown
      onChange={change}
      options={[
        { value: 'classic', label: t('rawEngineClassic') },
        { value: 'argentum', label: t('rawEngineArgentum') },
      ]}
      value={value}
      triggerClassName="bg-bg-primary"
    />
  );
}
