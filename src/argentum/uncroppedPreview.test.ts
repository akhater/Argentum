import { describe, expect, it } from 'vitest';
import { showUncroppedPreview, type UncroppedPreviewAnswer } from './uncroppedPreview';

const answer: UncroppedPreviewAnswer = {
  jobId: 5,
  latestShownJobId: 4,
  preview: 'data:image/jpeg;base64,AAAA',
  requestedPath: '/photos/a.raf',
  openPath: '/photos/a.raf',
};

describe('showUncroppedPreview', () => {
  it('shows the newest preview of the open photo', () => {
    expect(showUncroppedPreview(answer)).toBe(true);
  });

  it('drops a preview of the photo open before', () => {
    expect(showUncroppedPreview({ ...answer, openPath: '/photos/b.raf' })).toBe(false);
    expect(showUncroppedPreview({ ...answer, openPath: null })).toBe(false);
  });

  it('drops an older job and an empty answer', () => {
    expect(showUncroppedPreview({ ...answer, jobId: 3 })).toBe(false);
    expect(showUncroppedPreview({ ...answer, preview: '' })).toBe(false);
  });
});
