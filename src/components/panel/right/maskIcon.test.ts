import { describe, expect, it } from "vitest";
import { Circle } from "lucide-react";
import { Mask, MASK_ICON_MAP, maskIconFor } from "./Masks";

describe("maskIconFor", () => {
  it("gives a known type its icon", () => {
    expect(maskIconFor(Mask.Brush)).toBe(MASK_ICON_MAP[Mask.Brush]);
  });

  it("gives a type an edit made up the circle, whatever objects inherit", () => {
    for (const type of ["constructor", "toString", "__proto__", "hasOwnProperty", "nothing"]) {
      expect(maskIconFor(type)).toBe(Circle);
    }
  });
});
