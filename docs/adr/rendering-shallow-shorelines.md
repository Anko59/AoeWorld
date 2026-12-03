# Soft shallow shorelines

Shallow water and ford coverage overlays the ground shares with a linear,
half-tile transition. A shore quad needs complete source support; missing cells
never count as dry land. Medium/deep source cells complete the shallow halo,
while their own displayed faces keep the depth-sheet path. Vertices touched by
a blended shore quad pin adjoining native water faces to the same shallow sheet;
the existing depth interpolation resumes farther into the water. A temporary
byte per requested vertex records these pins only when shallow water is visible.
Source water flags,
passability and picking ownership remain unchanged.

Ordinary two-sheet shores reuse the interpolated floor endpoint word with
neutral palette six, keeping the ordinary shader and instance run. Ground
junctions and procedural shores use the existing mixing program. No atlas,
Sprite112 field or inland geometry is added. A dry triangle whose opposite quad
corner alone sees an overlay retains only the base sheet: zero coverage must
never fall back to a three-vertex splat and draw a hard triangular patch.

Shore skirts are omitted only when shared-edge heights are equal. Unequal tops
keep the closing strip and the ground bank's material. One-level beach strips
use neutral shading and the tops' shared shoreline coverage with complete source
support, avoiding a dark wall or a background hole without changing source heights.
Larger drops retain their bank shading.
A generic grass placeholder on a bank falls back to neutral rock detail.
Synthetic mesh/pixel tests cover these contracts across Canvas, WebGL2 and
WebGPU; prepared-map screenshots and frame samples are separate qualification,
not dedicated hardware or finished RTS performance evidence.

[Rendering ADR](0004-rendering.md)
