import { describe, expect, it } from 'vitest';
import { angleAbout, MAX_TURN_DEG, TURN_BAND_PX, turnedBy, turnsAt, type Box } from './cropTurn';

const photo: Box = { left: 100, top: 100, right: 700, bottom: 500 };
const frame: Box = { left: 200, top: 200, right: 400, bottom: 350 };
const at = (x: number, y: number, box = frame, onHandle = false) => turnsAt({ x, y }, photo, box, onHandle);

describe('where a press turns the photo', () => {
  it('not inside the frame, nor on a handle of it', () => {
    expect(at(300, 275)).toBe(false);
    expect(at(200, 200)).toBe(false);
    expect(at(404, 354, frame, true)).toBe(false);
  });

  it('just outside the frame, and not farther out on the photo, which draws a new crop', () => {
    expect(at(401, 275)).toBe(true);
    expect(at(400 + TURN_BAND_PX, 275)).toBe(true);
    expect(at(401 + TURN_BAND_PX, 275)).toBe(false);
    // Off a corner the distance is the straight one.
    expect(at(430, 380)).toBe(false);
    expect(at(425, 375)).toBe(true);
  });

  it('anywhere off the photo, so a frame that fills it can still be turned from the margin', () => {
    expect(at(701, 300, photo)).toBe(true);
    expect(at(400, 60, photo)).toBe(true);
    expect(at(690, 300, photo)).toBe(false);
    expect(at(760, 60)).toBe(true);
  });
});

describe('how far it turns', () => {
  const centre = { x: 0, y: 0 };

  it('by the angle the pointer goes round the centre, clockwise on screen', () => {
    expect(turnedBy(2, angleAbout({ x: 10, y: 0 }, centre), angleAbout({ x: 10, y: 10 }, centre))).toBeCloseTo(45);
    expect(turnedBy(0, 0, 10)).toBe(10);
    expect(turnedBy(0, 10, 0)).toBe(-10);
  });

  it('the short way across the left side', () => {
    expect(turnedBy(0, 175, -175)).toBe(10);
    expect(turnedBy(0, -175, 175)).toBe(-10);
  });

  it('stops at the slider range, and turns back at once', () => {
    const stopped = turnedBy(40, 0, 30);
    expect(stopped).toBe(MAX_TURN_DEG);
    expect(turnedBy(stopped, 30, 29)).toBe(MAX_TURN_DEG - 1);
  });
});
