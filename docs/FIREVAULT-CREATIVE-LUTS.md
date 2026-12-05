# Reusable creative LUT candidates

Generate with `bun run firevault:creative-luts -- --out <new-directory> --evidence <source-evidence.json>`.
The output contains two 33-point `.cube` files, a hash manifest, saved camera/profile inventory groups, and usage notes. The output directory must not exist; reruns cannot overwrite a reviewed pack.

Natural daylight uses gentle contrast and restrained saturation. Punchy nightlife increases both while limiting saturation to available RGB gamut headroom. Both preserve the neutral axis and black/white endpoints. These are deliberately conservative starting looks, not camera-specific calibration or automatic creative approval.

## Acceptance and application

Input must already be normalized display-referred SDR Rec.709. Verify recording gamma, gamut and range; perform the matching technical transform; correct exposure/white balance; then apply the creative LUT. Do not register these creative cubes in the camera-transform registry. Unknown profiles, conflicting metadata and unsupported HDR remain blocked by existing finishing policy.

Keep original media untouched. A LUT cannot repair clipped channels, mixed lighting or noise. Check representative daylight, skin, LED, sky and low-light frames at full resolution before approving a look. Camera and lens/settings evidence remains in the existing source evidence store; the pack's grouped manifest summarizes saved records and does not attest to current source freshness or per-frame settings.

## Verification and rollout

Focused tests check complete deterministic cubes, neutral-ramp monotonicity, gamut bounds, endpoint preservation and invalid inputs. FFmpeg decoding provides an additional file compatibility check. Actual visual qualification across camera/profile groups is separate and required before automated application. This generator does not modify the render pipeline, publish media or change existing edits. No migration is needed; deleting an unused generated pack rolls it back.
