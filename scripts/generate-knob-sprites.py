#!/usr/bin/env python3
"""
Reusable Knob Sprite-Sheet Generator & Physics Audit Pipeline for AIDA-X & Lite Pedals.

Pre-renders an N x N (default 9x9 = 81 frames, -135 deg .. +135 deg) photorealistic knob
sprite sheet at the full native resolution of the input studio-lit knob PNG.

Physics rules:
  1. Zero-Averaging Azimuthal Harmonic Delit (k = 1, 2, 3 per radial ring, orthogonal to
     6- or 7-flute geometry -> ZERO rotational averaging, 100% razor-sharp edges).
  2. Natural ~36% pointer shading (`ptr_lf = clip(lf_field, 0.72, 1.12)`) so the painted
     pointer bar / 12-o'clock indicator darkens realistically in shadow while staying crisp.
  3. 2-stage stationary studio cast shadow: tight pitch-dark Contact-AO at the skirt foot
     (stronger on the shadow side, alpha up to 0.88) + soft directional Umbra/Penumbra
     projected along (--shadow-dx, --shadow-dy).
  4. Optional 5-angle contact sheet (`--audit-chassis` + `--audit-out`) compositing
     -135°, -67.5°, 0°, +67.5°, +135° directly onto the real faceplate texture.
"""

import argparse
import os
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

MIN_DEG = -135.0
MAX_DEG = 135.0


def smoothstep(edge0: float, edge1: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def detect_pointer_mode(lum: np.ndarray, alpha: np.ndarray) -> str:
    """Auto-detect light vs. dark pointer based on median body luminance."""
    body_lum = lum[alpha > 200]
    median_lum = float(np.median(body_lum)) if body_lum.size > 0 else 128.0
    return "dark" if median_lum >= 120.0 else "light"


def build_sprite_sheet(
    in_path: str,
    out_path: str,
    grid: int = 9,
    pointer_mode: str = "auto",
    tint_mode: str = "preserve",
    shadow_dx: float = 0.065,
    shadow_dy: float = 0.145,
    audit_chassis: str | None = None,
    audit_out: str | None = None,
) -> None:
    im = Image.open(in_path).convert("RGBA")
    arr = np.array(im, dtype=np.float32)
    h, w, _ = arr.shape
    frame_size = max(w, h)
    num_frames = grid * grid

    alpha = arr[..., 3]
    ys, xs = np.where(alpha > 10)
    cx, cy = (xs.min() + xs.max()) / 2.0, (ys.min() + ys.max()) / 2.0
    rad = max((xs.max() - xs.min()) / 2.0, (ys.max() - ys.min()) / 2.0)

    yy, xx = np.mgrid[0:h, 0:w]
    dx = (xx - cx) / rad
    dy = (yy - cy) / rad
    r = np.hypot(dx, dy)
    theta = np.arctan2(dy, dx)

    rgb = arr[..., :3]
    lum = 0.299 * rgb[..., 0] + 0.587 * rgb[..., 1] + 0.114 * rgb[..., 2]
    sat = rgb.max(axis=-1) - rgb.min(axis=-1)

    resolved_ptr = (
        detect_pointer_mode(lum, alpha) if pointer_mode == "auto" else pointer_mode
    )

    if resolved_ptr == "dark":
        # Dark central pointer bar + dark 12-o'clock skirt triangle on light Bakelite knob
        in_ptr_box = (
            (np.abs(xx - cx) <= rad * 0.105)
            & (yy <= cy + rad * 0.22)
            & (yy >= cy - rad * 1.03)
        )
        is_ptr = in_ptr_box & (lum < 115.0)
    else:
        # Light / saturated orange pointer bar at 12 o'clock on dark charcoal/black knob
        in_ptr_box = (
            (np.abs(xx - cx) <= rad * 0.092)
            & (yy <= cy + rad * 0.08)
            & (yy >= cy - rad * 1.03)
        )
        is_ptr = in_ptr_box & ((lum > 140.0) | (sat > 35.0))

    ptr_exclude = (
        np.array(
            Image.fromarray((is_ptr.astype(np.uint8) * 255)).filter(
                ImageFilter.MaxFilter(5)
            ),
            dtype=np.float32,
        )
        > 10
    )

    # 1. Fit low-frequency studio lighting harmonics k = 1, 2, 3 per radial ring
    #    (orthogonal to 6- or 7-flute geometry -> ZERO rotational averaging!)
    nbins = 48
    r_edges = np.linspace(0.0, 1.02, nbins + 1)
    r_centers = 0.5 * (r_edges[:-1] + r_edges[1:])
    coefs = np.zeros((nbins, 7), dtype=np.float32)
    valid_base = (alpha > 180) & (~ptr_exclude)
    default_c0 = 180.0 if resolved_ptr == "dark" else 50.0

    for i in range(nbins):
        m = valid_base & (r >= r_edges[i]) & (r < r_edges[i + 1])
        if m.sum() < 30:
            coefs[i] = coefs[i - 1] if i > 0 else [default_c0, 0, 0, 0, 0, 0, 0]
            continue
        th = theta[m]
        y_val = lum[m]
        A = np.column_stack(
            [
                np.ones_like(th),
                np.cos(th),
                np.sin(th),
                np.cos(2 * th),
                np.sin(2 * th),
                np.cos(3 * th),
                np.sin(3 * th),
            ]
        )
        c, _, _, _ = np.linalg.lstsq(A, y_val, rcond=None)
        coefs[i] = c

    k = np.array([1, 4, 6, 4, 1], dtype=np.float32)
    k /= k.sum()
    for col_i in range(7):
        for _ in range(3):
            coefs[:, col_i] = np.convolve(
                np.pad(coefs[:, col_i], 2, mode="edge"), k, mode="valid"
            )

    c0 = np.interp(r, r_centers, coefs[:, 0])
    illum = (
        c0
        + np.interp(r, r_centers, coefs[:, 1]) * np.cos(theta)
        + np.interp(r, r_centers, coefs[:, 2]) * np.sin(theta)
        + np.interp(r, r_centers, coefs[:, 3]) * np.cos(2 * theta)
        + np.interp(r, r_centers, coefs[:, 4]) * np.sin(2 * theta)
        + np.interp(r, r_centers, coefs[:, 5]) * np.cos(3 * theta)
        + np.interp(r, r_centers, coefs[:, 6]) * np.sin(3 * theta)
    )
    illum_clamped = np.clip(illum, 14.0, 245.0)
    # Prevent highlight clipping on bright cream knobs while retaining full range on dark knobs
    lf_lo, lf_hi = (0.76, 1.24) if resolved_ptr == "dark" else (0.32, 2.5)
    lf_field = np.clip(illum_clamped / np.maximum(c0, 12.0), lf_lo, lf_hi)

    # Zero-averaging delit image: exact original pixels divided by smooth studio LightField
    ptr_soft = (
        np.array(
            Image.fromarray((is_ptr.astype(np.uint8) * 255)).filter(
                ImageFilter.GaussianBlur(0.8)
            ),
            dtype=np.float32,
        )
        / 255.0
    )
    eff_inv = (1.0 / lf_field) * (1.0 - ptr_soft) + 1.0 * ptr_soft
    delit_raw = np.clip(rgb * eff_inv[..., None], 0, 255)

    if tint_mode == "neutral":
        # Remove 8-bit dark-shadow quantization color cast on dark charcoal polymer
        delit_gray = (
            0.299 * delit_raw[..., 0]
            + 0.587 * delit_raw[..., 1]
            + 0.114 * delit_raw[..., 2]
        )
        charcoal_rgb = np.stack(
            [delit_gray * 0.99, delit_gray * 1.00, delit_gray * 1.018], axis=-1
        )
        delit_rgb = np.clip(
            charcoal_rgb * (1.0 - ptr_soft[..., None])
            + delit_raw * ptr_soft[..., None],
            0,
            255,
        )
    else:
        # Preserve warm cream-Bakelite base hue while stabilizing dark-shadow chrominance cast
        body_mask = valid_base & (r < 0.92)
        if body_mask.sum() > 50:
            mean_rgb = delit_raw[body_mask].mean(axis=0)
            mean_gray = float(
                0.299 * mean_rgb[0] + 0.587 * mean_rgb[1] + 0.114 * mean_rgb[2]
            )
            hue_ratio = mean_rgb / max(mean_gray, 1.0)
            delit_gray = (
                0.299 * delit_raw[..., 0]
                + 0.587 * delit_raw[..., 1]
                + 0.114 * delit_raw[..., 2]
            )
            stabilized = np.clip(delit_gray[..., None] * hue_ratio[None, None, :], 0, 255)
            # Only blend stabilization in deep shadow zones (lf_field < 0.92) to keep natural patina
            shadow_weight = smoothstep(0.94, 0.78, lf_field) * (1.0 - ptr_soft) * 0.45
            delit_rgb = (
                delit_raw * (1.0 - shadow_weight[..., None])
                + stabilized * shadow_weight[..., None]
            )
        else:
            delit_rgb = delit_raw

    delit_im = Image.fromarray(
        np.concatenate([delit_rgb, alpha[..., None]], axis=-1).astype(np.uint8), "RGBA"
    )

    # 2x Supersampling rotation for razor-sharp fluted edges
    ss = 2
    delit_hi = delit_im.resize((w * ss, h * ss), resample=Image.LANCZOS)
    cx_hi, cy_hi = cx * ss, cy * ss

    # 2-stage stationary studio cast shadow (matching chassis overhead-top-left key light):
    # (1) Tight pitch-dark Contact-AO at skirt foot (alpha up to 0.88, stronger on shadow side)
    s_len = max(float(np.hypot(shadow_dx, shadow_dy)), 1e-4)
    sdx_n, sdy_n = shadow_dx / s_len, shadow_dy / s_len
    shadow_side = np.clip(0.55 + 0.45 * (dx * sdx_n + dy * sdy_n), 0.25, 1.0)
    contact_ao = smoothstep(1.055, 0.955, r) * 0.88 * shadow_side
    # (2) Soft directional Umbra + Penumbra projected along (shadow_dx, shadow_dy)
    r_cast_umbra = np.hypot(
        (xx - (cx + rad * shadow_dx)) / rad,
        (yy - (cy + rad * shadow_dy)) / rad,
    )
    r_cast_penumbra = np.hypot(
        (xx - (cx + rad * (shadow_dx * 1.30))) / rad,
        (yy - (cy + rad * (shadow_dy * 1.28))) / rad,
    )
    cast_umbra = smoothstep(1.06, 0.86, r_cast_umbra) * 0.74
    cast_penumbra = smoothstep(1.19, 0.84, r_cast_penumbra) * 0.42
    bg_shadow_a = np.clip(
        np.maximum(contact_ao, np.maximum(cast_umbra, cast_penumbra)), 0.0, 0.88
    )

    sheet = Image.new("RGBA", (grid * frame_size, grid * frame_size), (0, 0, 0, 0))

    for idx in range(num_frames):
        deg = MIN_DEG + (MAX_DEG - MIN_DEG) * (idx / (num_frames - 1))
        rot_hi = delit_hi.rotate(-deg, resample=Image.BICUBIC, center=(cx_hi, cy_hi))
        rot = np.array(rot_hi.resize((w, h), resample=Image.LANCZOS), dtype=np.float32)

        r_lum = 0.299 * rot[..., 0] + 0.587 * rot[..., 1] + 0.114 * rot[..., 2]
        if resolved_ptr == "dark":
            r_ptr = np.clip((115.0 - r_lum) / 45.0, 0.0, 1.0) * (rot[..., 3] > 100)
        else:
            r_sat = rot[..., :3].max(axis=-1) - rot[..., :3].min(axis=-1)
            r_ptr = np.clip(
                np.maximum((r_sat - 35.0) / 30.0, (r_lum - 148.0) / 40.0), 0.0, 1.0
            )

        # Natural ~36% pointer response to stationary studio LightField (0.72..1.12)
        ptr_lf = np.clip(lf_field, 0.72, 1.12)
        eff_lf = lf_field * (1.0 - r_ptr) + (0.64 + 0.36 * ptr_lf) * r_ptr
        lit_rgb = np.clip(rot[..., :3] * eff_lf[..., None], 0.0, 255.0)
        body_a = rot[..., 3] / 255.0

        # Composite lit knob over stationary 2-stage cast shadow (straight RGBA)
        out_a = bg_shadow_a + (1.0 - bg_shadow_a) * body_a
        safe_a = np.maximum(out_a, 1e-4)
        out_rgb = np.clip((lit_rgb * body_a[..., None]) / safe_a[..., None], 0.0, 255.0)

        out_a_u8 = np.clip(np.round(out_a * 255.0), 0, 255).astype(np.uint8)
        out_rgb_u8 = np.clip(np.round(out_rgb), 0, 255).astype(np.uint8)
        out_rgb_u8[out_a_u8 == 0] = 0

        frame_arr = np.concatenate([out_rgb_u8, out_a_u8[..., None]], axis=-1)
        frame_im = Image.fromarray(frame_arr, "RGBA")
        if w != frame_size or h != frame_size:
            frame_im = frame_im.resize((frame_size, frame_size), resample=Image.LANCZOS)

        col = idx % grid
        row = idx // grid
        sheet.paste(frame_im, (col * frame_size, row * frame_size))

    os.makedirs(os.path.dirname(out_path) or ".", exist_ok=True)
    sheet.save(out_path, optimize=True)
    size_kb = os.path.getsize(out_path) / 1024.0
    print(
        f"Generated {out_path} ({grid}x{grid}={num_frames} frames @ {frame_size}px, "
        f"pointer={resolved_ptr}, tint={tint_mode}, shadow=({shadow_dx:.3f},{shadow_dy:.3f}), "
        f"{size_kb:.0f} KB)"
    )

    if audit_chassis and audit_out:
        generate_physics_audit(sheet, grid, frame_size, audit_chassis, audit_out)


def generate_physics_audit(
    sheet: Image.Image,
    grid: int,
    frame_size: int,
    chassis_path: str,
    audit_out: str,
) -> None:
    """
    Generate a 5-angle contact sheet (-135°, -67.5°, 0°, +67.5°, +135°) composited
    directly onto the real chassis/faceplate texture for visual physics verification.
    """
    chassis = Image.open(chassis_path).convert("RGBA")
    cw, ch = chassis.size

    # Crop a clean horizontal faceplate strip from the lower-center faceplate band (~70%..92% height)
    band_top = int(ch * 0.68)
    band_bot = int(ch * 0.90)
    band_left = int(cw * 0.14)
    band_right = int(cw * 0.86)
    faceplate_crop = chassis.crop((band_left, band_top, band_right, band_bot))

    cell_pad = 24
    tile_w = frame_size + cell_pad * 2
    tile_h = frame_size + cell_pad * 2 + 28
    audit_w = tile_w * 5
    audit_h = tile_h

    # Stretch/tile the real faceplate crop across the 5-angle audit strip
    bg = faceplate_crop.resize((audit_w, audit_h), resample=Image.LANCZOS)
    draw = ImageDraw.Draw(bg)

    num_frames = grid * grid
    angles = [-135.0, -67.5, 0.0, 67.5, 135.0]
    for i, deg in enumerate(angles):
        t = (deg - MIN_DEG) / (MAX_DEG - MIN_DEG)
        f_idx = int(round(t * (num_frames - 1)))
        f_idx = max(0, min(num_frames - 1, f_idx))
        col = f_idx % grid
        row = f_idx // grid
        frame = sheet.crop(
            (
                col * frame_size,
                row * frame_size,
                (col + 1) * frame_size,
                (row + 1) * frame_size,
            )
        )
        px = i * tile_w + cell_pad
        py = cell_pad
        bg.alpha_composite(frame, (px, py))
        lbl = f"{deg:+.1f}° (f{f_idx:02d})"
        draw.text((px + frame_size // 2 - 42, py + frame_size + 8), lbl, fill=(219, 216, 206, 255))

    os.makedirs(os.path.dirname(audit_out) or ".", exist_ok=True)
    bg.save(audit_out, format="PNG")
    print(f"Saved 5-angle faceplate physics audit to {audit_out} ({audit_w}x{audit_h})")


def parse_args() -> argparse.Namespace:
    repo_root = Path(__file__).resolve().parent.parent
    plates_dir = repo_root / "docs" / "ui-preview" / "plates"

    parser = argparse.ArgumentParser(
        description="Zero-averaging harmonic-delit knob sprite-sheet generator & physics audit pipeline."
    )
    parser.add_argument(
        "--input",
        default=str(plates_dir / "knob-cream.png"),
        help="Input studio-lit knob PNG (default: docs/ui-preview/plates/knob-cream.png)",
    )
    parser.add_argument(
        "--output",
        default=str(plates_dir / "knob-cream-strip.png"),
        help="Output N x N sprite-sheet PNG (default: docs/ui-preview/plates/knob-cream-strip.png)",
    )
    parser.add_argument(
        "--grid",
        type=int,
        default=9,
        help="Grid dimension N for N x N frames (default: 9 -> 81 frames)",
    )
    parser.add_argument(
        "--pointer",
        choices=["auto", "light", "dark"],
        default="auto",
        help="Pointer polarity: light (bright/orange on dark), dark (black on cream), or auto",
    )
    parser.add_argument(
        "--tint",
        choices=["neutral", "preserve"],
        default="preserve",
        help="Body tint mode: neutral (charcoal polymer) or preserve (warm cream Bakelite)",
    )
    parser.add_argument(
        "--shadow-dx",
        type=float,
        default=0.065,
        help="Horizontal cast-shadow offset as fraction of knob radius (default: 0.065)",
    )
    parser.add_argument(
        "--shadow-dy",
        type=float,
        default=0.145,
        help="Vertical cast-shadow offset as fraction of knob radius (default: 0.145)",
    )
    parser.add_argument(
        "--audit-chassis",
        default=None,
        help="Optional faceplate/chassis PNG for 5-angle visual physics audit",
    )
    parser.add_argument(
        "--audit-out",
        default=None,
        help="Optional output path for the 5-angle physics audit PNG",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    build_sprite_sheet(
        in_path=args.input,
        out_path=args.output,
        grid=args.grid,
        pointer_mode=args.pointer,
        tint_mode=args.tint,
        shadow_dx=args.shadow_dx,
        shadow_dy=args.shadow_dy,
        audit_chassis=args.audit_chassis,
        audit_out=args.audit_out,
    )


if __name__ == "__main__":
    main()
