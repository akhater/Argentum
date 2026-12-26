import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import '../i18n';
import Slider from '../components/ui/Slider';

const slider = (value: number, defaultValue?: number, disabled = false) =>
  renderToStaticMarkup(
    <Slider
      label="Exposure"
      min={-5}
      max={5}
      step={0.01}
      value={value}
      defaultValue={defaultValue}
      disabled={disabled}
      onChange={() => {}}
    />,
  );

describe('a changed slider', () => {
  it('is marked when off its default, not off zero', () => {
    expect(slider(0)).not.toContain('data-ag-changed');
    expect(slider(0.5)).toContain('data-ag-changed');
    expect(slider(1, 1)).not.toContain('data-ag-changed');
    expect(slider(0, 1)).toContain('data-ag-changed');
  });

  it('is not marked while it cannot be changed', () => {
    expect(slider(0.5, 0, true)).not.toContain('data-ag-changed');
  });
});
