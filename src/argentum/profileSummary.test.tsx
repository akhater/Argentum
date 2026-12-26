import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import CollapsibleSection from '../components/ui/CollapsibleSection';
import { profileSummary, renderingNameKey } from './profileSummary';

const header = (isOpen: boolean) =>
  renderToStaticMarkup(
    <CollapsibleSection
      isContentVisible
      isOpen={isOpen}
      onToggle={() => {}}
      title="Profile"
      value="DNG Standard · Basic"
    >
      <div />
    </CollapsibleSection>,
  );

describe("the folded Profile section's header", () => {
  it('names the rendering and the tone mapper, without the bracketed remark', () => {
    const values = { rendering: 'DNG Standard (Lightroom-style)', fujiName: null, toneMapper: 'Basic' };
    expect(profileSummary(values)).toBe('DNG Standard · Basic');
    expect(profileSummary({ ...values, rendering: null })).toBe('Basic');
    expect(profileSummary({ ...values, toneMapper: null })).toBe('DNG Standard');
    expect(profileSummary({ ...values, fujiName: 'Classic Chrome' })).toBe('Classic Chrome · Basic');
  });

  it('calls a camera look a camera look', () => {
    expect(renderingNameKey('dngStandard')).toBe('rawToneDngStandard');
    expect(renderingNameKey('cameraLook')).toBe('rawToneCameraLook');
  });

  it('says it only while folded', () => {
    expect(header(false)).toContain('DNG Standard · Basic');
    expect(header(true)).not.toContain('DNG Standard');
  });
});
