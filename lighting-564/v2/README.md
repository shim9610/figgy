# #564 lighting, after the review round

`after-vs-3dmol.png`: the cartoon gallery after the review round (left,
cropped to the model) beside the 3Dmol.js reference at the same camera
(`../reference-3dmol-1urn.png`). `*-pair.png`: before (left, effects off,
the gallery as on `integration/0.20`) and after (right). The galleries now
use a matte material with gloss 0.15; the molecule a 0.5 px grey outline.
Defaults: depth cue start 0.45, strength 0.4; occlusion radius 24 px,
strength 0.9; outline step at least 2 % of the box half-diagonal.
