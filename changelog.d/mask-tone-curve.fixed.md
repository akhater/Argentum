- **A mask's Shadows and Highlights follow Camera Raw's own curve in new edits.** Camera Raw
  applies a mask's ±25, ±50 and ±75 as about 0.32, 0.59 and 0.81 of ±100, where Argentum applied
  them in a straight line, so a mask's middle values did too little. Ported from RAWmakase
  `992eabdc` (`crates/rawmakase-engine/src/develop/masks/local.rs`, `mask_tone`, MIT), measured
  there against Lightroom Classic 16.0.1 on 13 photos. ±100 and 0 are unchanged, and edits made
  before keep their look (rule mark `...-fringe-mask-tone`).
