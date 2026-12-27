#!/usr/bin/env python3
"""
Photorealistic 7-fold linear-light photometric relighting filmstrip generator for AIDA-X Comp 3.

Uses the REAL `docs/ui-preview/plates/knob-cream.png` photograph directly!
Because the 7-fluted Bakelite body has 7-fold rotational symmetry (`360° / 7 = 51.43°`),
sampling the 7 rotationally equivalent points (`phi + k * 51.43°`) gives 7 world-space
lighting observations of the exact same 3D surface normal at every pixel.

Solving the masked 7-point harmonic decomposition in **linear light** (sRGB -> linear ->
sRGB) lets us rotate the real `knob-cream.png` geometry, bevels, and micro-texture to any
angle `-135°..+135°` while keeping the original studio light & shadows 100% anchored in
world space across Desktop/Plugin (`aidadx_ui`), iOS (`AidaX` SwiftUI), and Web Preview.

Outputs `docs/ui-preview/plates/knob-cream-filmstrip.png` (8x8 grid, 64 frames,
128x128 RGBA per frame -> 1024x1024).
"""

from pathlib import Path
import math
import numpy as np
from PIL import Image


GRID_COLS = 8
GRID_ROWS = 8
FRAME_COUNT = GRID_COLS * GRID_ROWS  # 64 frames
FRAME_SIZE = 128
ANGLE_MIN_DEG = -135.0
ANGLE_MAX_DEG = 135.0
N_FLUTES = 7  # Original `knob-cream.png` has 7-fold rotational symmetry (360° / 7 = 51.43°)
LIGHT_CONTRAST_BOOST = 1.16  # Subtle directional relief boost so 3D shading reads crisply at 56px


def srgb_to_linear(c: np.ndarray) -> np.ndarray:
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.04045, c / 12.92, np.power((c + 0.055) / 1.055, 2.4))


def linear_to_srgb(c: np.ndarray) -> np.ndarray:
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * np.power(c, 1.0 / 2.4) - 0.055)


def bilinear_sample(img: np.ndarray, x: np.ndarray, y: np.ndarray) -> np.ndarray:
    """Bilinearly sample an (H, W, C) float32 image at fractional coordinates (x, y)."""
    h, w, _ = img.shape
    x = np.clip(x, 0.0, w - 1.001)
    y = np.clip(y, 0.0, h - 1.001)
    x0 = np.floor(x).astype(np.int32)
    y0 = np.floor(y).astype(np.int32)
    x1 = np.minimum(x0 + 1, w - 1)
    y1 = np.minimum(y0 + 1, h - 1)
    fx = (x - x0)[..., None]
    fy = (y - y0)[..., None]

    v00 = img[y0, x0]
    v10 = img[y0, x1]
    v01 = img[y1, x0]
    v11 = img[y1, x1]
    return (
        v00 * (1.0 - fx) * (1.0 - fy)
        + v10 * fx * (1.0 - fy)
        + v01 * (1.0 - fx) * fy
        + v11 * fx * fy
    )


def smoothstep(edge0: float, edge1: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def build_feature_masks(orig_srgb: np.ndarray, cx: float, cy: float, r_norm: float):
    """
    Build two masks for the non-7-fold-symmetric features of `knob-cream.png`:
    1. `exclude_mask`: generous region around the pointer bar & skirt triangle so those
       pixels are excluded when fitting the 7-fold Bakelite body lighting model.
    2. `inlay_mask`: tight pixel-accurate mask of ONLY the actual dark pointer groove &
       dark skirt triangle pixels (detected by luminance contrast against the cream body),
       so ZERO bright 12-o'clock skirt halo gets pasted onto shadowed bottom areas.
    """
    h, w, _ = orig_srgb.shape
    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    nx = (xs - cx) / r_norm
    ny = (ys - cy) / r_norm

    # Generous region around the pointer capsule (12 o'clock top face)
    pax = nx
    pay = ny - (-0.48)
    bay = 0.16 - (-0.48)
    t = np.clip(pay / bay, 0.0, 1.0)
    d_ptr = np.sqrt(pax * pax + (pay - bay * t) ** 2) - 0.105
    ptr_region = smoothstep(0.04, -0.02, d_ptr)

    # Generous region around the skirt triangle (12 o'clock rim)
    d_tri = np.sqrt(nx * nx + (ny - (-0.845)) ** 2) - 0.115
    tri_region = smoothstep(0.04, -0.02, d_tri)

    exclude_mask = np.clip(np.maximum(ptr_region, tri_region), 0.0, 1.0)

    # Tight pixel-accurate inlay mask based on perceptual sRGB luminance contrast
    lum = (
        0.299 * orig_srgb[..., 0]
        + 0.587 * orig_srgb[..., 1]
        + 0.114 * orig_srgb[..., 2]
    )
    darkness = smoothstep(0.66, 0.46, lum)
    d_ptr_tight = np.sqrt(pax * pax + (pay - bay * t) ** 2) - 0.072
    ptr_tight = smoothstep(0.025, -0.01, d_ptr_tight)
    d_tri_tight = np.sqrt(nx * nx + (ny - (-0.845)) ** 2) - 0.095
    tri_tight = smoothstep(0.025, -0.01, d_tri_tight)

    inlay_mask = np.clip(np.maximum(ptr_tight, tri_tight) * darkness, 0.0, 1.0)
    return exclude_mask, inlay_mask


def fit_7fold_photometric_model(orig_srgb_rgba: np.ndarray):
    """
    Decompose `knob-cream.png` (256x256 RGBA float32) in linear light into:
      - A(x, y, 3): delit linear albedo + ambient occlusion (0th harmonic)
      - B1(x, y, 3), C1(x, y, 3): 1st world-space linear lighting harmonic (cos(psi), sin(psi))
      - residual(x, y, 3): subtle real surface micro-texture (scratches/grain)
      - inlay_mask(x, y): tight mask of ONLY the dark pointer bar & skirt triangle
    """
    h, w, _ = orig_srgb_rgba.shape
    alpha = orig_srgb_rgba[..., 3]
    orig_lin_rgba = np.empty_like(orig_srgb_rgba)
    orig_lin_rgba[..., :3] = srgb_to_linear(orig_srgb_rgba[..., :3])
    orig_lin_rgba[..., 3] = alpha

    ys_nz, xs_nz = np.nonzero(alpha > 0.5)
    cx = float(xs_nz.mean())
    cy = float(ys_nz.mean())
    r_norm = 0.5 * (float(xs_nz.max() - xs_nz.min()) + float(ys_nz.max() - ys_nz.min())) * 0.5

    exclude_mask, inlay_mask = build_feature_masks(orig_srgb_rgba, cx, cy, r_norm)
    valid_weight = 1.0 - exclude_mask

    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    dx = xs - cx
    dy = ys - cy
    phi = np.arctan2(dy, dx)

    # Sample the 7 rotationally equivalent positions psi_k = phi + k * (2*pi / 7) in linear light
    samples_rgb = np.zeros((N_FLUTES, h, w, 3), dtype=np.float32)
    samples_w = np.zeros((N_FLUTES, h, w), dtype=np.float32)
    cos1 = np.zeros((N_FLUTES, h, w), dtype=np.float32)
    sin1 = np.zeros((N_FLUTES, h, w), dtype=np.float32)

    valid_img = valid_weight[..., None]
    for k in range(N_FLUTES):
        ang = k * (2.0 * math.pi / N_FLUTES)
        ca, sa = math.cos(ang), math.sin(ang)
        sx = cx + dx * ca - dy * sa
        sy = cy + dx * sa + dy * ca
        samp = bilinear_sample(orig_lin_rgba, sx, sy)
        w_k = bilinear_sample(valid_img, sx, sy)[..., 0]
        samples_rgb[k] = samp[..., :3]
        samples_w[k] = w_k

        psi_k = phi + ang
        cos1[k] = np.cos(psi_k)
        sin1[k] = np.sin(psi_k)

    # Overdetermined weighted least squares per pixel for 3 unknowns [A, B1, C1]
    # from 6..7 valid flute samples -> physically exact in linear light, zero ringing!
    basis = np.stack([np.ones_like(cos1), cos1, sin1], axis=-1)
    w_exp = samples_w[..., None]
    wb = basis * w_exp
    M = np.einsum("khwi,khwj->hwij", wb, basis)
    reg = np.diag([1e-4, 2e-3, 2e-3]).astype(np.float32)
    M += reg[None, None, :, :]

    rhs = np.einsum("khwi,khwc->hwic", wb, samples_rgb)
    coeffs = np.linalg.solve(M, rhs)

    A = coeffs[..., 0, :]
    B1 = coeffs[..., 1, :]
    C1 = coeffs[..., 2, :]

    # Fill the tiny central disc where all 7 rotations overlap the pointer bar
    r_px = np.sqrt(dx * dx + dy * dy) / r_norm
    ring_mask = (r_px >= 0.18) & (r_px <= 0.28) & (valid_weight > 0.8)
    center_A = A[ring_mask].mean(axis=0)
    center_B1 = B1[ring_mask].mean(axis=0)
    center_C1 = C1[ring_mask].mean(axis=0)
    w_sum = samples_w.sum(axis=0)
    low_cov = smoothstep(2.5, 0.5, w_sum)[..., None]
    A = A * (1.0 - low_cov) + center_A[None, None, :] * low_cov
    B1 = B1 * (1.0 - low_cov) + center_B1[None, None, :] * low_cov
    C1 = C1 * (1.0 - low_cov) + center_C1[None, None, :] * low_cov

    recon0 = A + B1 * np.cos(phi)[..., None] + C1 * np.sin(phi)[..., None]
    residual = (
        np.clip(orig_lin_rgba[..., :3] - recon0, -0.035, 0.035)
        * 0.35
        * (1.0 - exclude_mask)[..., None]
    )

    return {
        "cx": cx,
        "cy": cy,
        "r_norm": r_norm,
        "orig_lin_rgba": orig_lin_rgba,
        "A": A,
        "B1": B1,
        "C1": C1,
        "recon0": recon0,
        "residual": residual,
        "inlay_mask": inlay_mask,
    }


def render_relit_frame(model: dict, angle_deg: float, out_size: int) -> Image.Image:
    orig_lin_rgba = model["orig_lin_rgba"]
    h, w, _ = orig_lin_rgba.shape
    cx, cy = model["cx"], model["cy"]

    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    wx = xs - cx
    wy = ys - cy

    # Inverse-rotate world coords (wx, wy) by -theta -> local knob coords (lx, ly)
    theta = math.radians(angle_deg)
    ct, st = math.cos(theta), math.sin(theta)
    lx = cx + wx * ct + wy * st
    ly = cy - wx * st + wy * ct

    psi = np.arctan2(wy, wx)
    c1 = np.cos(psi)[..., None]
    s1 = np.sin(psi)[..., None]

    A = bilinear_sample(model["A"], lx, ly)
    B1 = bilinear_sample(model["B1"], lx, ly)
    C1 = bilinear_sample(model["C1"], lx, ly)
    res = bilinear_sample(model["residual"], lx, ly)
    recon0_rot = bilinear_sample(model["recon0"], lx, ly)

    # Evaluate linear world-space studio lighting at the new rotated world angle `psi`
    relit_body_lin = A + LIGHT_CONTRAST_BOOST * (B1 * c1 + C1 * s1) + res

    # Sample ONLY the dark pointer bar & skirt triangle inlay in linear space
    orig_rot = bilinear_sample(orig_lin_rgba, lx, ly)
    imask = bilinear_sample(model["inlay_mask"][..., None], lx, ly)[..., 0]

    # Modulate inlay brightness by the local linear world-space lighting ratio
    body_lum_new = (
        0.2126 * relit_body_lin[..., 0]
        + 0.7152 * relit_body_lin[..., 1]
        + 0.0722 * relit_body_lin[..., 2]
    )
    body_lum_orig = (
        0.2126 * recon0_rot[..., 0]
        + 0.7152 * recon0_rot[..., 1]
        + 0.0722 * recon0_rot[..., 2]
    )
    light_ratio = np.clip(body_lum_new / np.maximum(body_lum_orig, 0.05), 0.65, 1.35)[..., None]
    inlay_lin = orig_rot[..., :3] * light_ratio

    # Subtle world-space top-lit inner bevel on the rotated pointer/triangle rim
    di_dx = (np.roll(imask, -1, axis=1) - np.roll(imask, 1, axis=1)) * 0.5
    di_dy = (np.roll(imask, -1, axis=0) - np.roll(imask, 1, axis=0)) * 0.5
    rim_shade_lin = np.clip(-di_dy * 0.08 - di_dx * 0.02, -0.035, 0.035)[..., None]

    fm = imask[..., None]
    final_lin = relit_body_lin * (1.0 - fm) + (inlay_lin + rim_shade_lin) * fm
    final_srgb = linear_to_srgb(final_lin)
    final_alpha = np.clip(orig_rot[..., 3], 0.0, 1.0)

    # Zero out RGB in fully transparent pixels -> eliminates mipmap dark fringe & improves PNG compression
    alpha_u8 = np.round(final_alpha * 255.0).astype(np.uint8)
    rgb_u8 = np.round(final_srgb * 255.0).astype(np.uint8)
    rgb_u8[alpha_u8 == 0] = 0

    rgba = np.zeros((h, w, 4), dtype=np.uint8)
    rgba[..., :3] = rgb_u8
    rgba[..., 3] = alpha_u8

    img = Image.fromarray(rgba, mode="RGBA")
    if out_size != w:
        img = img.resize((out_size, out_size), Image.Resampling.LANCZOS)
        # Re-zero transparent RGB after Lanczos resample for maximum PNG compressibility
        arr_small = np.array(img)
        arr_small[arr_small[..., 3] == 0, :3] = 0
        img = Image.fromarray(arr_small, mode="RGBA")
    return img


def main():
    repo_root = Path(__file__).resolve().parent.parent
    src_path = repo_root / "docs" / "ui-preview" / "plates" / "knob-cream.png"
    out_path = repo_root / "docs" / "ui-preview" / "plates" / "knob-cream-filmstrip.png"

    prev_bytes = out_path.stat().st_size if out_path.exists() else 0

    orig_im = Image.open(src_path).convert("RGBA")
    orig_rgba = np.array(orig_im, dtype=np.float32) / 255.0
    model = fit_7fold_photometric_model(orig_rgba)

    sheet_w = GRID_COLS * FRAME_SIZE
    sheet_h = GRID_ROWS * FRAME_SIZE
    sheet = Image.new("RGBA", (sheet_w, sheet_h), (0, 0, 0, 0))

    for idx in range(FRAME_COUNT):
        t = idx / (FRAME_COUNT - 1)
        angle_deg = ANGLE_MIN_DEG + t * (ANGLE_MAX_DEG - ANGLE_MIN_DEG)
        frame = render_relit_frame(model, angle_deg, FRAME_SIZE)
        col = idx % GRID_COLS
        row = idx // GRID_COLS
        sheet.paste(frame, (col * FRAME_SIZE, row * FRAME_SIZE))

    # Quantize to an optimal 256-color RGBA palette (FASTOCTREE) for ~86% smaller
    # embedded asset weight across Desktop, WASM, and iOS with virtually identical fidelity.
    sheet_out = sheet.quantize(
        colors=256,
        method=Image.Quantize.FASTOCTREE,
        dither=Image.Dither.FLOYDSTEINBERG,
    )
    sheet_out.save(out_path, format="PNG", optimize=True, compress_level=9)
    new_bytes = out_path.stat().st_size
    delta_str = ""
    if prev_bytes > 0:
        delta_pct = (new_bytes - prev_bytes) / prev_bytes * 100.0
        delta_str = f" ({delta_pct:+.1f}% vs {prev_bytes / 1024.0:.1f} KiB)"
    print(
        f"Generated {out_path} ({sheet_w}x{sheet_h}, {FRAME_COUNT} frames, "
        f"{new_bytes / 1024.0:.1f} KiB{delta_str})"
    )

    # Save a 4-panel comparison: [Original 0°] [Relit -135°] [Relit 0°] [Relit +135°]
    preview = Image.new("RGBA", (FRAME_SIZE * 4 + 40, FRAME_SIZE + 16), (28, 23, 12, 255))
    orig_small = orig_im.resize((FRAME_SIZE, FRAME_SIZE), Image.Resampling.LANCZOS)
    preview.alpha_composite(orig_small, (8, 8))
    for i, angle in enumerate([-135.0, 0.0, 135.0]):
        fr = render_relit_frame(model, angle, FRAME_SIZE)
        preview.alpha_composite(fr, (8 + (i + 1) * (FRAME_SIZE + 8), 8))
    preview_path = repo_root / "target" / "knob_filmstrip_preview.png"
    preview_path.parent.mkdir(parents=True, exist_ok=True)
    preview.save(preview_path, format="PNG")
    print(f"Saved 4-panel comparison (orig vs -135/0/+135) to {preview_path}")


if __name__ == "__main__":
    main()
