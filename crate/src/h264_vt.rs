//! Low-latency H.264 Annex-B hardware/native video encoder for `kuku-remote` (`VideoFrameCodec::H264AnnexB`):
//! - **macOS**: Apple `VideoToolbox` (`kVTCompressionPropertyKey_RealTime = true`, zero B-frames,
//!   `DataRateLimits` 1.5x burst smoothing, Baseline AutoLevel).
//! - **Windows**: Microsoft `Media Foundation` (`CLSID_CMSH264EncoderMFT` / `MFT_CATEGORY_VIDEO_ENCODER`,
//!   `CODECAPI_AVLowLatencyMode = VARIANT_TRUE`, zero B-frames, Baseline Annex-B with cached SPS+PPS).
//! - **Other targets** (Android/Linux/iOS controllers): clean no-op stub (Android hosts use `MediaCodec`
//!   Surface encoding via `RemoteHostBackend::latest_h264_frame`).

/// Computes proportional even dimensions `(dst_w, dst_h)` bounded by `max_short_edge_px` on the
/// short edge (`0` = keep native even dimensions within the `4096`-px H.264 hardware encoder/decoder
/// single-axis silicon limit):
/// - `short_cap <= 1088`: bounds long edge to `(short_cap * 16 / 9).min(1920)` so 1080p streams stay
///   strictly within H.264 Level 4.2 (`<= 8,192` macroblocks) across all WebCodecs decoders.
/// - `short_cap > 1088` (Level 5.0/5.1/5.2 `2K` / `4K`): bounds long edge to `(short_cap * 22 / 9).min(4096)`
///   so `3440x1440` (21:9 2K ultrawide) and `3200x1440` (20:9 2K phone) stay `1:1` unscaled at `1440`,
///   and preserves 16:10 2.5K (`2560x1600` WQXGA) `1:1` unscaled whenever `short_cap >= 1440`.
pub fn compute_scaled_even_dims(src_w: u32, src_h: u32, max_short_edge_px: u32) -> (u32, u32) {
    const H264_HW_MAX_AXIS: u32 = 4096;
    let w = src_w.clamp(16, 16_384);
    let h = src_h.clamp(16, 16_384);
    if max_short_edge_px == 0 {
        let long_edge = w.max(h);
        if long_edge <= H264_HW_MAX_AXIS {
            return ((w & !1).max(16), (h & !1).max(16));
        }
        let num = u128::from(H264_HW_MAX_AXIS);
        let den = u128::from(long_edge);
        let dw = ((((u128::from(w) * num + (den / 2)) / den) as u32) & !1)
            .clamp(16, H264_HW_MAX_AXIS);
        let dh = ((((u128::from(h) * num + (den / 2)) / den) as u32) & !1)
            .clamp(16, H264_HW_MAX_AXIS);
        return (dw, dh);
    }
    let short_cap = max_short_edge_px.clamp(160, H264_HW_MAX_AXIS);
    let long_cap = if short_cap <= 1088 {
        // Strict H.264 Level 4.2 ceiling (`120 * 68 = 8,160 <= 8,192` macroblocks)
        (((u64::from(short_cap) * 16) / 9)
            .max(u64::from(short_cap))
            .min(1920)) as u32
    } else {
        (((u64::from(short_cap) * 22) / 9)
            .max(u64::from(short_cap))
            .min(u64::from(H264_HW_MAX_AXIS))) as u32
    };
    let short_edge = w.min(h);
    let long_edge = w.max(h);
    if (short_edge <= short_cap && long_edge <= long_cap)
        || (short_cap >= 1440 && short_edge <= 1600 && long_edge <= 2560)
    {
        return ((w & !1).max(16), (h & !1).max(16));
    }
    // Scale proportionally by the tighter of `short_cap / short_edge` and `long_cap / long_edge`.
    let (num, den) = if u128::from(short_cap) * u128::from(long_edge)
        <= u128::from(long_cap) * u128::from(short_edge)
    {
        (u128::from(short_cap), u128::from(short_edge))
    } else {
        (u128::from(long_cap), u128::from(long_edge))
    };
    let max_even = (long_cap & !1).max(16);
    let dw = ((((u128::from(w) * num + (den / 2)) / den) as u32) & !1).clamp(16, max_even);
    let dh = ((((u128::from(h) * num + (den / 2)) / den) as u32) & !1).clamp(16, max_even);
    (dw, dh)
}

/// Computes quality-coupled H.264 `(qp_min, qp_max, quality_pct)` bounds (`QP` in `0..=51`)
/// from coded dimensions and target bitrate (`ratio = bitrate_bps / base_bitrate(w, h)` in `[0.0, 2.0]`).
pub fn calc_h264_q_values(width: u32, height: u32, bitrate_bps: u32) -> (u32, u32, u32) {
    let pixels = u64::from(width.max(16)) * u64::from(height.max(16));
    let base_bps = ((pixels * 6_000_000) / (1920 * 1080)).clamp(800_000, 24_000_000) as f32;
    let ratio = (bitrate_bps as f32 / base_bps).clamp(0.0, 2.0);
    let t = (ratio * 0.5).clamp(0.0, 1.0);
    // Lerp `qp_min` (26 -> 12) and `qp_max` (42 -> 29) so high motion never degrades to QP 51 blocks.
    let qp_min = ((26.0 + (12.0 - 26.0) * t).round() as u32).clamp(10, 28);
    let qp_max = ((42.0 + (29.0 - 42.0) * t).round() as u32).clamp(qp_min + 6, 44);
    let quality_pct = ((35.0 + 60.0 * t).round() as u32).clamp(35, 95);
    (qp_min, qp_max, quality_pct)
}

#[cfg(any(target_os = "windows", test))]
#[inline]
fn bilinear_center_sample_coord(dst_idx: usize, src_len: usize, dst_len: usize) -> (usize, usize, u32) {
    if src_len <= 1 || dst_len == 0 {
        return (0, 0, 0);
    }
    let raw = (((2 * (dst_idx as u64) + 1) * (src_len as u64)) * 128) / (dst_len as u64);
    if raw <= 128 {
        return (0, 0, 0);
    }
    let pos = raw - 128;
    let max_idx = (src_len - 1) as u64;
    if (pos >> 8) >= max_idx {
        let last = src_len - 1;
        return (last, last, 0);
    }
    let s0 = (pos >> 8) as usize;
    let w = (pos & 0xff) as u32;
    let s1 = if w == 0 { s0 } else { s0 + 1 };
    (s0, s1, w)
}

#[cfg(any(target_os = "windows", test))]
#[inline]
fn blend_adjacent_rgba_groups<const SRC: usize, const DST: usize>(
    row0: &[[u8; 4]],
    row1: &[[u8; 4]],
    dst: &mut [[u8; 4]],
    wy: u32,
    weights: [u32; DST],
) {
    // For N+1 -> N, output i always interpolates input i and i+1 in its group.
    // Constant group sizes let the compiler unroll the loop without x-map lookups.
    for ((top, bottom), out) in row0
        .as_chunks::<SRC>()
        .0
        .iter()
        .zip(row1.as_chunks::<SRC>().0)
        .zip(dst.as_chunks_mut::<DST>().0)
    {
        for (i, x) in weights.iter().copied().enumerate() {
            for c in 0..3 {
                let a = u32::from(top[i][c]) * (256 - x) + u32::from(top[i + 1][c]) * x;
                let b = u32::from(bottom[i][c]) * (256 - x) + u32::from(bottom[i + 1][c]) * x;
                out[i][c] = ((a * (256 - wy) + b * wy + 32_768) >> 16) as u8;
            }
            out[i][3] = 255;
        }
    }
}

#[cfg(any(target_os = "windows", test))]
#[inline]
fn blend_rgba_bilinear_scanline(
    sx0: &[usize],
    sx1: &[usize],
    wx: &[u32],
    row0: &[u8],
    row1: &[u8],
    wy: u32,
    dst_row: &mut [u8],
) {
    if wy == 0 {
        for (((out_px, &s0_px), &s1_px), &w_x) in dst_row
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(sx0.iter())
            .zip(sx1.iter())
            .zip(wx.iter())
        {
            let s0 = s0_px * 4;
            let s1 = s1_px * 4;
            let inv_wx = 256 - w_x;
            out_px[0] = ((u32::from(row0[s0]) * inv_wx + u32::from(row0[s1]) * w_x + 128) >> 8) as u8;
            out_px[1] =
                ((u32::from(row0[s0 + 1]) * inv_wx + u32::from(row0[s1 + 1]) * w_x + 128) >> 8) as u8;
            out_px[2] =
                ((u32::from(row0[s0 + 2]) * inv_wx + u32::from(row0[s1 + 2]) * w_x + 128) >> 8) as u8;
            out_px[3] = 255;
        }
        return;
    }

    // Exact horizontal phases from bilinear_center_sample_coord. Vertical
    // weights remain independent, including when the output height is rounded.
    let top = row0.as_chunks::<4>().0;
    let bottom = row1.as_chunks::<4>().0;
    let dst = dst_row.as_chunks_mut::<4>().0;
    if top.len() * 2 == dst.len() * 3 {
        return blend_adjacent_rgba_groups::<3, 2>(top, bottom, dst, wy, [64, 192]);
    }
    if top.len() * 3 == dst.len() * 4 {
        return blend_adjacent_rgba_groups::<4, 3>(top, bottom, dst, wy, [42, 128, 213]);
    }

    let inv_wy = 256 - wy;
    for (((out_px, &s0_px), &s1_px), &w_x) in dst_row
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(sx0.iter())
        .zip(sx1.iter())
        .zip(wx.iter())
    {
        let s0 = s0_px * 4;
        let s1 = s1_px * 4;
        let inv_wx = 256 - w_x;

        let top_r = u32::from(row0[s0]) * inv_wx + u32::from(row0[s1]) * w_x;
        let bot_r = u32::from(row1[s0]) * inv_wx + u32::from(row1[s1]) * w_x;
        out_px[0] = ((top_r * inv_wy + bot_r * wy + 32_768) >> 16) as u8;

        let top_g = u32::from(row0[s0 + 1]) * inv_wx + u32::from(row0[s1 + 1]) * w_x;
        let bot_g = u32::from(row1[s0 + 1]) * inv_wx + u32::from(row1[s1 + 1]) * w_x;
        out_px[1] = ((top_g * inv_wy + bot_g * wy + 32_768) >> 16) as u8;

        let top_b = u32::from(row0[s0 + 2]) * inv_wx + u32::from(row0[s1 + 2]) * w_x;
        let bot_b = u32::from(row1[s0 + 2]) * inv_wx + u32::from(row1[s1 + 2]) * w_x;
        out_px[2] = ((top_b * inv_wy + bot_b * wy + 32_768) >> 16) as u8;

        out_px[3] = 255;
    }
}

/// Reusable L1-cached 2-row RGBA8 center-aligned bilinear / 2x2 area-box downscaler.
/// Guarantees each distinct source scanline is fetched/converted at most ONCE per frame while
/// preserving 1px ClearType & CJK UI strokes across `2x` (`4K -> 1080p`) and `1.5x` (`4K -> 2K`) scaling.
#[cfg(any(target_os = "windows", test))]
pub struct RgbaBilinearRowScaler {
    x_map_key: (u32, u32),
    sx0: Vec<usize>,
    sx1: Vec<usize>,
    wx: Vec<u32>,
    rgba_row_a: Vec<u8>,
    rgba_row_b: Vec<u8>,
}

#[cfg(any(target_os = "windows", test))]
impl Default for RgbaBilinearRowScaler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(target_os = "windows", test))]
impl RgbaBilinearRowScaler {
    pub const fn new() -> Self {
        Self {
            x_map_key: (0, 0),
            sx0: Vec::new(),
            sx1: Vec::new(),
            wx: Vec::new(),
            rgba_row_a: Vec::new(),
            rgba_row_b: Vec::new(),
        }
    }

    pub fn scale_rows_into<F>(
        &mut self,
        src_dims: (u32, u32),
        dst_dims: (u32, u32),
        dst_rgba: &mut [u8],
        mut load_rgba_row: F,
    ) where
        F: FnMut(usize, &mut [u8]),
    {
        let (src_w, src_h) = src_dims;
        let (dst_w, dst_h) = dst_dims;
        if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
            return;
        }
        let Some(src_row_rgba_bytes) = (src_w as usize).checked_mul(4) else {
            return;
        };
        let Some(dst_row_rgba_bytes) = (dst_w as usize).checked_mul(4) else {
            return;
        };
        let Some(total_dst_bytes) = dst_row_rgba_bytes.checked_mul(dst_h as usize) else {
            return;
        };
        if dst_rgba.len() < total_dst_bytes {
            return;
        }

        let dst_w_usize = dst_w as usize;
        if self.x_map_key != (src_w, dst_w) || self.wx.len() != dst_w_usize {
            self.x_map_key = (src_w, dst_w);
            self.sx0.clear();
            self.sx1.clear();
            self.wx.clear();
            self.sx0.reserve(dst_w_usize);
            self.sx1.reserve(dst_w_usize);
            self.wx.reserve(dst_w_usize);
            for dx in 0..dst_w_usize {
                let (s0, s1, w) = bilinear_center_sample_coord(dx, src_w as usize, dst_w_usize);
                self.sx0.push(s0);
                self.sx1.push(s1);
                self.wx.push(w);
            }
        }
        if self.rgba_row_a.len() < src_row_rgba_bytes {
            self.rgba_row_a.resize(src_row_rgba_bytes, 0);
        }
        if self.rgba_row_b.len() < src_row_rgba_bytes {
            self.rgba_row_b.resize(src_row_rgba_bytes, 0);
        }

        let mut cached_idx_a: Option<usize> = None;
        let mut cached_idx_b: Option<usize> = None;
        let src_h_usize = src_h as usize;
        let dst_h_usize = dst_h as usize;

        for (dy, dst_row) in dst_rgba[..total_dst_bytes]
            .chunks_exact_mut(dst_row_rgba_bytes)
            .enumerate()
        {
            let (sy0, sy1, wy) = bilinear_center_sample_coord(dy, src_h_usize, dst_h_usize);
            if sy0 == sy1 {
                let use_a = if cached_idx_a == Some(sy0) {
                    true
                } else if cached_idx_b == Some(sy0) {
                    false
                } else {
                    let pick_a = match (cached_idx_a, cached_idx_b) {
                        (None, _) => true,
                        (_, None) => false,
                        (Some(ia), Some(ib)) => ia <= ib,
                    };
                    if pick_a {
                        load_rgba_row(sy0, &mut self.rgba_row_a[..src_row_rgba_bytes]);
                        cached_idx_a = Some(sy0);
                        true
                    } else {
                        load_rgba_row(sy0, &mut self.rgba_row_b[..src_row_rgba_bytes]);
                        cached_idx_b = Some(sy0);
                        false
                    }
                };
                let row = if use_a {
                    &self.rgba_row_a[..src_row_rgba_bytes]
                } else {
                    &self.rgba_row_b[..src_row_rgba_bytes]
                };
                blend_rgba_bilinear_scanline(&self.sx0, &self.sx1, &self.wx, row, row, 0, dst_row);
            } else {
                let slot0_is_a = if cached_idx_a == Some(sy0) {
                    true
                } else if cached_idx_b == Some(sy0) {
                    false
                } else if cached_idx_b == Some(sy1) {
                    load_rgba_row(sy0, &mut self.rgba_row_a[..src_row_rgba_bytes]);
                    cached_idx_a = Some(sy0);
                    true
                } else if cached_idx_a == Some(sy1) {
                    load_rgba_row(sy0, &mut self.rgba_row_b[..src_row_rgba_bytes]);
                    cached_idx_b = Some(sy0);
                    false
                } else {
                    load_rgba_row(sy0, &mut self.rgba_row_a[..src_row_rgba_bytes]);
                    cached_idx_a = Some(sy0);
                    true
                };

                let (row0, row1) = if slot0_is_a {
                    if cached_idx_b != Some(sy1) {
                        load_rgba_row(sy1, &mut self.rgba_row_b[..src_row_rgba_bytes]);
                        cached_idx_b = Some(sy1);
                    }
                    (
                        &self.rgba_row_a[..src_row_rgba_bytes],
                        &self.rgba_row_b[..src_row_rgba_bytes],
                    )
                } else {
                    if cached_idx_a != Some(sy1) {
                        load_rgba_row(sy1, &mut self.rgba_row_a[..src_row_rgba_bytes]);
                        cached_idx_a = Some(sy1);
                    }
                    (
                        &self.rgba_row_b[..src_row_rgba_bytes],
                        &self.rgba_row_a[..src_row_rgba_bytes],
                    )
                };
                blend_rgba_bilinear_scanline(
                    &self.sx0,
                    &self.sx1,
                    &self.wx,
                    &row0[..src_row_rgba_bytes],
                    &row1[..src_row_rgba_bytes],
                    wy,
                    dst_row,
                );
            }
        }
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
#[inline(always)]
fn convert_rgba_row_pair_to_nv12_scalar_tail(
    r0: &[u8],
    r1: &[u8],
    px_start: usize,
    ew: usize,
    y_row0: &mut [u8],
    y_row1: &mut [u8],
    uv_row: &mut [u8],
) {
    for px in (px_start..ew).step_by(2) {
        let b00 = px * 4;
        let b01 = b00 + 4;
        let r_00 = i32::from(r0[b00]);
        let g_00 = i32::from(r0[b00 + 1]);
        let b_00 = i32::from(r0[b00 + 2]);

        let r_01 = i32::from(r0[b01]);
        let g_01 = i32::from(r0[b01 + 1]);
        let b_01 = i32::from(r0[b01 + 2]);

        let r_10 = i32::from(r1[b00]);
        let g_10 = i32::from(r1[b00 + 1]);
        let b_10 = i32::from(r1[b00 + 2]);

        let r_11 = i32::from(r1[b01]);
        let g_11 = i32::from(r1[b01 + 1]);
        let b_11 = i32::from(r1[b01 + 2]);

        // BT.709 studio-swing luma & chroma (`Y` in 16..235, `U/V` in 16..240)
        y_row0[px] = (((47 * r_00 + 157 * g_00 + 16 * b_00 + 128) >> 8) + 16).clamp(16, 235) as u8;
        y_row0[px + 1] =
            (((47 * r_01 + 157 * g_01 + 16 * b_01 + 128) >> 8) + 16).clamp(16, 235) as u8;
        y_row1[px] = (((47 * r_10 + 157 * g_10 + 16 * b_10 + 128) >> 8) + 16).clamp(16, 235) as u8;
        y_row1[px + 1] =
            (((47 * r_11 + 157 * g_11 + 16 * b_11 + 128) >> 8) + 16).clamp(16, 235) as u8;

        let r_avg = (r_00 + r_01 + r_10 + r_11 + 2) >> 2;
        let g_avg = (g_00 + g_01 + g_10 + g_11 + 2) >> 2;
        let b_avg = (b_00 + b_01 + b_10 + b_11 + 2) >> 2;

        uv_row[px] =
            (((-26 * r_avg - 87 * g_avg + 112 * b_avg + 128) >> 8) + 128).clamp(16, 240) as u8;
        uv_row[px + 1] =
            (((112 * r_avg - 102 * g_avg - 10 * b_avg + 128) >> 8) + 128).clamp(16, 240) as u8;
    }
}

/// Bit-exact AVX2 BT.709 studio-swing `RGBA -> NV12` row-pair kernel (`16x2` pixels per step).
#[cfg(all(
    target_arch = "x86_64",
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        test
    )
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
#[target_feature(enable = "avx2")]
unsafe fn convert_rgba_band_to_nv12_avx2(
    rgba: &[u8],
    src_stride: usize,
    ew: usize,
    y_start_row: usize,
    y_band: &mut [u8],
    uv_band: &mut [u8],
) {
    use std::arch::x86_64::{
        __m128i, __m256i, _mm_packus_epi16, _mm_storeu_si128, _mm256_add_epi16,
        _mm256_castsi256_si128, _mm256_extracti128_si256, _mm256_hadd_epi16, _mm256_loadu_si256,
        _mm256_maddubs_epi16, _mm256_max_epi16, _mm256_min_epi16, _mm256_packus_epi16,
        _mm256_permute4x64_epi64, _mm256_set1_epi8, _mm256_set1_epi16, _mm256_set1_epi32,
        _mm256_setr_epi8, _mm256_shuffle_epi8, _mm256_srai_epi16, _mm256_srli_epi16,
    };

    // Split G weight `157 = 78 + 79` across `[R, G, G, B]` so signed `i8` `pmaddubsw` never overflows!
    let shuf_rggb = _mm256_setr_epi8(
        0, 1, 1, 2, 4, 5, 5, 6, 8, 9, 9, 10, 12, 13, 13, 14,
        0, 1, 1, 2, 4, 5, 5, 6, 8, 9, 9, 10, 12, 13, 13, 14,
    );
    let weights_y = _mm256_set1_epi32(i32::from_le_bytes([47, 78, 79, 16]));
    let bias_y = _mm256_set1_epi16(128 + (16 << 8));

    // Group adjacent horizontal pixels into `[R0, R1, G0, G1, B0, B1, 0, 0]` for exact 2x2 box average.
    let shuf_pair = _mm256_setr_epi8(
        0, 4, 1, 5, 2, 6, -1, -1, 8, 12, 9, 13, 10, 14, -1, -1,
        0, 4, 1, 5, 2, 6, -1, -1, 8, 12, 9, 13, 10, 14, -1, -1,
    );
    let ones_i8 = _mm256_set1_epi8(1);
    let two_i16 = _mm256_set1_epi16(2);
    let weights_u = _mm256_set1_epi32(i32::from_le_bytes([-26i8 as u8, -87i8 as u8, 112, 0]));
    let weights_v = _mm256_set1_epi32(i32::from_le_bytes([112, -102i8 as u8, -10i8 as u8, 0]));
    let c128 = _mm256_set1_epi16(128);
    let c16 = _mm256_set1_epi16(16);
    let c240 = _mm256_set1_epi16(240);
    let shuf_uv = _mm256_setr_epi8(
        0, 8, 2, 10, 4, 12, 6, 14, -1, -1, -1, -1, -1, -1, -1, -1,
        0, 8, 2, 10, 4, 12, 6, 14, -1, -1, -1, -1, -1, -1, -1, -1,
    );

    let band_rows = y_band.len() / ew;
    for local_py in (0..band_rows).step_by(2) {
        let py = y_start_row + local_py;
        let r0 = &rgba[py * src_stride..py * src_stride + ew * 4];
        let r1 = &rgba[(py + 1) * src_stride..(py + 1) * src_stride + ew * 4];
        let (y_row0, y_row1) = y_band[local_py * ew..(local_py + 2) * ew].split_at_mut(ew);
        let uv_row = &mut uv_band[(local_py / 2) * ew..(local_py / 2 + 1) * ew];

        let mut px = 0usize;
        while px + 16 <= ew {
            let b_off = px * 4;
            let (r0_0, r0_1, r1_0, r1_1) = unsafe {
                let p0 = r0.as_ptr().add(b_off);
                let p1 = r1.as_ptr().add(b_off);
                (
                    _mm256_loadu_si256(p0.cast::<__m256i>()),
                    _mm256_loadu_si256(p0.add(32).cast::<__m256i>()),
                    _mm256_loadu_si256(p1.cast::<__m256i>()),
                    _mm256_loadu_si256(p1.add(32).cast::<__m256i>()),
                )
            };

            let y0_m0 = _mm256_maddubs_epi16(_mm256_shuffle_epi8(r0_0, shuf_rggb), weights_y);
            let y0_m1 = _mm256_maddubs_epi16(_mm256_shuffle_epi8(r0_1, shuf_rggb), weights_y);
            let y0_u16 = _mm256_srli_epi16(
                _mm256_add_epi16(_mm256_hadd_epi16(y0_m0, y0_m1), bias_y),
                8,
            );
            let y0_ord = _mm256_permute4x64_epi64(y0_u16, 0xD8);
            let y0_u8 = _mm_packus_epi16(
                _mm256_castsi256_si128(y0_ord),
                _mm256_extracti128_si256(y0_ord, 1),
            );

            let y1_m0 = _mm256_maddubs_epi16(_mm256_shuffle_epi8(r1_0, shuf_rggb), weights_y);
            let y1_m1 = _mm256_maddubs_epi16(_mm256_shuffle_epi8(r1_1, shuf_rggb), weights_y);
            let y1_u16 = _mm256_srli_epi16(
                _mm256_add_epi16(_mm256_hadd_epi16(y1_m0, y1_m1), bias_y),
                8,
            );
            let y1_ord = _mm256_permute4x64_epi64(y1_u16, 0xD8);
            let y1_u8 = _mm_packus_epi16(
                _mm256_castsi256_si128(y1_ord),
                _mm256_extracti128_si256(y1_ord, 1),
            );

            let h0_0 = _mm256_maddubs_epi16(_mm256_shuffle_epi8(r0_0, shuf_pair), ones_i8);
            let h1_0 = _mm256_maddubs_epi16(_mm256_shuffle_epi8(r1_0, shuf_pair), ones_i8);
            let avg_03 =
                _mm256_srli_epi16(_mm256_add_epi16(_mm256_add_epi16(h0_0, h1_0), two_i16), 2);

            let h0_1 = _mm256_maddubs_epi16(_mm256_shuffle_epi8(r0_1, shuf_pair), ones_i8);
            let h1_1 = _mm256_maddubs_epi16(_mm256_shuffle_epi8(r1_1, shuf_pair), ones_i8);
            let avg_47 =
                _mm256_srli_epi16(_mm256_add_epi16(_mm256_add_epi16(h0_1, h1_1), two_i16), 2);

            let rgb_avg = _mm256_permute4x64_epi64(_mm256_packus_epi16(avg_03, avg_47), 0xD8);
            let u_pairs = _mm256_maddubs_epi16(rgb_avg, weights_u);
            let v_pairs = _mm256_maddubs_epi16(rgb_avg, weights_v);
            let uv_sum = _mm256_hadd_epi16(u_pairs, v_pairs);
            let uv_scaled =
                _mm256_add_epi16(_mm256_srai_epi16(_mm256_add_epi16(uv_sum, c128), 8), c128);
            let uv_clamped = _mm256_min_epi16(_mm256_max_epi16(uv_scaled, c16), c240);
            let uv_ord = _mm256_permute4x64_epi64(_mm256_shuffle_epi8(uv_clamped, shuf_uv), 0xD8);

            unsafe {
                _mm_storeu_si128(y_row0.as_mut_ptr().add(px).cast::<__m128i>(), y0_u8);
                _mm_storeu_si128(y_row1.as_mut_ptr().add(px).cast::<__m128i>(), y1_u8);
                _mm_storeu_si128(
                    uv_row.as_mut_ptr().add(px).cast::<__m128i>(),
                    _mm256_castsi256_si128(uv_ord),
                );
            }
            px += 16;
        }
        if px < ew {
            convert_rgba_row_pair_to_nv12_scalar_tail(r0, r1, px, ew, y_row0, y_row1, uv_row);
        }
    }
}

/// Bit-exact SSSE3 BT.709 studio-swing `RGBA -> NV12` row-pair fallback (`8x2` pixels per step).
#[cfg(all(
    target_arch = "x86_64",
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        test
    )
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
#[target_feature(enable = "ssse3")]
unsafe fn convert_rgba_band_to_nv12_ssse3(
    rgba: &[u8],
    src_stride: usize,
    ew: usize,
    y_start_row: usize,
    y_band: &mut [u8],
    uv_band: &mut [u8],
) {
    use std::arch::x86_64::{
        __m128i, _mm_add_epi16, _mm_hadd_epi16, _mm_loadu_si128, _mm_maddubs_epi16, _mm_max_epi16,
        _mm_min_epi16, _mm_packus_epi16, _mm_set1_epi8, _mm_set1_epi16, _mm_set1_epi32,
        _mm_setr_epi8, _mm_shuffle_epi8, _mm_srai_epi16, _mm_srli_epi16, _mm_storel_epi64,
    };

    let shuf_rggb = _mm_setr_epi8(0, 1, 1, 2, 4, 5, 5, 6, 8, 9, 9, 10, 12, 13, 13, 14);
    let weights_y = _mm_set1_epi32(i32::from_le_bytes([47, 78, 79, 16]));
    let bias_y = _mm_set1_epi16(128 + (16 << 8));
    let shuf_pair = _mm_setr_epi8(0, 4, 1, 5, 2, 6, -1, -1, 8, 12, 9, 13, 10, 14, -1, -1);
    let ones_i8 = _mm_set1_epi8(1);
    let two_i16 = _mm_set1_epi16(2);
    let weights_u = _mm_set1_epi32(i32::from_le_bytes([-26i8 as u8, -87i8 as u8, 112, 0]));
    let weights_v = _mm_set1_epi32(i32::from_le_bytes([112, -102i8 as u8, -10i8 as u8, 0]));
    let c128 = _mm_set1_epi16(128);
    let c16 = _mm_set1_epi16(16);
    let c240 = _mm_set1_epi16(240);
    let shuf_uv = _mm_setr_epi8(0, 8, 2, 10, 4, 12, 6, 14, -1, -1, -1, -1, -1, -1, -1, -1);

    let band_rows = y_band.len() / ew;
    for local_py in (0..band_rows).step_by(2) {
        let py = y_start_row + local_py;
        let r0 = &rgba[py * src_stride..py * src_stride + ew * 4];
        let r1 = &rgba[(py + 1) * src_stride..(py + 1) * src_stride + ew * 4];
        let (y_row0, y_row1) = y_band[local_py * ew..(local_py + 2) * ew].split_at_mut(ew);
        let uv_row = &mut uv_band[(local_py / 2) * ew..(local_py / 2 + 1) * ew];

        let mut px = 0usize;
        while px + 8 <= ew {
            let b_off = px * 4;
            let (r0_0, r0_1, r1_0, r1_1) = unsafe {
                let p0 = r0.as_ptr().add(b_off);
                let p1 = r1.as_ptr().add(b_off);
                (
                    _mm_loadu_si128(p0.cast::<__m128i>()),
                    _mm_loadu_si128(p0.add(16).cast::<__m128i>()),
                    _mm_loadu_si128(p1.cast::<__m128i>()),
                    _mm_loadu_si128(p1.add(16).cast::<__m128i>()),
                )
            };

            let y0_m0 = _mm_maddubs_epi16(_mm_shuffle_epi8(r0_0, shuf_rggb), weights_y);
            let y0_m1 = _mm_maddubs_epi16(_mm_shuffle_epi8(r0_1, shuf_rggb), weights_y);
            let y0_u16 = _mm_srli_epi16(_mm_add_epi16(_mm_hadd_epi16(y0_m0, y0_m1), bias_y), 8);
            let y0_u8 = _mm_packus_epi16(y0_u16, y0_u16);

            let y1_m0 = _mm_maddubs_epi16(_mm_shuffle_epi8(r1_0, shuf_rggb), weights_y);
            let y1_m1 = _mm_maddubs_epi16(_mm_shuffle_epi8(r1_1, shuf_rggb), weights_y);
            let y1_u16 = _mm_srli_epi16(_mm_add_epi16(_mm_hadd_epi16(y1_m0, y1_m1), bias_y), 8);
            let y1_u8 = _mm_packus_epi16(y1_u16, y1_u16);

            let h0_0 = _mm_maddubs_epi16(_mm_shuffle_epi8(r0_0, shuf_pair), ones_i8);
            let h1_0 = _mm_maddubs_epi16(_mm_shuffle_epi8(r1_0, shuf_pair), ones_i8);
            let avg_01 = _mm_srli_epi16(_mm_add_epi16(_mm_add_epi16(h0_0, h1_0), two_i16), 2);

            let h0_1 = _mm_maddubs_epi16(_mm_shuffle_epi8(r0_1, shuf_pair), ones_i8);
            let h1_1 = _mm_maddubs_epi16(_mm_shuffle_epi8(r1_1, shuf_pair), ones_i8);
            let avg_23 = _mm_srli_epi16(_mm_add_epi16(_mm_add_epi16(h0_1, h1_1), two_i16), 2);

            let rgb_avg = _mm_packus_epi16(avg_01, avg_23);
            let u_pairs = _mm_maddubs_epi16(rgb_avg, weights_u);
            let v_pairs = _mm_maddubs_epi16(rgb_avg, weights_v);
            let uv_sum = _mm_hadd_epi16(u_pairs, v_pairs);
            let uv_scaled = _mm_add_epi16(_mm_srai_epi16(_mm_add_epi16(uv_sum, c128), 8), c128);
            let uv_clamped = _mm_min_epi16(_mm_max_epi16(uv_scaled, c16), c240);
            let uv_u8 = _mm_shuffle_epi8(uv_clamped, shuf_uv);

            unsafe {
                _mm_storel_epi64(y_row0.as_mut_ptr().add(px).cast::<__m128i>(), y0_u8);
                _mm_storel_epi64(y_row1.as_mut_ptr().add(px).cast::<__m128i>(), y1_u8);
                _mm_storel_epi64(uv_row.as_mut_ptr().add(px).cast::<__m128i>(), uv_u8);
            }
            px += 8;
        }
        if px < ew {
            convert_rgba_row_pair_to_nv12_scalar_tail(r0, r1, px, ew, y_row0, y_row1, uv_row);
        }
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
fn convert_rgba_band_to_nv12(
    rgba: &[u8],
    src_stride: usize,
    ew: usize,
    y_start_row: usize,
    y_band: &mut [u8],
    uv_band: &mut [u8],
) {
    #[cfg(target_arch = "x86_64")]
    {
        if ew >= 16 && std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: Runtime `avx2` support verified above; slice bounds match scalar path.
            unsafe {
                convert_rgba_band_to_nv12_avx2(rgba, src_stride, ew, y_start_row, y_band, uv_band);
            }
            return;
        }
        if ew >= 8 && std::arch::is_x86_feature_detected!("ssse3") {
            // SAFETY: Runtime `ssse3` support verified above; slice bounds match scalar path.
            unsafe {
                convert_rgba_band_to_nv12_ssse3(rgba, src_stride, ew, y_start_row, y_band, uv_band);
            }
            return;
        }
    }
    let band_rows = y_band.len() / ew;
    for local_py in (0..band_rows).step_by(2) {
        let py = y_start_row + local_py;
        let r0 = &rgba[py * src_stride..py * src_stride + ew * 4];
        let r1 = &rgba[(py + 1) * src_stride..(py + 1) * src_stride + ew * 4];
        let (y_row0, y_row1) = y_band[local_py * ew..(local_py + 2) * ew].split_at_mut(ew);
        let uv_row = &mut uv_band[(local_py / 2) * ew..(local_py / 2 + 1) * ew];
        convert_rgba_row_pair_to_nv12_scalar_tail(r0, r1, 0, ew, y_row0, y_row1, uv_row);
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
#[derive(Clone, Copy)]
enum Nv12BandKind {
    Unscaled {
        src_stride: usize,
        ew: usize,
        y_start_row: usize,
    },
    Scaled {
        params: ScaledNv12Params,
        dy_start: usize,
    },
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
struct Nv12BandTask {
    kind: Nv12BandKind,
    rgba_ptr: *const u8,
    rgba_len: usize,
    y_ptr: *mut u8,
    y_len: usize,
    uv_ptr: *mut u8,
    uv_len: usize,
    done: std::sync::mpsc::SyncSender<()>,
}

// SAFETY: Each band task operates on disjoint output `(y_ptr, uv_ptr)` slices and read-only
// `rgba_ptr`, and the submitting thread blocks on `done_rx` before returning so all slices outlive
// worker execution.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
unsafe impl Send for Nv12BandTask {}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
struct Nv12WorkerPool {
    workers: [std::sync::mpsc::SyncSender<Nv12BandTask>; 3],
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
impl Nv12WorkerPool {
    fn global() -> &'static Self {
        static POOL: std::sync::OnceLock<Nv12WorkerPool> = std::sync::OnceLock::new();
        POOL.get_or_init(|| {
            let spawn_worker = |idx: usize| {
                let (tx, rx) = std::sync::mpsc::sync_channel::<Nv12BandTask>(1);
                let _ = std::thread::Builder::new()
                    .name(format!("kuku-nv12-{idx}"))
                    .spawn(move || {
                        while let Ok(task) = rx.recv() {
                            // SAFETY: Calling thread keeps `rgba`, `y`, and `uv` slices alive
                            // until `task.done.send(())` is observed, and bands are disjoint.
                            let rgba = unsafe {
                                std::slice::from_raw_parts(task.rgba_ptr, task.rgba_len)
                            };
                            let yb = unsafe {
                                std::slice::from_raw_parts_mut(task.y_ptr, task.y_len)
                            };
                            let uvb = unsafe {
                                std::slice::from_raw_parts_mut(task.uv_ptr, task.uv_len)
                            };
                            run_nv12_band_task(rgba, task.kind, yb, uvb);
                            let _ = task.done.send(());
                        }
                    });
                tx
            };
            Self {
                workers: [spawn_worker(0), spawn_worker(1), spawn_worker(2)],
            }
        })
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
fn run_nv12_band_task(rgba: &[u8], kind: Nv12BandKind, yb: &mut [u8], uvb: &mut [u8]) {
    match kind {
        Nv12BandKind::Unscaled {
            src_stride,
            ew,
            y_start_row,
        } => convert_rgba_band_to_nv12(rgba, src_stride, ew, y_start_row, yb, uvb),
        Nv12BandKind::Scaled { params, dy_start } => {
            convert_rgba_scaled_band_to_nv12(rgba, params, dy_start, yb, uvb);
        }
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
fn dispatch_nv12_bands(
    rgba: &[u8],
    w: usize,
    h: usize,
    y_plane: &mut [u8],
    uv_plane: &mut [u8],
    make_kind: impl Fn(usize) -> Nv12BandKind,
) {
    let first_kind = make_kind(0);
    let is_scaled = matches!(first_kind, Nv12BandKind::Scaled { .. });
    // Unscaled AVX2/SSSE3 converts `<= 1920x1088` in ~0.35ms in warm L2/L3 cache; fanning out to 3
    // `Nv12WorkerPool` threads via `sync_channel` costs 3 kernel event wakeups per frame (~180/sec
    // at 60fps). Reserve multi-thread fan-out for >1080p unscaled frames or scalar bilinear scaling.
    let should_fan_out = h >= 8
        && if is_scaled {
            w.saturating_mul(h) >= 1280 * 720
        } else {
            w.saturating_mul(h) > 1920 * 1088
        };
    if should_fan_out {
        let band_h = ((h / 4) & !1).max(2);
        let pool = Nv12WorkerPool::global();
        let (done_tx, done_rx) = std::sync::mpsc::sync_channel::<()>(3);
        let mut dispatched = 0usize;
        let mut rem_y = y_plane;
        let mut rem_uv = uv_plane;
        let mut row = 0usize;
        for worker in &pool.workers {
            let rows = band_h.min(h - row);
            if rows == 0 {
                break;
            }
            let (yb, next_y) = rem_y.split_at_mut(rows * w);
            let (uvb, next_uv) = rem_uv.split_at_mut((rows / 2) * w);
            rem_y = next_y;
            rem_uv = next_uv;
            let start_row = row;
            row += rows;
            let kind = if start_row == 0 {
                first_kind
            } else {
                make_kind(start_row)
            };
            let task = Nv12BandTask {
                kind,
                rgba_ptr: rgba.as_ptr(),
                rgba_len: rgba.len(),
                y_ptr: yb.as_mut_ptr(),
                y_len: yb.len(),
                uv_ptr: uvb.as_mut_ptr(),
                uv_len: uvb.len(),
                done: done_tx.clone(),
            };
            if worker.send(task).is_ok() {
                dispatched += 1;
            } else {
                run_nv12_band_task(rgba, kind, yb, uvb);
            }
        }
        if row < h {
            run_nv12_band_task(rgba, make_kind(row), rem_y, rem_uv);
        }
        for _ in 0..dispatched {
            let _ = done_rx.recv();
        }
    } else {
        run_nv12_band_task(rgba, first_kind, y_plane, uv_plane);
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
pub(crate) fn rgba_to_nv12_into_slice(
    rgba: &[u8],
    src_w: u32,
    even_w: u32,
    even_h: u32,
    out_nv12: &mut [u8],
) -> Result<(), String> {
    let sw = src_w as usize;
    let ew = even_w as usize;
    let eh = even_h as usize;
    if ew < 2
        || eh < 2
        || sw < ew
        || sw > 32_768
        || eh > 32_768
        || (ew & 1) != 0
        || (eh & 1) != 0
    {
        return Err("invalid dimensions for NV12 conversion".into());
    }
    let src_stride = sw
        .checked_mul(4)
        .ok_or_else(|| "source stride overflow for NV12 conversion".to_owned())?;
    let needed = src_stride
        .checked_mul(eh)
        .ok_or_else(|| "RGBA buffer size overflow for NV12 conversion".to_owned())?;
    let y_size = ew
        .checked_mul(eh)
        .ok_or_else(|| "NV12 luma size overflow".to_owned())?;
    let total_nv12 = y_size
        .checked_add(y_size / 2)
        .ok_or_else(|| "NV12 total size overflow".to_owned())?;
    if rgba.len() < needed || out_nv12.len() < total_nv12 {
        return Err("invalid dimensions or short buffer for NV12 conversion".into());
    }
    let (y_plane, uv_plane) = out_nv12[..total_nv12].split_at_mut(y_size);
    dispatch_nv12_bands(rgba, ew, eh, y_plane, uv_plane, |y_start_row| {
        Nv12BandKind::Unscaled {
            src_stride,
            ew,
            y_start_row,
        }
    });
    Ok(())
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
#[derive(Clone, Copy)]
struct ScaledNv12Params {
    src_stride: usize,
    sh: usize,
    dw: usize,
    dh: usize,
    x_taps_ptr: *const (usize, usize, i32),
    x_taps_len: usize,
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
#[inline(always)]
fn bilinear_sample_rgb(
    row_a: &[u8],
    row_b: &[u8],
    off0: usize,
    off1: usize,
    wx: i32,
    wy: i32,
) -> (i32, i32, i32) {
    let inv_wx = 256 - wx;
    let inv_wy = 256 - wy;

    let r0 = inv_wx * i32::from(row_a[off0]) + wx * i32::from(row_a[off1]);
    let g0 = inv_wx * i32::from(row_a[off0 + 1]) + wx * i32::from(row_a[off1 + 1]);
    let b0 = inv_wx * i32::from(row_a[off0 + 2]) + wx * i32::from(row_a[off1 + 2]);

    let r1 = inv_wx * i32::from(row_b[off0]) + wx * i32::from(row_b[off1]);
    let g1 = inv_wx * i32::from(row_b[off0 + 1]) + wx * i32::from(row_b[off1 + 1]);
    let b1 = inv_wx * i32::from(row_b[off0 + 2]) + wx * i32::from(row_b[off1 + 2]);

    let r = (inv_wy * r0 + wy * r1 + 32_768) >> 16;
    let g = (inv_wy * g0 + wy * g1 + 32_768) >> 16;
    let b = (inv_wy * b0 + wy * b1 + 32_768) >> 16;
    (r, g, b)
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
fn convert_rgba_scaled_band_to_nv12(
    rgba: &[u8],
    params: ScaledNv12Params,
    dy_start: usize,
    y_band: &mut [u8],
    uv_band: &mut [u8],
) {
    let ScaledNv12Params {
        src_stride,
        sh,
        dw,
        dh,
        x_taps_ptr,
        x_taps_len,
    } = params;
    // SAFETY: `rgba_to_nv12_scaled_into_slice` keeps `x_taps` alive on stack until all worker
    // bands signal `done_rx`.
    let x_taps = unsafe { std::slice::from_raw_parts(x_taps_ptr, x_taps_len) };

    let sh_u64 = sh as u64;
    let dh_u64 = dh as u64;
    let map_y = |dy: usize| -> (usize, usize, i32) {
        let num = ((dy as u64) * 2 + 1) * sh_u64 * 128;
        let fy = (num / dh_u64).saturating_sub(128);
        let iy0 = ((fy >> 8) as usize).min(sh - 1);
        let iy1 = (iy0 + 1).min(sh - 1);
        let wy = if num < dh_u64 * 128 {
            0
        } else {
            (fy & 0xff) as i32
        };
        (iy0, iy1, wy)
    };

    let band_rows = y_band.len() / dw;
    for local_dy in (0..band_rows).step_by(2) {
        let dy0 = dy_start + local_dy;
        let dy1 = dy0 + 1;
        let (sy0_a, sy0_b, wy0) = map_y(dy0);
        let (sy1_a, sy1_b, wy1) = map_y(dy1);

        let r0_a = &rgba[sy0_a * src_stride..sy0_a * src_stride + src_stride];
        let r0_b = &rgba[sy0_b * src_stride..sy0_b * src_stride + src_stride];
        let r1_a = &rgba[sy1_a * src_stride..sy1_a * src_stride + src_stride];
        let r1_b = &rgba[sy1_b * src_stride..sy1_b * src_stride + src_stride];

        let (y_row0, y_row1) = y_band[local_dy * dw..(local_dy + 2) * dw].split_at_mut(dw);
        let uv_row = &mut uv_band[(local_dy / 2) * dw..(local_dy / 2 + 1) * dw];

        for dx in (0..dw).step_by(2) {
            let (sx0_a, sx0_b, wx0) = x_taps[dx];
            let (sx1_a, sx1_b, wx1) = x_taps[dx + 1];

            let (r_00, g_00, b_00) = bilinear_sample_rgb(r0_a, r0_b, sx0_a, sx0_b, wx0, wy0);
            let (r_01, g_01, b_01) = bilinear_sample_rgb(r0_a, r0_b, sx1_a, sx1_b, wx1, wy0);
            let (r_10, g_10, b_10) = bilinear_sample_rgb(r1_a, r1_b, sx0_a, sx0_b, wx0, wy1);
            let (r_11, g_11, b_11) = bilinear_sample_rgb(r1_a, r1_b, sx1_a, sx1_b, wx1, wy1);

            y_row0[dx] =
                (((47 * r_00 + 157 * g_00 + 16 * b_00 + 128) >> 8) + 16).clamp(16, 235) as u8;
            y_row0[dx + 1] =
                (((47 * r_01 + 157 * g_01 + 16 * b_01 + 128) >> 8) + 16).clamp(16, 235) as u8;
            y_row1[dx] =
                (((47 * r_10 + 157 * g_10 + 16 * b_10 + 128) >> 8) + 16).clamp(16, 235) as u8;
            y_row1[dx + 1] =
                (((47 * r_11 + 157 * g_11 + 16 * b_11 + 128) >> 8) + 16).clamp(16, 235) as u8;

            let r_avg = (r_00 + r_01 + r_10 + r_11 + 2) >> 2;
            let g_avg = (g_00 + g_01 + g_10 + g_11 + 2) >> 2;
            let b_avg = (b_00 + b_01 + b_10 + b_11 + 2) >> 2;

            uv_row[dx] = (((-26 * r_avg - 87 * g_avg + 112 * b_avg + 128) >> 8) + 128)
                .clamp(16, 240) as u8;
            uv_row[dx + 1] = (((112 * r_avg - 102 * g_avg - 10 * b_avg + 128) >> 8) + 128)
                .clamp(16, 240) as u8;
        }
    }
}

/// Fused single-pass RGBA8888 (`src_w x src_h`) -> BT.709 NV12 (`dst_w x dst_h`) converter directly
/// into a preallocated `IMFMediaBuffer` slice (`0` intermediate heap allocations).
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    test
))]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "linux", test)),
    allow(dead_code)
)]
pub(crate) fn rgba_to_nv12_scaled_into_slice(
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    out_nv12: &mut [u8],
) -> Result<(), String> {
    if src_w >= dst_w && src_h >= dst_h && (src_w & !1) == dst_w && (src_h & !1) == dst_h {
        return rgba_to_nv12_into_slice(rgba, src_w, dst_w, dst_h, out_nv12);
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if sw < 2
        || sh < 2
        || dw < 2
        || dh < 2
        || sw > 32_768
        || sh > 32_768
        || dw > 32_768
        || dh > 32_768
        || (dw & 1) != 0
        || (dh & 1) != 0
    {
        return Err("invalid dimensions for scaled NV12 conversion".into());
    }
    let src_stride = sw
        .checked_mul(4)
        .ok_or_else(|| "source stride overflow for scaled NV12 conversion".to_owned())?;
    let needed = src_stride
        .checked_mul(sh)
        .ok_or_else(|| "RGBA buffer size overflow for scaled NV12 conversion".to_owned())?;
    let y_size = dw
        .checked_mul(dh)
        .ok_or_else(|| "scaled NV12 luma size overflow".to_owned())?;
    let total_nv12 = y_size
        .checked_add(y_size / 2)
        .ok_or_else(|| "scaled NV12 total size overflow".to_owned())?;
    if rgba.len() < needed || out_nv12.len() < total_nv12 {
        return Err("invalid dimensions or short buffer for scaled NV12 conversion".into());
    }

    let (y_plane, uv_plane) = out_nv12[..total_nv12].split_at_mut(y_size);
    // Precompute horizontal 16.8 fixed-point pixel-center bilinear tap offsets & weights once per frame
    let mut x_taps: Vec<(usize, usize, i32)> = Vec::with_capacity(dw);
    let sw_u64 = sw as u64;
    let dw_u64 = dw as u64;
    for dx in 0..dw {
        let num = ((dx as u64) * 2 + 1) * sw_u64 * 128;
        let fx = (num / dw_u64).saturating_sub(128);
        let ix0 = ((fx >> 8) as usize).min(sw - 1);
        let ix1 = (ix0 + 1).min(sw - 1);
        let wx = if num < dw_u64 * 128 {
            0
        } else {
            (fx & 0xff) as i32
        };
        x_taps.push((ix0 * 4, ix1 * 4, wx));
    }
    let params = ScaledNv12Params {
        src_stride,
        sh,
        dw,
        dh,
        x_taps_ptr: x_taps.as_ptr(),
        x_taps_len: x_taps.len(),
    };

    dispatch_nv12_bands(rgba, dw, dh, y_plane, uv_plane, |dy_start| {
        Nv12BandKind::Scaled { params, dy_start }
    });
    Ok(())
}

/// Converts RGBA8888 (`src_w x src_h`) into a 2D-pitched BT.709 studio-swing NV12 surface
/// (`dst_w x dst_h`, row pitch `dst_stride >= dst_w`) such as `IMF2DBuffer::Lock2D`.
///
/// - When `dst_stride == dst_w`, converts directly in-place via [`rgba_to_nv12_scaled_into_slice`]
///   with zero intermediate copies.
/// - When `dst_stride > dst_w` (e.g. `2048`-byte hardware pitch for `1920`-wide 1080p), scatters
///   each `Y` row `[0..dst_h)` and interleaved `UV` row `[dst_h..dst_h + dst_h/2)` at `row * dst_stride`
///   and fills horizontal right-edge padding `[dst_w..dst_stride)` with studio-black luma (`0x10`)
///   and neutral zero-saturation chroma (`0x80`) so hardware macroblock/tile reads never see `0x00`
///   (`U=0, V=0` neon green).
#[cfg(any(target_os = "windows", test))]
pub(crate) fn rgba_to_nv12_scaled_strided_into_slice(
    rgba: &[u8],
    src_dims: (u32, u32),
    dst_dims: (u32, u32),
    dst_stride: usize,
    out_strided_nv12: &mut [u8],
    packed_scratch: &mut Vec<u8>,
) -> Result<(), String> {
    let (src_w, src_h) = src_dims;
    let (dst_w, dst_h) = dst_dims;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    if dw < 2 || dh < 2 || (dw & 1) != 0 || (dh & 1) != 0 || dst_stride < dw {
        return Err("invalid dimensions or stride for strided NV12 conversion".into());
    }
    if dst_stride == dw {
        return rgba_to_nv12_scaled_into_slice(rgba, src_w, src_h, dst_w, dst_h, out_strided_nv12);
    }
    let total_rows = dh
        .checked_add(dh / 2)
        .ok_or_else(|| "strided NV12 row count overflow".to_owned())?;
    let min_span = total_rows
        .saturating_sub(1)
        .checked_mul(dst_stride)
        .and_then(|off| off.checked_add(dw))
        .ok_or_else(|| "strided NV12 buffer span overflow".to_owned())?;
    if out_strided_nv12.len() < min_span {
        return Err("short destination buffer for strided NV12 conversion".into());
    }
    let packed_y = dw
        .checked_mul(dh)
        .ok_or_else(|| "strided NV12 packed Y size overflow".to_owned())?;
    let packed_total = packed_y
        .checked_add(packed_y / 2)
        .ok_or_else(|| "strided NV12 packed size overflow".to_owned())?;
    if packed_scratch.len() < packed_total {
        packed_scratch.resize(packed_total, 0x80);
    }
    rgba_to_nv12_scaled_into_slice(
        rgba,
        src_w,
        src_h,
        dst_w,
        dst_h,
        &mut packed_scratch[..packed_total],
    )?;
    let (src_y, src_uv) = packed_scratch[..packed_total].split_at(packed_y);
    for row in 0..dh {
        let dst_off = row * dst_stride;
        let src_off = row * dw;
        out_strided_nv12[dst_off..dst_off + dw].copy_from_slice(&src_y[src_off..src_off + dw]);
        let pad_end = (dst_off + dst_stride).min(out_strided_nv12.len());
        if dst_off + dw < pad_end {
            out_strided_nv12[dst_off + dw..pad_end].fill(0x10);
        }
    }
    let uv_rows = dh / 2;
    for uv_row in 0..uv_rows {
        let dst_off = (dh + uv_row) * dst_stride;
        let src_off = uv_row * dw;
        out_strided_nv12[dst_off..dst_off + dw].copy_from_slice(&src_uv[src_off..src_off + dw]);
        let pad_end = (dst_off + dst_stride).min(out_strided_nv12.len());
        if dst_off + dw < pad_end {
            out_strided_nv12[dst_off + dw..pad_end].fill(0x80);
        }
    }
    Ok(())
}

/// Pre-initializes an NV12 input buffer of length `buf.len() >= even_w * even_h * 3 / 2` so the
/// luma region defaults to studio black (`Y = 16 = 0x10`) and the entire chroma + hardware alignment
/// tail (`[even_w * even_h .. buf.len())`) defaults to neutral achromatic gray (`U = V = 128 = 0x80`),
/// preventing any uninitialized `0x00` (`U = 0, V = 0` neon green) over-reads by hardware MFTs.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn prefill_nv12_buffer_neutral(buf: &mut [u8], y_plane_bytes: usize) {
    let split = y_plane_bytes.min(buf.len());
    buf[..split].fill(0x10);
    buf[split..].fill(0x80);
}

/// Fast integer BT.709 studio-swing RGBA8888 -> NV12 (`Y` plane + interleaved `UV` plane) converter
/// used by unit tests to validate the NV12 conversion path.
#[cfg(test)]
pub(crate) fn rgba_to_nv12(
    rgba: &[u8],
    src_w: u32,
    even_w: u32,
    even_h: u32,
    out_nv12: &mut Vec<u8>,
) -> Result<(), String> {
    let sw = src_w as usize;
    let ew = even_w as usize;
    let eh = even_h as usize;
    if ew < 2
        || eh < 2
        || sw < ew
        || sw > 32_768
        || eh > 32_768
        || (ew & 1) != 0
        || (eh & 1) != 0
    {
        return Err("invalid dimensions for NV12 conversion".into());
    }
    let needed = sw
        .checked_mul(4)
        .and_then(|st| st.checked_mul(eh))
        .ok_or_else(|| "RGBA buffer size overflow for NV12 conversion".to_owned())?;
    if rgba.len() < needed {
        return Err("short RGBA buffer for NV12 conversion".into());
    }
    let y_size = ew
        .checked_mul(eh)
        .ok_or_else(|| "NV12 luma size overflow".to_owned())?;
    let total_nv12 = y_size
        .checked_add(y_size / 2)
        .ok_or_else(|| "NV12 total size overflow".to_owned())?;
    out_nv12.resize(total_nv12, 0);
    rgba_to_nv12_into_slice(rgba, src_w, even_w, even_h, out_nv12)
}

#[cfg(any(target_os = "windows", test))]
fn parse_annex_b_nal_spans(raw: &[u8]) -> Vec<(usize, usize, u8)> {
    let mut nal_spans: Vec<(usize, usize, u8)> = Vec::new();
    let mut i = 0usize;
    let len = raw.len();
    let mut cur_start: Option<usize> = None;

    while i + 3 <= len {
        let sc_len = if i + 4 <= len && raw[i..i + 4] == [0, 0, 0, 1] {
            4
        } else if raw[i..i + 3] == [0, 0, 1] {
            3
        } else {
            0
        };
        if sc_len > 0 {
            if let Some(s) = cur_start
                && s < i
            {
                let nal_type = raw[s] & 0x1f;
                nal_spans.push((s, i, nal_type));
            }
            cur_start = Some(i + sc_len);
            i += sc_len;
        } else {
            i += 1;
        }
    }
    if let Some(s) = cur_start
        && s < len
    {
        let nal_type = raw[s] & 0x1f;
        nal_spans.push((s, len, nal_type));
    }
    nal_spans
}

#[cfg(any(target_os = "windows", test))]
fn trim_trailing_rbsp_zeroes(slice: &[u8]) -> &[u8] {
    let mut end = slice.len();
    while end > 1 && slice[end - 1] == 0 {
        end -= 1;
    }
    &slice[..end]
}

/// Extracts and caches `SPS` (`NAL 7`) and `PPS` (`NAL 8`) units from an out-of-band Annex-B
/// sequence header blob (such as Media Foundation `MF_MT_MPEG_SEQUENCE_HEADER`).
#[cfg(any(target_os = "windows", test))]
pub(crate) fn extract_sps_pps_from_annex_b(
    raw: &[u8],
    cached_sps: &mut Vec<u8>,
    cached_pps: &mut Vec<u8>,
) {
    for (s, e, nt) in parse_annex_b_nal_spans(raw) {
        match nt {
            7 => {
                let trimmed = trim_trailing_rbsp_zeroes(&raw[s..e]);
                if !trimmed.is_empty() {
                    cached_sps.clear();
                    cached_sps.extend_from_slice(trimmed);
                }
            }
            8 => {
                let trimmed = trim_trailing_rbsp_zeroes(&raw[s..e]);
                if !trimmed.is_empty() {
                    cached_pps.clear();
                    cached_pps.extend_from_slice(trimmed);
                }
            }
            _ => {}
        }
    }
}

/// Normalizes an Annex-B H.264 byte buffer from Media Foundation:
/// - Caches any SPS (`NAL 7`) and PPS (`NAL 8`) units encountered,
/// - Detects whether the access unit is an IDR (`NAL 5`) or `MFSampleExtension_CleanPoint` keyframe,
/// - Prepends cached `SPS` + `PPS` (preserving leading `AUD` `NAL 9` per ITU-T H.264 §7.4.1.2.3)
///   whenever a hardware MFT (Intel QSV / AMD AMF / NVENC) omits in-band parameter sets on
///   mid-stream `CODECAPI_AVEncVideoForceKeyFrame` keyframes.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn normalize_mf_h264_annex_b_with_clean_point(
    raw: &[u8],
    cached_sps: &mut Vec<u8>,
    cached_pps: &mut Vec<u8>,
    force_clean_point: bool,
) -> Option<(Vec<u8>, bool)> {
    let nal_spans = parse_annex_b_nal_spans(raw);
    if nal_spans.is_empty() {
        return None;
    }

    let mut has_sps = false;
    let mut has_pps = false;
    let mut is_idr = false;
    let mut has_vcl = false;

    for &(s, e, nt) in &nal_spans {
        match nt {
            7 => {
                let trimmed = trim_trailing_rbsp_zeroes(&raw[s..e]);
                if !trimmed.is_empty() {
                    has_sps = true;
                    cached_sps.clear();
                    cached_sps.extend_from_slice(trimmed);
                }
            }
            8 => {
                let trimmed = trim_trailing_rbsp_zeroes(&raw[s..e]);
                if !trimmed.is_empty() {
                    has_pps = true;
                    cached_pps.clear();
                    cached_pps.extend_from_slice(trimmed);
                }
            }
            5 => {
                is_idr = true;
                has_vcl = true;
            }
            1 | 2 => {
                has_vcl = true;
            }
            _ => {}
        }
    }
    if !has_vcl {
        return None;
    }

    let is_keyframe = is_idr || force_clean_point;
    let mut out = Vec::with_capacity(raw.len() + cached_sps.len() + cached_pps.len() + 32);
    if is_keyframe {
        let mut span_idx = 0usize;
        // Keep Access Unit Delimiter (`NAL 9`) strictly first per ITU-T H.264 §7.4.1.2.3.
        if nal_spans.first().is_some_and(|&(_, _, nt)| nt == 9) {
            let (s, e, _) = nal_spans[0];
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&raw[s..e]);
            span_idx = 1;
        }
        // Emit `SPS` -> `PPS` (inline or cached) unconditionally before any SEI or VCL slice!
        if !cached_sps.is_empty() {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(cached_sps);
        } else if has_sps
            && let Some(&(s, e, _)) = nal_spans.iter().find(|&&(_, _, nt)| nt == 7)
        {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&raw[s..e]);
        }
        if !cached_pps.is_empty() {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(cached_pps);
        } else if has_pps
            && let Some(&(s, e, _)) = nal_spans.iter().find(|&&(_, _, nt)| nt == 8)
        {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&raw[s..e]);
        }
        for &(s, e, nt) in &nal_spans[span_idx..] {
            if nt == 7 || nt == 8 {
                continue;
            }
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&raw[s..e]);
        }
    } else {
        for &(s, e, _) in &nal_spans {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&raw[s..e]);
        }
    }
    Some((out, is_keyframe))
}

/// Returns `true` when `raw` is a non-first H.264 slice continuation buffer of an in-progress
/// picture (`NAL 1` / `NAL 2` / `NAL 5` whose Exp-Golomb `first_mb_in_slice > 0`, i.e. leading bit
/// `(raw[s + 1] & 0x80) == 0` per ITU-T H.264 §7.3.3, with no `AUD`/`SPS`/`PPS` header NALs).
///
/// Under `CODECAPI_AVLowLatencyMode = VARIANT_TRUE`, some hardware MFTs (notably legacy AMD VCE
/// `AMDh264Enc`) emit sub-frame slices across multiple `ProcessOutput` buffers for one timestamp;
/// coalescing continuation slices onto the active Access Unit prevents `pending_outputs.clear()`
/// clobbering or partial-frame WebCodecs `EncodedVideoChunk` conceals (bottom green band + smear).
#[cfg(any(target_os = "windows", test))]
pub(crate) fn h264_annex_b_is_continuation_slice(raw: &[u8]) -> bool {
    let spans = parse_annex_b_nal_spans(raw);
    if spans.is_empty() {
        return false;
    }
    let mut saw_vcl = false;
    for (s, e, nt) in spans {
        match nt {
            7..=9 => return false,
            1 | 2 | 5 => {
                if s + 1 >= e {
                    return false;
                }
                if !saw_vcl {
                    if (raw[s + 1] & 0x80) != 0 {
                        return false;
                    }
                    saw_vcl = true;
                }
            }
            _ => {}
        }
    }
    saw_vcl
}

/// Appends normalized `[0, 0, 0, 1]` Annex-B NAL units from a continuation slice sample onto an
/// existing Access Unit buffer without duplicating `SPS`/`PPS` or starting a separate chunk.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn append_h264_continuation_slices_annex_b(dst_au: &mut Vec<u8>, raw: &[u8]) -> bool {
    let spans = parse_annex_b_nal_spans(raw);
    if spans.is_empty() {
        if raw.is_empty() {
            return false;
        }
        // Mid-NAL byte continuation (`MFT_OUTPUT_STATUS_INCOMPLETE` split inside a slice NAL
        // across consecutive `ProcessOutput` buffers): append raw bytes directly without adding
        // a synthetic start code.
        dst_au.extend_from_slice(raw);
        return true;
    }
    let mut appended = false;
    for (s, e, nt) in spans {
        if matches!(nt, 7..=9) || s >= e {
            continue;
        }
        dst_au.extend_from_slice(&[0, 0, 0, 1]);
        dst_au.extend_from_slice(&raw[s..e]);
        appended = true;
    }
    appended
}

#[cfg(test)]
pub(crate) fn normalize_mf_h264_annex_b(
    raw: &[u8],
    cached_sps: &mut Vec<u8>,
    cached_pps: &mut Vec<u8>,
) -> Option<(Vec<u8>, bool)> {
    normalize_mf_h264_annex_b_with_clean_point(raw, cached_sps, cached_pps, false)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod macos_vt {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::Mutex;

    type OSStatus = i32;
    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFBooleanRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CVPixelBufferRef = *mut c_void;
    type CVImageBufferRef = *mut c_void;
    type VTCompressionSessionRef = *mut c_void;
    type VTSessionRef = *mut c_void;
    type CMSampleBufferRef = *mut c_void;
    type CMFormatDescriptionRef = *const c_void;
    type CMBlockBufferRef = *mut c_void;

    const K_CM_VIDEO_CODEC_TYPE_H264: u32 = 0x6176_6331; // 'avc1'
    const K_CM_VIDEO_CODEC_TYPE_HEVC: u32 = 0x6876_6331; // 'hvc1'
    const K_CV_PIXEL_FORMAT_TYPE_32BGRA: u32 = 0x4247_5241; // 'BGRA'
    const K_CF_NUMBER_SINT32_TYPE: isize = 3;
    const K_CF_NUMBER_FLOAT64_TYPE: isize = 6;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CMTime {
        value: i64,
        timescale: i32,
        flags: u32,
        epoch: i64,
    }

    type VTCompressionOutputCallback = extern "C" fn(
        output_callback_ref_con: *mut c_void,
        source_frame_ref_con: *mut c_void,
        status: OSStatus,
        info_flags: u32,
        sample_buffer: CMSampleBufferRef,
    );

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanTrue: CFBooleanRef;
        static kCFBooleanFalse: CFBooleanRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFTypeArrayCallBacks: c_void;

        fn CFRelease(cf: CFTypeRef);
        fn CFArrayCreate(
            allocator: CFAllocatorRef,
            values: *const *const c_void,
            num_values: isize,
            callbacks: *const c_void,
        ) -> CFArrayRef;
        fn CFNumberCreate(
            allocator: CFAllocatorRef,
            the_type: isize,
            value_ptr: *const c_void,
        ) -> CFNumberRef;
        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> *const c_void;
        fn CFDictionaryContainsKey(the_dict: CFDictionaryRef, key: *const c_void) -> u8;
        fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
        fn CFBooleanGetValue(boolean: CFBooleanRef) -> u8;
    }

    #[cfg(target_os = "macos")]
    #[link(name = "IOSurface", kind = "framework")]
    unsafe extern "C" {
        fn IOSurfaceLookup(csid: u32) -> *mut c_void;
        fn IOSurfaceGetWidth(surface: *const c_void) -> usize;
        fn IOSurfaceGetHeight(surface: *const c_void) -> usize;
    }

    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        fn CVPixelBufferCreate(
            allocator: CFAllocatorRef,
            width: usize,
            height: usize,
            pixel_format_type: u32,
            pixel_buffer_attributes: CFDictionaryRef,
            pixel_buffer_out: *mut CVPixelBufferRef,
        ) -> OSStatus;
        #[cfg(target_os = "macos")]
        fn CVPixelBufferCreateWithIOSurface(
            allocator: CFAllocatorRef,
            surface: *mut c_void,
            pixel_buffer_attributes: CFDictionaryRef,
            pixel_buffer_out: *mut CVPixelBufferRef,
        ) -> OSStatus;
        fn CVPixelBufferRelease(texture: CVPixelBufferRef);
        fn CVPixelBufferLockBaseAddress(pixel_buffer: CVPixelBufferRef, lock_flags: u64)
        -> OSStatus;
        fn CVPixelBufferUnlockBaseAddress(
            pixel_buffer: CVPixelBufferRef,
            unlock_flags: u64,
        ) -> OSStatus;
        fn CVPixelBufferGetBaseAddress(pixel_buffer: CVPixelBufferRef) -> *mut u8;
        fn CVPixelBufferGetBytesPerRow(pixel_buffer: CVPixelBufferRef) -> usize;
    }

    #[link(name = "CoreMedia", kind = "framework")]
    unsafe extern "C" {
        static kCMTimeInvalid: CMTime;
        static kCMSampleAttachmentKey_NotSync: CFStringRef;
        static kCMFormatDescriptionColorPrimaries_ITU_R_709_2: CFStringRef;
        static kCMFormatDescriptionTransferFunction_ITU_R_709_2: CFStringRef;
        static kCMFormatDescriptionYCbCrMatrix_ITU_R_709_2: CFStringRef;

        fn CMSampleBufferGetFormatDescription(sbuf: CMSampleBufferRef) -> CMFormatDescriptionRef;
        fn CMSampleBufferGetSampleAttachmentsArray(
            sbuf: CMSampleBufferRef,
            create_if_necessary: u8,
        ) -> CFArrayRef;
        fn CMSampleBufferGetDataBuffer(sbuf: CMSampleBufferRef) -> CMBlockBufferRef;
        fn CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            video_desc: CMFormatDescriptionRef,
            parameter_set_index: usize,
            parameter_set_pointer_out: *mut *const u8,
            parameter_set_size_out: *mut usize,
            parameter_set_count_out: *mut usize,
            nal_unit_header_length_out: *mut i32,
        ) -> OSStatus;
        fn CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(
            video_desc: CMFormatDescriptionRef,
            parameter_set_index: usize,
            parameter_set_pointer_out: *mut *const u8,
            parameter_set_size_out: *mut usize,
            parameter_set_count_out: *mut usize,
            nal_unit_header_length_out: *mut i32,
        ) -> OSStatus;
        fn CMBlockBufferGetDataPointer(
            the_buffer: CMBlockBufferRef,
            offset: usize,
            length_at_offset_out: *mut usize,
            total_length_out: *mut usize,
            data_pointer_out: *mut *mut u8,
        ) -> OSStatus;
        fn CMBlockBufferCopyDataBytes(
            the_source_buffer: CMBlockBufferRef,
            offset_to_data: usize,
            data_length: usize,
            destination: *mut u8,
        ) -> OSStatus;
    }

    #[link(name = "VideoToolbox", kind = "framework")]
    unsafe extern "C" {
        static kVTCompressionPropertyKey_RealTime: CFStringRef;
        static kVTCompressionPropertyKey_AllowFrameReordering: CFStringRef;
        static kVTCompressionPropertyKey_AllowOpenGOP: CFStringRef;
        static kVTCompressionPropertyKey_MaxFrameDelayCount: CFStringRef;
        static kVTCompressionPropertyKey_PrioritizeEncodingSpeedOverQuality: CFStringRef;
        static kVTCompressionPropertyKey_ProfileLevel: CFStringRef;
        static kVTCompressionPropertyKey_ColorPrimaries: CFStringRef;
        static kVTCompressionPropertyKey_TransferFunction: CFStringRef;
        static kVTCompressionPropertyKey_YCbCrMatrix: CFStringRef;
        static kVTCompressionPropertyKey_AverageBitRate: CFStringRef;
        static kVTCompressionPropertyKey_DataRateLimits: CFStringRef;
        static kVTCompressionPropertyKey_MaxKeyFrameInterval: CFStringRef;
        static kVTCompressionPropertyKey_ExpectedFrameRate: CFStringRef;
        static kVTProfileLevel_H264_High_AutoLevel: CFStringRef;
        static kVTProfileLevel_H264_Main_AutoLevel: CFStringRef;
        static kVTProfileLevel_H264_Baseline_AutoLevel: CFStringRef;
        static kVTEncodeFrameOptionKey_ForceKeyFrame: CFStringRef;

        fn VTCompressionSessionCreate(
            allocator: CFAllocatorRef,
            width: i32,
            height: i32,
            codec_type: u32,
            encoder_specification: CFDictionaryRef,
            source_image_buffer_attributes: CFDictionaryRef,
            compressed_data_allocator: CFAllocatorRef,
            output_callback: Option<VTCompressionOutputCallback>,
            output_callback_ref_con: *mut c_void,
            compression_session_out: *mut VTCompressionSessionRef,
        ) -> OSStatus;
        fn VTSessionSetProperty(
            session: VTSessionRef,
            property_key: CFStringRef,
            property_value: CFTypeRef,
        ) -> OSStatus;
        fn VTCompressionSessionPrepareToEncodeFrames(session: VTCompressionSessionRef) -> OSStatus;
        fn VTCompressionSessionEncodeFrame(
            session: VTCompressionSessionRef,
            image_buffer: CVImageBufferRef,
            presentation_time_stamp: CMTime,
            duration: CMTime,
            frame_properties: CFDictionaryRef,
            source_frame_refcon: *mut c_void,
            info_flags_out: *mut u32,
        ) -> OSStatus;
        fn VTCompressionSessionCompleteFrames(
            session: VTCompressionSessionRef,
            complete_until_presentation_time_stamp: CMTime,
        ) -> OSStatus;
        fn VTCompressionSessionInvalidate(session: VTCompressionSessionRef);
    }

    struct CallbackSlot {
        is_hevc: bool,
        #[allow(clippy::type_complexity)]
        output: Mutex<Option<Result<(Vec<u8>, bool), String>>>,
    }

    extern "C" fn vt_output_callback(
        output_callback_ref_con: *mut c_void,
        _source_frame_ref_con: *mut c_void,
        status: OSStatus,
        _info_flags: u32,
        sample_buffer: CMSampleBufferRef,
    ) {
        if output_callback_ref_con.is_null() {
            return;
        }
        let slot = unsafe { &*(output_callback_ref_con as *const CallbackSlot) };
        let res = if status != 0 {
            Err(format!("VideoToolbox encode callback status {status}"))
        } else if sample_buffer.is_null() {
            Err("VideoToolbox returned null CMSampleBuffer".into())
        } else {
            unsafe { extract_annex_b_from_sample_buffer(sample_buffer, slot.is_hevc) }
        };
        if let Ok(mut guard) = slot.output.lock() {
            *guard = Some(res);
        }
    }

    unsafe fn extract_annex_b_from_sample_buffer(
        sbuf: CMSampleBufferRef,
        is_hevc: bool,
    ) -> Result<(Vec<u8>, bool), String> {
        let mut is_keyframe = true;
        let attachments = unsafe { CMSampleBufferGetSampleAttachmentsArray(sbuf, 0) };
        if !attachments.is_null() && unsafe { CFArrayGetCount(attachments) } > 0 {
            let dict = unsafe { CFArrayGetValueAtIndex(attachments, 0) } as CFDictionaryRef;
            if !dict.is_null()
                && unsafe { CFDictionaryContainsKey(dict, kCMSampleAttachmentKey_NotSync) } != 0
            {
                let not_sync =
                    unsafe { CFDictionaryGetValue(dict, kCMSampleAttachmentKey_NotSync) }
                        as CFBooleanRef;
                if !not_sync.is_null() && unsafe { CFBooleanGetValue(not_sync) } != 0 {
                    is_keyframe = false;
                }
            }
        }

        let mut annex_b = Vec::with_capacity(8192);
        let mut nalu_len_bytes: usize = 4;

        let fmt_desc = unsafe { CMSampleBufferGetFormatDescription(sbuf) };
        if !fmt_desc.is_null() {
            let mut param_count: usize = 0;
            let mut nal_hdr_len: i32 = 4;
            let st = unsafe {
                if is_hevc {
                    CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(
                        fmt_desc,
                        0,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        &mut param_count,
                        &mut nal_hdr_len,
                    )
                } else {
                    CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                        fmt_desc,
                        0,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        &mut param_count,
                        &mut nal_hdr_len,
                    )
                }
            };
            if st == 0 && (1..=4).contains(&nal_hdr_len) {
                nalu_len_bytes = nal_hdr_len as usize;
            }
            if is_keyframe && st == 0 {
                for idx in 0..param_count {
                    let mut p_ptr: *const u8 = ptr::null();
                    let mut p_len: usize = 0;
                    let ps_st = unsafe {
                        if is_hevc {
                            CMVideoFormatDescriptionGetHEVCParameterSetAtIndex(
                                fmt_desc,
                                idx,
                                &mut p_ptr,
                                &mut p_len,
                                ptr::null_mut(),
                                ptr::null_mut(),
                            )
                        } else {
                            CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                                fmt_desc,
                                idx,
                                &mut p_ptr,
                                &mut p_len,
                                ptr::null_mut(),
                                ptr::null_mut(),
                            )
                        }
                    };
                    if ps_st == 0 && !p_ptr.is_null() && p_len > 0 {
                        annex_b.extend_from_slice(&[0, 0, 0, 1]);
                        let slice = unsafe { std::slice::from_raw_parts(p_ptr, p_len) };
                        annex_b.extend_from_slice(slice);
                    }
                }
            }
        }

        let block_buf = unsafe { CMSampleBufferGetDataBuffer(sbuf) };
        if block_buf.is_null() {
            return Err("CMSampleBuffer has no data buffer".into());
        }

        let mut len_at_offset: usize = 0;
        let mut total_len: usize = 0;
        let mut data_ptr: *mut u8 = ptr::null_mut();
        let st = unsafe {
            CMBlockBufferGetDataPointer(
                block_buf,
                0,
                &mut len_at_offset,
                &mut total_len,
                &mut data_ptr,
            )
        };
        if st != 0 || total_len == 0 {
            return Err(format!("CMBlockBufferGetDataPointer failed: {st}"));
        }

        let owned_copy: Vec<u8>;
        let avcc_bytes: &[u8] = if len_at_offset >= total_len && !data_ptr.is_null() {
            unsafe { std::slice::from_raw_parts(data_ptr, total_len) }
        } else {
            let mut tmp = vec![0u8; total_len];
            let cp = unsafe { CMBlockBufferCopyDataBytes(block_buf, 0, total_len, tmp.as_mut_ptr()) };
            if cp != 0 {
                return Err(format!("CMBlockBufferCopyDataBytes failed: {cp}"));
            }
            owned_copy = tmp;
            &owned_copy
        };

        let mut offset = 0usize;
        while offset + nalu_len_bytes <= avcc_bytes.len() {
            let mut nalu_len = 0usize;
            for &b in &avcc_bytes[offset..offset + nalu_len_bytes] {
                nalu_len = (nalu_len << 8) | (b as usize);
            }
            offset += nalu_len_bytes;
            if nalu_len == 0 || offset + nalu_len > avcc_bytes.len() {
                break;
            }
            annex_b.extend_from_slice(&[0, 0, 0, 1]);
            annex_b.extend_from_slice(&avcc_bytes[offset..offset + nalu_len]);
            offset += nalu_len;
        }

        if annex_b.is_empty() {
            return Err("empty H.264 Annex-B output".into());
        }
        Ok((annex_b, is_keyframe))
    }

    pub struct VideoToolboxH264Encoder {
        session: VTCompressionSessionRef,
        pixel_buf: CVPixelBufferRef,
        slot: Box<CallbackSlot>,
        is_hevc: bool,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_bps: u32,
        frame_index: i64,
        next_pts_us: i64,
        last_encode_at: Option<std::time::Instant>,
    }

    // SAFETY: `VideoToolboxH264Encoder` owns its `VTCompressionSessionRef` and `CVPixelBufferRef`
    // exclusively and is only accessed behind `&mut self` (never concurrently from two threads).
    unsafe impl Send for VideoToolboxH264Encoder {}

    impl Drop for VideoToolboxH264Encoder {
        fn drop(&mut self) {
            unsafe {
                if !self.session.is_null() {
                    VTCompressionSessionInvalidate(self.session);
                    CFRelease(self.session as CFTypeRef);
                    self.session = ptr::null_mut();
                }
                if !self.pixel_buf.is_null() {
                    CVPixelBufferRelease(self.pixel_buf);
                    self.pixel_buf = ptr::null_mut();
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    struct CfRefGuard(*const c_void);
    #[cfg(target_os = "macos")]
    impl Drop for CfRefGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    #[cfg(target_os = "macos")]
    struct CvPixelBufGuard(CVPixelBufferRef);
    #[cfg(target_os = "macos")]
    impl Drop for CvPixelBufGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CVPixelBufferRelease(self.0) };
            }
        }
    }

    impl VideoToolboxH264Encoder {
        pub const fn supports_hevc() -> bool {
            true
        }

        pub fn new(width: u32, height: u32, fps: u32, bitrate_bps: u32) -> Result<Self, String> {
            Self::new_with_codec(width, height, fps, bitrate_bps, false)
        }

        pub fn new_with_codec(
            width: u32,
            height: u32,
            fps: u32,
            bitrate_bps: u32,
            prefer_hevc: bool,
        ) -> Result<Self, String> {
            Self::new_with_codec_and_qp(width, height, fps, bitrate_bps, prefer_hevc, None)
        }

        pub fn new_with_codec_and_qp(
            width: u32,
            height: u32,
            fps: u32,
            bitrate_bps: u32,
            prefer_hevc: bool,
            _explicit_qp: Option<(u8, u8)>,
        ) -> Result<Self, String> {
            let even_w = (width & !1).max(16);
            let even_h = (height & !1).max(16);
            let fps_clamped = fps.clamp(1, 144);
            let bps_clamped = bitrate_bps.clamp(100_000, 60_000_000);

            let mut slot = Box::new(CallbackSlot {
                is_hevc: prefer_hevc,
                output: Mutex::new(None),
            });
            let slot_ptr: *mut c_void = (&mut *slot as *mut CallbackSlot).cast();

            let mut session: VTCompressionSessionRef = ptr::null_mut();
            let mut active_hevc = prefer_hevc;
            let mut status = if prefer_hevc {
                unsafe {
                    VTCompressionSessionCreate(
                        ptr::null(),
                        even_w as i32,
                        even_h as i32,
                        K_CM_VIDEO_CODEC_TYPE_HEVC,
                        ptr::null(),
                        ptr::null(),
                        ptr::null(),
                        Some(vt_output_callback),
                        slot_ptr,
                        &mut session,
                    )
                }
            } else {
                -1
            };
            if status != 0 || session.is_null() {
                active_hevc = false;
                slot.is_hevc = false;
                session = ptr::null_mut();
                status = unsafe {
                    VTCompressionSessionCreate(
                        ptr::null(),
                        even_w as i32,
                        even_h as i32,
                        K_CM_VIDEO_CODEC_TYPE_H264,
                        ptr::null(),
                        ptr::null(),
                        ptr::null(),
                        Some(vt_output_callback),
                        slot_ptr,
                        &mut session,
                    )
                };
            }
            if status != 0 || session.is_null() {
                return Err(format!(
                    "VTCompressionSessionCreate({even_w}x{even_h}) failed: {status}"
                ));
            }

            let mut pixel_buf: CVPixelBufferRef = ptr::null_mut();
            let pb_status = unsafe {
                CVPixelBufferCreate(
                    ptr::null(),
                    even_w as usize,
                    even_h as usize,
                    K_CV_PIXEL_FORMAT_TYPE_32BGRA,
                    ptr::null(),
                    &mut pixel_buf,
                )
            };
            if pb_status != 0 || pixel_buf.is_null() {
                unsafe {
                    VTCompressionSessionInvalidate(session);
                    CFRelease(session as CFTypeRef);
                }
                return Err(format!("CVPixelBufferCreate failed: {pb_status}"));
            }

            let mut enc = Self {
                session,
                pixel_buf,
                slot,
                is_hevc: active_hevc,
                width: even_w,
                height: even_h,
                fps: fps_clamped,
                bitrate_bps: bps_clamped,
                frame_index: 0,
                next_pts_us: 0,
                last_encode_at: None,
            };
            enc.configure_properties()?;
            Ok(enc)
        }

        pub fn is_hevc(&self) -> bool {
            self.is_hevc
        }

        pub fn is_hardware_accelerated(&self) -> bool {
            true
        }

        fn configure_properties(&mut self) -> Result<(), String> {
            unsafe {
                let _ = VTSessionSetProperty(
                    self.session as VTSessionRef,
                    kVTCompressionPropertyKey_RealTime,
                    kCFBooleanTrue,
                );
                let _ = VTSessionSetProperty(
                    self.session as VTSessionRef,
                    kVTCompressionPropertyKey_AllowFrameReordering,
                    kCFBooleanFalse,
                );
                let _ = VTSessionSetProperty(
                    self.session as VTSessionRef,
                    kVTCompressionPropertyKey_AllowOpenGOP,
                    kCFBooleanFalse,
                );
                let _ = VTSessionSetProperty(
                    self.session as VTSessionRef,
                    kVTCompressionPropertyKey_PrioritizeEncodingSpeedOverQuality,
                    kCFBooleanFalse,
                );
                // Tag explicit ITU-R BT.709 color space so Windows D3D11VA & Android MediaCodec
                // never misinterpret macOS Display P3 / unspecified YCbCr matrices on UI text!
                let _ = VTSessionSetProperty(
                    self.session as VTSessionRef,
                    kVTCompressionPropertyKey_ColorPrimaries,
                    kCMFormatDescriptionColorPrimaries_ITU_R_709_2,
                );
                let _ = VTSessionSetProperty(
                    self.session as VTSessionRef,
                    kVTCompressionPropertyKey_TransferFunction,
                    kCMFormatDescriptionTransferFunction_ITU_R_709_2,
                );
                let _ = VTSessionSetProperty(
                    self.session as VTSessionRef,
                    kVTCompressionPropertyKey_YCbCrMatrix,
                    kCMFormatDescriptionYCbCrMatrix_ITU_R_709_2,
                );
                self.set_cf_int32(kVTCompressionPropertyKey_MaxFrameDelayCount, 0);
                if !self.is_hevc {
                    // Use H.264 High AutoLevel (CABAC + 8x8 DCT transform for ~30% sharper UI text)
                    // with strict `AllowFrameReordering = false` & `MaxFrameDelayCount = 0`
                    // (0 B-frames, 0 reorder latency), falling back to Main -> ConstrainedBaseline -> Baseline.
                    if VTSessionSetProperty(
                        self.session as VTSessionRef,
                        kVTCompressionPropertyKey_ProfileLevel,
                        kVTProfileLevel_H264_High_AutoLevel,
                    ) != 0
                        && VTSessionSetProperty(
                            self.session as VTSessionRef,
                            kVTCompressionPropertyKey_ProfileLevel,
                            kVTProfileLevel_H264_Main_AutoLevel,
                        ) != 0
                    {
                        // VideoToolbox added `kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel` in
                        // iOS 15.0 / macOS 12; resolve dynamically via `dlsym` so iOS 14.x does not abort
                        // during `dyld` launch binding.
                        let constrained_sym = libc::dlsym(
                            libc::RTLD_DEFAULT,
                            c"kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel".as_ptr(),
                        );
                        let constrained_level = if constrained_sym.is_null() {
                            ptr::null()
                        } else {
                            *(constrained_sym as *const CFStringRef)
                        };
                        let constrained_ok = !constrained_level.is_null()
                            && VTSessionSetProperty(
                                self.session as VTSessionRef,
                                kVTCompressionPropertyKey_ProfileLevel,
                                constrained_level,
                            ) == 0;
                        if !constrained_ok {
                            let _ = VTSessionSetProperty(
                                self.session as VTSessionRef,
                                kVTCompressionPropertyKey_ProfileLevel,
                                kVTProfileLevel_H264_Baseline_AutoLevel,
                            );
                        }
                    }
                }
                self.set_cf_int32(kVTCompressionPropertyKey_ExpectedFrameRate, self.fps as i32);
                // Ultra-long closed GOP (7,200 frames): eliminates periodic IDR bitrate spikes
                // because lost/late packets trigger an instant on-demand PLI keyframe in < 1 RTT!
                self.set_cf_int32(kVTCompressionPropertyKey_MaxKeyFrameInterval, 7_200);
                self.set_cf_int32(
                    kVTCompressionPropertyKey_AverageBitRate,
                    self.bitrate_bps as i32,
                );
                self.set_data_rate_limits(self.bitrate_bps);
                let prep = VTCompressionSessionPrepareToEncodeFrames(self.session);
                if prep != 0 {
                    return Err(format!("VTCompressionSessionPrepareToEncodeFrames failed: {prep}"));
                }
            }
            Ok(())
        }

        unsafe fn set_data_rate_limits(&self, bitrate_bps: u32) {
            // 3.6x 1-second peak burst allowance (`45 / 100` bytes/sec, floor 192 KB/s) so IDR keyframes
            // and UI motion never starve trailing P-frames into high-QP macroblock blur.
            let bytes_per_sec = ((u64::from(bitrate_bps) * 45) / 100).max(192 * 1024) as i32;
            let period_secs: f64 = 1.0;
            let n_bytes = unsafe {
                CFNumberCreate(
                    ptr::null(),
                    K_CF_NUMBER_SINT32_TYPE,
                    (&bytes_per_sec as *const i32).cast(),
                )
            };
            let n_secs = unsafe {
                CFNumberCreate(
                    ptr::null(),
                    K_CF_NUMBER_FLOAT64_TYPE,
                    (&period_secs as *const f64).cast(),
                )
            };
            if !n_bytes.is_null() && !n_secs.is_null() {
                let vals = [n_bytes, n_secs];
                let arr = unsafe { CFArrayCreate(ptr::null(), vals.as_ptr(), 2, &kCFTypeArrayCallBacks) };
                if !arr.is_null() {
                    let _ = unsafe {
                        VTSessionSetProperty(
                            self.session as VTSessionRef,
                            kVTCompressionPropertyKey_DataRateLimits,
                            arr,
                        )
                    };
                    unsafe { CFRelease(arr) };
                }
            }
            if !n_bytes.is_null() {
                unsafe { CFRelease(n_bytes) };
            }
            if !n_secs.is_null() {
                unsafe { CFRelease(n_secs) };
            }
        }

        unsafe fn set_cf_int32(&self, key: CFStringRef, value: i32) {
            let num = unsafe {
                CFNumberCreate(
                    ptr::null(),
                    K_CF_NUMBER_SINT32_TYPE,
                    (&value as *const i32).cast(),
                )
            };
            if !num.is_null() {
                let _ = unsafe { VTSessionSetProperty(self.session as VTSessionRef, key, num) };
                unsafe { CFRelease(num) };
            }
        }

        pub fn dimensions(&self) -> (u32, u32) {
            (self.width, self.height)
        }

        pub fn bitrate_bps(&self) -> u32 {
            self.bitrate_bps
        }

        pub fn set_bitrate(&mut self, bitrate_bps: u32) {
            let clamped = bitrate_bps.clamp(100_000, 60_000_000);
            if clamped.abs_diff(self.bitrate_bps) < 35_000 {
                return;
            }
            self.bitrate_bps = clamped;
            unsafe {
                self.set_cf_int32(kVTCompressionPropertyKey_AverageBitRate, clamped as i32);
                self.set_data_rate_limits(clamped);
            }
        }

        pub fn set_fps(&mut self, fps: u32) {
            let clamped = fps.clamp(1, 144);
            if clamped == self.fps {
                return;
            }
            self.fps = clamped;
            unsafe {
                self.set_cf_int32(kVTCompressionPropertyKey_ExpectedFrameRate, clamped as i32);
            }
        }

        pub fn set_quality_bounds(&mut self, _qp_min: u8, _qp_max: u8) {}

        fn submit_image_buffer(
            &mut self,
            image_buf: CVImageBufferRef,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            if let Ok(mut guard) = self.slot.output.lock() {
                *guard = None;
            }

            let now_enc = std::time::Instant::now();
            let nominal_us = (1_000_000i64 / i64::from(self.fps.max(1))).max(4_166);
            let dt_us = match self.last_encode_at {
                Some(prev) => (now_enc.saturating_duration_since(prev).as_micros())
                    .clamp(4_166, 125_000) as i64,
                None => nominal_us,
            };
            self.last_encode_at = Some(now_enc);
            let pts_us = self.next_pts_us;
            self.next_pts_us = self.next_pts_us.saturating_add(dt_us);
            let pts = CMTime {
                value: pts_us,
                timescale: 1_000_000,
                flags: 1, // kCMTimeFlags_Valid
                epoch: 0,
            };
            self.frame_index = self.frame_index.saturating_add(1);

            let frame_props = if force_keyframe || self.frame_index == 1 {
                unsafe {
                    let keys = [kVTEncodeFrameOptionKey_ForceKeyFrame];
                    let vals = [kCFBooleanTrue];
                    CFDictionaryCreate(
                        ptr::null(),
                        keys.as_ptr(),
                        vals.as_ptr(),
                        1,
                        &kCFTypeDictionaryKeyCallBacks,
                        &kCFTypeDictionaryValueCallBacks,
                    )
                }
            } else {
                ptr::null()
            };

            let mut info_flags: u32 = 0;
            let enc_st = unsafe {
                VTCompressionSessionEncodeFrame(
                    self.session,
                    image_buf,
                    pts,
                    kCMTimeInvalid,
                    frame_props,
                    ptr::null_mut(),
                    &mut info_flags,
                )
            };
            if !frame_props.is_null() {
                unsafe { CFRelease(frame_props as CFTypeRef) };
            }
            if enc_st != 0 {
                return Err(format!("VTCompressionSessionEncodeFrame failed: {enc_st}"));
            }

            let flush_st = unsafe { VTCompressionSessionCompleteFrames(self.session, kCMTimeInvalid) };
            if flush_st != 0 {
                return Err(format!(
                    "VTCompressionSessionCompleteFrames failed: {flush_st}"
                ));
            }

            let encoded = self
                .slot
                .output
                .lock()
                .ok()
                .and_then(|mut g| g.take())
                .ok_or_else(|| "VideoToolbox produced no output frame".to_owned())??;

            Ok((encoded.0, encoded.1, self.width, self.height))
        }

        /// True zero-copy GPU `IOSurface` (`BGRA8Unorm`) -> Apple Silicon `VideoToolbox` Media Engine
        /// hardware H.264/HEVC encode (`0` CPU pixel reads, hardware-scaled to `max_short_edge_px`).
        pub fn encode_iosurface(
            &mut self,
            surface_id: u32,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            self.encode_iosurface_scaled(surface_id, 0, force_keyframe)
        }

        pub fn encode_iosurface_scaled(
            &mut self,
            surface_id: u32,
            max_short_edge_px: u32,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            #[cfg(not(target_os = "macos"))]
            {
                let _ = (surface_id, max_short_edge_px, force_keyframe);
                Err("IOSurface zero-copy encode is macOS-only".into())
            }
            #[cfg(target_os = "macos")]
            {
                if surface_id == 0 {
                    return Err("IOSurface ID is 0".into());
                }
                let surf = unsafe { IOSurfaceLookup(surface_id) };
                if surf.is_null() {
                    return Err(format!("IOSurfaceLookup({surface_id}) returned null"));
                }
                let _surf_guard = CfRefGuard(surf as *const c_void);

                let sw = unsafe { IOSurfaceGetWidth(surf) } as u32;
                let sh = unsafe { IOSurfaceGetHeight(surf) } as u32;
                if sw < 16 || sh < 16 || (sw & 1) != 0 || (sh & 1) != 0 {
                    return Err(format!("IOSurface {sw}x{sh} requires even >=16 dimensions"));
                }
                let (dst_w, dst_h) = super::compute_scaled_even_dims(sw, sh, max_short_edge_px);
                if dst_w != self.width || dst_h != self.height {
                    *self = Self::new_with_codec(dst_w, dst_h, self.fps, self.bitrate_bps, self.is_hevc)?;
                }

                let mut io_pb: CVPixelBufferRef = ptr::null_mut();
                let pb_st = unsafe {
                    CVPixelBufferCreateWithIOSurface(ptr::null(), surf, ptr::null(), &mut io_pb)
                };
                if pb_st != 0 || io_pb.is_null() {
                    return Err(format!("CVPixelBufferCreateWithIOSurface failed: {pb_st}"));
                }
                let _pb_guard = CvPixelBufGuard(io_pb);

                self.submit_image_buffer(io_pb as CVImageBufferRef, force_keyframe)
            }
        }

        /// Drains any additional already-encoded access units queued from a multi-output hardware MFT tick.
        pub fn take_pending_output(&mut self) -> Option<(Vec<u8>, bool, u32, u32)> {
            None
        }

        /// Polls non-blocking pending hardware encoder outputs without submitting a new input frame.
        #[allow(clippy::type_complexity)]
        pub fn poll_pending_outputs(
            &mut self,
        ) -> Result<Option<(Vec<u8>, bool, u32, u32)>, String> {
            Ok(self.take_pending_output())
        }

        /// Hardware-encodes an RGBA8888 frame into Annex-B H.264/HEVC bytes (`(annex_b, is_keyframe)`).
        /// Automatically recreates the compression session if dimensions change.
        pub fn encode_rgba(
            &mut self,
            rgba: &[u8],
            src_w: u32,
            src_h: u32,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            self.encode_rgba_scaled(rgba, src_w, src_h, 0, force_keyframe)
        }

        pub fn encode_rgba_scaled(
            &mut self,
            rgba: &[u8],
            src_w: u32,
            src_h: u32,
            max_short_edge_px: u32,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            let sw = src_w as usize;
            let sh = src_h as usize;
            if sw < 2 || sh < 2 || sw > 32_768 || sh > 32_768 {
                return Err("RGBA source dimensions out of supported 2..=32768 range".into());
            }
            let src_stride = sw
                .checked_mul(4)
                .ok_or_else(|| "RGBA source stride overflow".to_owned())?;
            let needed = src_stride
                .checked_mul(sh)
                .ok_or_else(|| "RGBA source buffer size overflow".to_owned())?;
            if rgba.len() < needed {
                return Err("RGBA frame shorter than expected dimensions".into());
            }

            let (dst_w, dst_h) = super::compute_scaled_even_dims(src_w, src_h, max_short_edge_px);
            if dst_w != self.width || dst_h != self.height {
                *self = Self::new_with_codec(dst_w, dst_h, self.fps, self.bitrate_bps, self.is_hevc)?;
            }

            unsafe {
                let lock_st = CVPixelBufferLockBaseAddress(self.pixel_buf, 0);
                if lock_st != 0 {
                    return Err(format!("CVPixelBufferLockBaseAddress failed: {lock_st}"));
                }
                let dst_base = CVPixelBufferGetBaseAddress(self.pixel_buf);
                let dst_stride = CVPixelBufferGetBytesPerRow(self.pixel_buf);
                let copy_cols = dst_w as usize;
                if !dst_base.is_null() && dst_stride >= copy_cols * 4 {
                    if src_w >= dst_w
                        && src_h >= dst_h
                        && (src_w & !1) == dst_w
                        && (src_h & !1) == dst_h
                    {
                        for y in 0..(dst_h as usize) {
                            let src_row = &rgba[y * src_stride..y * src_stride + copy_cols * 4];
                            let dst_row = std::slice::from_raw_parts_mut(
                                dst_base.add(y * dst_stride),
                                copy_cols * 4,
                            );
                            for (&s, d) in src_row.as_chunks::<4>().0.iter().zip(dst_row.as_chunks_mut::<4>().0.iter_mut()) {
                                let px = u32::from_le_bytes(s);
                                let bgra = ((px & 0x0000_00FF) << 16)
                                    | (px & 0x0000_FF00)
                                    | ((px >> 16) & 0x0000_00FF)
                                    | 0xFF00_0000;
                                *d = bgra.to_le_bytes();
                            }
                        }
                    } else {
                        for dy in 0..(dst_h as usize) {
                            let sy = ((dy * sh) / (dst_h as usize)).min(sh - 1);
                            let src_row = &rgba[sy * src_stride..sy * src_stride + src_stride];
                            let dst_row = std::slice::from_raw_parts_mut(
                                dst_base.add(dy * dst_stride),
                                copy_cols * 4,
                            );
                            for dx in 0..copy_cols {
                                let sx = (((dx * sw) / copy_cols).min(sw - 1)) * 4;
                                let dp = dx * 4;
                                dst_row[dp] = src_row[sx + 2];
                                dst_row[dp + 1] = src_row[sx + 1];
                                dst_row[dp + 2] = src_row[sx];
                                dst_row[dp + 3] = 255;
                            }
                        }
                    }
                }
                let _ = CVPixelBufferUnlockBaseAddress(self.pixel_buf, 0);
            }

            self.submit_image_buffer(self.pixel_buf as CVImageBufferRef, force_keyframe)
        }
    }
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn clamp_win_cpu_mft_dims(w: u32, h: u32, cap_720p: bool) -> (u32, u32) {
    clamp_win_cpu_mft_dims_for_mode(w, h, cap_720p, false)
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn clamp_win_cpu_mft_dims_for_mode(
    w: u32,
    h: u32,
    cap_720p: bool,
    allow_native_2k: bool,
) -> (u32, u32) {
    let mut dw = (w & !1).max(16);
    let mut dh = (h & !1).max(16);
    let (long_cap, short_cap) = if cap_720p {
        (1280u32, 720u32)
    } else if allow_native_2k {
        (3440u32, 1600u32)
    } else {
        (1920u32, 1080u32)
    };
    let (cap_w, cap_h) = if dw >= dh {
        (long_cap, short_cap)
    } else {
        (short_cap, long_cap)
    };
    if dw > cap_w || dh > cap_h {
        let scale_w = (cap_w as f64) / (dw as f64);
        let scale_h = (cap_h as f64) / (dh as f64);
        let scale = scale_w.min(scale_h);
        dw = (((dw as f64 * scale).round() as u32) & !1).clamp(16, cap_w);
        dh = (((dh as f64 * scale).round() as u32) & !1).clamp(16, cap_h);
    }
    (dw, dh)
}

/// Computes the minimum QP floor for Windows MFTs, relaxing the CPU fallback floor (`18` -> `12`)
/// when `Original` sharpness (`qp_min <= 14`) is explicitly requested.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
#[inline]
pub(crate) fn effective_win_cpu_qp_min(
    raw_qmin: u32,
    is_hw_mft: bool,
    explicit_qp: Option<(u32, u32)>,
) -> u32 {
    if is_hw_mft {
        raw_qmin.clamp(10, 36)
    } else if explicit_qp.is_some_and(|(eq_min, _)| eq_min <= 10) {
        raw_qmin.clamp(12, 36)
    } else {
        raw_qmin.clamp(10, 36).max(18)
    }
}

/// Returns `(nominal_init_fps, runtime_fps_cap, clamped_bitrate_bps)` for Windows MFTs.
/// Synchronous hardware MFTs (`is_sw_cpu_mft == false`) keep full hardware headroom (`144 FPS`, `60 Mbps`),
/// while true CPU MFT (`CLSID_CMS_H264_ENCODER_MFT`, `is_sw_cpu_mft == true`) raises manual ceilings to
/// `60 FPS` and `20 Mbps` (or `32 Mbps` in `Original` clarity mode).
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn compute_win_mft_ceilings(
    is_sw_cpu_mft: bool,
    fps: u32,
    bitrate_bps: u32,
) -> (u32, u32, u32) {
    compute_win_mft_ceilings_for_mode(is_sw_cpu_mft, false, fps, bitrate_bps)
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn compute_win_mft_ceilings_for_mode(
    is_sw_cpu_mft: bool,
    original_quality: bool,
    fps: u32,
    bitrate_bps: u32,
) -> (u32, u32, u32) {
    let fps_clamped = fps.clamp(1, 144);
    if is_sw_cpu_mft {
        let max_bps = if original_quality {
            32_000_000
        } else {
            20_000_000
        };
        let min_nominal_fps = if original_quality { 10 } else { 15 };
        (
            fps.clamp(min_nominal_fps, 60),
            fps_clamped.min(60),
            bitrate_bps.clamp(100_000, max_bps),
        )
    } else {
        (
            fps_clamped.max(15),
            fps_clamped,
            bitrate_bps.clamp(100_000, 60_000_000),
        )
    }
}

/// Computes target `(encode_w, encode_h, sw_ready_for_hw_retry, need_reinit)` for Windows MFT
/// encoding frames so GPU-less / SW-only hosts consistently clamp dimensions and never trigger a
/// per-frame teardown/re-init storm or periodic HW-probe storm when no HW cooldown occurred.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_win_mft_frame_encode(
    cur_width: u32,
    cur_height: u32,
    is_sw_cpu_mft: bool,
    cpu_720p_cap: bool,
    allow_native_2k: bool,
    pending_sw_original_reinit: bool,
    hw_cooldown_fallback: bool,
    prefer_hw_now: bool,
    frame_index: i64,
    scaled_even_w: u32,
    scaled_even_h: u32,
) -> (u32, u32, bool, bool) {
    let sw_ready_for_hw_retry = is_sw_cpu_mft
        && hw_cooldown_fallback
        && prefer_hw_now
        && frame_index > 0
        && frame_index % 300 == 0;
    let (even_w, even_h) = if is_sw_cpu_mft && !sw_ready_for_hw_retry {
        if cpu_720p_cap {
            clamp_win_cpu_mft_dims(scaled_even_w, scaled_even_h, true)
        } else {
            clamp_win_cpu_mft_dims_for_mode(scaled_even_w, scaled_even_h, false, allow_native_2k)
        }
    } else {
        (scaled_even_w, scaled_even_h)
    };
    let need_reinit = even_w != cur_width
        || even_h != cur_height
        || pending_sw_original_reinit
        || sw_ready_for_hw_retry;
    (even_w, even_h, sw_ready_for_hw_retry, need_reinit)
}

#[cfg(target_os = "windows")]
mod win_mf {
    use std::mem::ManuallyDrop;
    use std::ptr;

    use windows::core::{GUID, Interface, PWSTR};
    use windows::Win32::Foundation::{SIZE, VARIANT_FALSE, VARIANT_TRUE};
    use windows::Win32::Media::MediaFoundation::{
        CODECAPI_AVEncCommonBufferSize, CODECAPI_AVEncCommonLowLatency,
        CODECAPI_AVEncCommonMaxBitRate, CODECAPI_AVEncCommonMeanBitRate,
        CODECAPI_AVEncCommonQuality, CODECAPI_AVEncCommonQualityVsSpeed,
        CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncCommonRealTime,
        CODECAPI_AVEncH264CABACEnable, CODECAPI_AVEncMPVDefaultBPictureCount,
        CODECAPI_AVEncMPVGOPOpen, CODECAPI_AVEncMPVGOPSize, CODECAPI_AVEncMPVSceneDetection,
        CODECAPI_AVEncNumWorkerThreads, CODECAPI_AVEncVideoForceKeyFrame,
        CODECAPI_AVEncVideoMaxKeyframeDistance, CODECAPI_AVEncVideoMaxNumRefFrame,
        CODECAPI_AVEncVideoMaxQP, CODECAPI_AVEncVideoMinQP, CODECAPI_AVLowLatencyMode,
        CODECAPI_AVScenarioInfo, ICodecAPI, IMF2DBuffer, IMFActivate, IMFMediaBuffer, IMFMediaType,
        IMFSample, IMFShutdown, IMFTransform, MFCreateAlignedMemoryBuffer, MFCreateMediaType,
        MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Video, MFNominalRange_16_235, MFOffset,
        MFSampleExtension_CleanPoint, MFStartup, MFTEnumEx, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_SYNCMFT, MFT_FRIENDLY_NAME_Attribute,
        MFT_INPUT_STREAM_INFO, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
        MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_END_STREAMING,
        MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER,
        MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
        MFT_REGISTER_TYPE_INFO, MFT_TRANSFORM_CLSID_Attribute, MFVideoArea, MFVideoFormat_H264,
        MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFVideoPrimaries_BT709,
        MFVideoTransFunc_709, MFVideoTransferMatrix_BT709, MF_E_TRANSFORM_NEED_MORE_INPUT,
        MF_E_TRANSFORM_STREAM_CHANGE, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
        MF_MT_FRAME_SIZE, MF_MT_GEOMETRIC_APERTURE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
        MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_MPEG_SEQUENCE_HEADER, MF_MT_MPEG2_PROFILE,
        MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_TRANSFER_FUNCTION,
        MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX, MF_VERSION,
        eAVEncCommonRateControlMode_CBR, eAVEncCommonRateControlMode_LowDelayVBR,
        eAVEncCommonRateControlMode_PeakConstrainedVBR, eAVEncH264VProfile_Base,
        eAVScenarioInfo_DisplayRemoting,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree,
    };
    use windows::Win32::System::Variant::{
        VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BOOL, VT_UI4,
    };

    /// Built-in Windows 10/11 synchronous H.264 encoder MFT (`mfh264enc.dll`).
    const CLSID_CMS_H264_ENCODER_MFT: GUID =
        GUID::from_u128(0x6ca50344_051a_4ded_9779_a43305165e35);
    /// `eAVEncH264VProfile_Main` (`77`) and `eAVEncH264VProfile_High` (`100`).
    const H264_PROFILE_MAIN: u32 = 77;
    const H264_PROFILE_HIGH: u32 = 100;

    fn make_variant_bool(val: bool) -> VARIANT {
        VARIANT {
            Anonymous: VARIANT_0 {
                Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                    vt: VT_BOOL,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: VARIANT_0_0_0 {
                        boolVal: if val { VARIANT_TRUE } else { VARIANT_FALSE },
                    },
                }),
            },
        }
    }

    fn make_variant_u32(val: u32) -> VARIANT {
        VARIANT {
            Anonymous: VARIANT_0 {
                Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                    vt: VT_UI4,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: VARIANT_0_0_0 { ulVal: val },
                }),
            },
        }
    }

    static WIN_ASYNC_MFT_COOLDOWN_UNTIL_MS: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    static WIN_ASYNC_MFT_STRIKES: std::sync::atomic::AtomicU32 =
        std::sync::atomic::AtomicU32::new(0);

    static WIN_ASYNC_MFT_EPOCH: std::sync::OnceLock<std::time::Instant> =
        std::sync::OnceLock::new();

    fn win_async_mft_now_ms() -> u64 {
        let epoch = WIN_ASYNC_MFT_EPOCH.get_or_init(std::time::Instant::now);
        (epoch.elapsed().as_millis() as u64).saturating_add(1)
    }

    fn is_win_async_mft_in_cooldown() -> bool {
        let until = WIN_ASYNC_MFT_COOLDOWN_UNTIL_MS.load(std::sync::atomic::Ordering::Relaxed);
        until > 0 && win_async_mft_now_ms() < until
    }

    fn record_win_async_mft_stall() -> u64 {
        let strikes = WIN_ASYNC_MFT_STRIKES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .saturating_add(1);
        let cooldown_ms = match strikes {
            1 => 30_000,
            2 => 120_000,
            _ => 300_000,
        };
        WIN_ASYNC_MFT_COOLDOWN_UNTIL_MS.store(
            win_async_mft_now_ms().saturating_add(cooldown_ms),
            std::sync::atomic::Ordering::Relaxed,
        );
        cooldown_ms
    }

    fn reset_win_async_mft_strikes_if_needed() {
        if WIN_ASYNC_MFT_STRIKES.load(std::sync::atomic::Ordering::Relaxed) > 0 {
            WIN_ASYNC_MFT_STRIKES.store(0, std::sync::atomic::Ordering::Relaxed);
        }
    }

    fn record_mft_warn_once(reason: &str) {
        static LOGGED_REASONS: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashSet<String>>,
        > = std::sync::OnceLock::new();
        let lock = LOGGED_REASONS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()));
        let should_log = if let Ok(mut set) = lock.lock() {
            if set.contains(reason) {
                false
            } else {
                if set.len() >= 64 {
                    set.clear();
                }
                set.insert(reason.to_owned());
                true
            }
        } else {
            true
        };
        if should_log {
            kuku_proto::record_diag(kuku_proto::DiagLevel::Warn, "video.encoder", reason);
        }
    }

    struct SendEventGen(windows::Win32::Media::MediaFoundation::IMFMediaEventGenerator);
    // SAFETY: `IMFMediaEventGenerator::GetEvent` is thread-safe across MTA threads initialized
    // with `CoInitializeEx(None, COINIT_MULTITHREADED)`.
    unsafe impl Send for SendEventGen {}

    const WIN_MFT_INPUT_RING_LEN: usize = 12;
    const MFT_OUTPUT_STATUS_INCOMPLETE_FLAG: u32 = 0x0000_0001;

    struct MftCandidateEntry {
        activate: IMFActivate,
        transform: IMFTransform,
        is_async: bool,
        is_sw_cpu: bool,
        adapter_luid: Option<u64>,
        has_display_output: bool,
        vendor_id: u32,
        adapter_name: String,
        mft_name: String,
    }

    pub struct VideoToolboxH264Encoder {
        transform: IMFTransform,
        activate: Option<IMFActivate>,
        codec_api: Option<ICodecAPI>,
        dxgi_manager: Option<windows::Win32::Media::MediaFoundation::IMFDXGIDeviceManager>,
        _d3d11_device: Option<windows::Win32::Graphics::Direct3D11::ID3D11Device>,
        async_event_rx: Option<std::sync::mpsc::Receiver<u32>>,
        is_async_mft: bool,
        is_sw_cpu_mft: bool,
        hw_cooldown_fallback: bool,
        cpu_720p_cap: bool,
        initialized_original_sw: bool,
        pending_sw_original_reinit: bool,
        is_shut_down: bool,
        provides_output_samples: bool,
        input_ring: Vec<(IMFSample, IMFMediaBuffer)>,
        ring_write_cursor: usize,
        input_alloc_bytes: u32,
        strided_nv12_scratch: Vec<u8>,
        reusable_out_sample: Option<IMFSample>,
        cached_sps: Vec<u8>,
        cached_pps: Vec<u8>,
        pending_outputs: std::collections::VecDeque<(Vec<u8>, bool)>,
        staging_incomplete_au: Option<(Vec<u8>, bool, Option<i64>)>,
        last_output_pts_100ns: Option<i64>,
        saw_multi_slice_au: bool,
        need_input_credits: u32,
        async_empty_streak: u32,
        sync_empty_streak: u32,
        has_emitted_any_frame: bool,
        pending_force_idr: bool,
        awaiting_forced_kf_output: bool,
        forced_kf_latched: bool,
        applied_qp_bounds: (u32, u32),
        explicit_qp_bounds: Option<(u32, u32)>,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_bps: u32,
        frame_index: i64,
        next_pts_100ns: i64,
        last_encode_at: Option<std::time::Instant>,
    }

    // SAFETY: Exclusively owned and accessed behind `&mut self` on `spawn_blocking` worker threads
    // (MTA COM initialized on every entry).
    unsafe impl Send for VideoToolboxH264Encoder {}

    impl Drop for VideoToolboxH264Encoder {
        fn drop(&mut self) {
            unsafe {
                self.shutdown_mft_resources();
            }
        }
    }

    impl VideoToolboxH264Encoder {
        /// Deterministically flushes and shuts down the underlying hardware/sync MFT session
        /// (`IMFShutdown::Shutdown` + `IMFActivate::ShutdownObject`) BEFORE releasing or replacing
        /// `*self` so GPU VRAM surfaces and NVENC/AMF/QSV hardware encoder slots never leak across
        /// dynamic resolution switches or reconnects.
        unsafe fn shutdown_mft_resources(&mut self) {
            if self.is_shut_down {
                return;
            }
            self.is_shut_down = true;
            self.pending_outputs.clear();
            self.staging_incomplete_au = None;
            self.input_ring.clear();
            self.strided_nv12_scratch.clear();
            self.reusable_out_sample = None;
            self.async_event_rx = None;
            self.codec_api = None;
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
                let _ = self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
                let _ = self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
                if self.dxgi_manager.is_some() {
                    let _ = self.transform.ProcessMessage(
                        windows::Win32::Media::MediaFoundation::MFT_MESSAGE_SET_D3D_MANAGER,
                        0,
                    );
                }
                if let Ok(shutdown) = self.transform.cast::<IMFShutdown>() {
                    let _ = shutdown.Shutdown();
                }
                if let Some(act) = self.activate.take() {
                    let _ = act.ShutdownObject();
                }
                self.dxgi_manager = None;
                self._d3d11_device = None;
            }
        }

        unsafe fn cache_sequence_header_from_media_type(
            mt: &IMFMediaType,
            cached_sps: &mut Vec<u8>,
            cached_pps: &mut Vec<u8>,
        ) {
            let mut blob_ptr: *mut u8 = ptr::null_mut();
            let mut blob_len: u32 = 0;
            unsafe {
                if mt
                    .GetAllocatedBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut blob_ptr, &mut blob_len)
                    .is_ok()
                {
                    if !blob_ptr.is_null() && blob_len > 0 {
                        let slice = std::slice::from_raw_parts(blob_ptr, blob_len as usize);
                        super::extract_sps_pps_from_annex_b(slice, cached_sps, cached_pps);
                    }
                    if !blob_ptr.is_null() {
                        CoTaskMemFree(Some(blob_ptr.cast_const().cast()));
                    }
                }
            }
        }
        /// Microsoft's built-in CPU H.264 MFT (`CLSID_CMS_H264_ENCODER_MFT` / `mfh264enc.dll`)
        /// supports up to `2048x2048` and Level 4.1/4.2 (`8,160 <= 8,192` macroblocks). Clamp CPU
        /// fallback dimensions to `1920x1080` (proportional) so `1920x1080` encodes 1:1 unscaled
        /// and 2K/4K screens on GPU-less Windows Servers encode at crisp `1920x1080`!
        fn clamp_cpu_mft_dims_for_mode(w: u32, h: u32, allow_native_2k: bool) -> (u32, u32) {
            super::clamp_win_cpu_mft_dims_for_mode(w, h, false, allow_native_2k)
        }

        fn clamp_cpu_mft_dims(w: u32, h: u32) -> (u32, u32) {
            super::clamp_win_cpu_mft_dims(w, h, false)
        }

        fn clamp_cpu_mft_720p_dims(w: u32, h: u32) -> (u32, u32) {
            super::clamp_win_cpu_mft_dims(w, h, true)
        }

        unsafe fn tag_bt709_studio_color(mt: &IMFMediaType) {
            unsafe {
                let _ = mt.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32);
                let _ = mt.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32);
                let _ = mt.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32);
                let _ = mt.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32);
                let _ = mt.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1u64);
            }
        }

        unsafe fn tag_visible_display_aperture(mt: &IMFMediaType, w_px: u32, h_px: u32) {
            let area = MFVideoArea {
                OffsetX: MFOffset { fract: 0, value: 0 },
                OffsetY: MFOffset { fract: 0, value: 0 },
                Area: SIZE {
                    cx: w_px as i32,
                    cy: h_px as i32,
                },
            };
            unsafe {
                let area_bytes = std::slice::from_raw_parts(
                    (&raw const area).cast::<u8>(),
                    std::mem::size_of::<MFVideoArea>(),
                );
                let _ = mt.SetBlob(&MF_MT_GEOMETRIC_APERTURE, area_bytes);
                let _ = mt.SetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, area_bytes);
            }
        }

        unsafe fn strip_optional_layout_attrs(mt: &IMFMediaType) {
            unsafe {
                let _ = mt.DeleteItem(&MF_MT_GEOMETRIC_APERTURE);
                let _ = mt.DeleteItem(&MF_MT_MINIMUM_DISPLAY_APERTURE);
                let _ = mt.DeleteItem(&MF_MT_DEFAULT_STRIDE);
            }
        }

        unsafe fn apply_rate_and_qp_props(
            api: &ICodecAPI,
            dims: (u32, u32),
            bps_clamped: u32,
            is_hw_mft: bool,
            explicit_qp: Option<(u32, u32)>,
            prev_qp: &mut (u32, u32),
        ) {
            unsafe {
                let (w_px, h_px) = dims;
                let v_bps = make_variant_u32(bps_clamped);
                let _ = api.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &v_bps);
                let min_idr_bytes =
                    ((u64::from(w_px) * u64::from(h_px)) / 4).clamp(256 * 1024, 4_000_000) as u32;
                let max_bps = if is_hw_mft {
                    ((u64::from(bps_clamped) * 3) / 2)
                        .max(u64::from(min_idr_bytes) * 4)
                        .clamp(500_000, 100_000_000) as u32
                } else {
                    ((u64::from(bps_clamped) * 5) / 4).clamp(250_000, 75_000_000) as u32
                };
                let v_max = make_variant_u32(max_bps);
                let _ = api.SetValue(&CODECAPI_AVEncCommonMaxBitRate, &v_max);
                // CRITICAL: H.264 `CODECAPI_AVEncCommonBufferSize` is in BYTES (not bits!).
                // High-res hardware MFTs need >= `min_idr_bytes` HRD/CPB headroom so bottom slices
                // of 2K/3K+ IDRs never starve into macroblock mosaic.
                let vbv_bytes = if is_hw_mft {
                    (bps_clamped / 8)
                        .max(min_idr_bytes)
                        .clamp(256 * 1024, 6_000_000)
                } else {
                    (bps_clamped / 16).clamp(128 * 1024, 2_500_000)
                };
                let v_vbv = make_variant_u32(vbv_bytes);
                let _ = api.SetValue(&CODECAPI_AVEncCommonBufferSize, &v_vbv);

                let (auto_qmin, auto_qmax, mut quality_pct) =
                    super::calc_h264_q_values(w_px, h_px, bps_clamped);
                let (raw_qmin, raw_qmax) = explicit_qp.unwrap_or((auto_qmin, auto_qmax));
                let qp_min = super::effective_win_cpu_qp_min(raw_qmin, is_hw_mft, explicit_qp);
                if !is_hw_mft && explicit_qp.is_some_and(|(eq_min, _)| eq_min <= 10) {
                    quality_pct = quality_pct.max(85);
                }
                let qp_max = if is_hw_mft {
                    raw_qmax.max(46).clamp(qp_min + 4, 48)
                } else {
                    raw_qmax.clamp(qp_min + 4, 48)
                };
                let v_qual = make_variant_u32(quality_pct);
                let _ = api.SetValue(&CODECAPI_AVEncCommonQuality, &v_qual);
                if *prev_qp != (qp_min, qp_max) {
                    let v_qmin = make_variant_u32(qp_min);
                    let v_qmax = make_variant_u32(qp_max);
                    let _ = api.SetValue(&CODECAPI_AVEncVideoMinQP, &v_qmin);
                    let _ = api.SetValue(&CODECAPI_AVEncVideoMaxQP, &v_qmax);
                    *prev_qp = (qp_min, qp_max);
                }
            }
        }

        unsafe fn apply_low_latency_props(
            api: &ICodecAPI,
            dims: (u32, u32),
            bps_clamped: u32,
            is_hw_mft: bool,
            chosen_prof: u32,
            explicit_qp: Option<(u32, u32)>,
            qp_state: &mut (u32, u32),
        ) {
            unsafe {
                let (w_px, h_px) = dims;
                let v_remoting = make_variant_u32(eAVScenarioInfo_DisplayRemoting.0 as u32);
                let _ = api.SetValue(&CODECAPI_AVScenarioInfo, &v_remoting);

                let v_true = make_variant_bool(true);
                let v_false = make_variant_bool(false);
                let _ = api.SetValue(&CODECAPI_AVLowLatencyMode, &v_true);
                let _ = api.SetValue(&CODECAPI_AVEncCommonLowLatency, &v_true);
                let _ = api.SetValue(&CODECAPI_AVEncCommonRealTime, &v_true);

                // Strictly 0 B-frames, closed GOP, 0 scene-cut IDR spikes, max 2 ref frames.
                let v_zero = make_variant_u32(0);
                let _ = api.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &v_zero);
                let _ = api.SetValue(&CODECAPI_AVEncMPVGOPOpen, &v_false);
                let _ = api.SetValue(&CODECAPI_AVEncMPVSceneDetection, &v_zero);
                let v_refs = make_variant_u32(2);
                let _ = api.SetValue(&CODECAPI_AVEncVideoMaxNumRefFrame, &v_refs);
                let is_original_sw = !is_hw_mft && explicit_qp.is_some_and(|(qmin, _)| qmin <= 10);
                if (is_hw_mft || is_original_sw) && chosen_prof >= H264_PROFILE_MAIN {
                    let _ = api.SetValue(&CODECAPI_AVEncH264CABACEnable, &v_true);
                } else if !is_hw_mft {
                    let _ = api.SetValue(&CODECAPI_AVEncH264CABACEnable, &v_false);
                }

                // QualityVsSpeed=35 on GPU MFTs (AMF/NVENC/QSV) enables full CABAC/8x8 RDO & deblocking
                // in <2ms so ClearType text over complex desktop wallpapers stays razor-sharp;
                // QualityVsSpeed=28 on CPU Original mode preserves crisp 2K text, while `0` on
                // standard CPU fallback cuts software CPU load >55%.
                let qvs = if is_hw_mft {
                    35
                } else if is_original_sw {
                    28
                } else {
                    0
                };
                let v_speed = make_variant_u32(qvs);
                let _ = api.SetValue(&CODECAPI_AVEncCommonQualityVsSpeed, &v_speed);
                let cpu_threads = if is_hw_mft {
                    4u32
                } else {
                    std::thread::available_parallelism()
                        .map(|n| (n.get() / 2).clamp(2, 4) as u32)
                        .unwrap_or(2)
                };
                let v_threads = make_variant_u32(cpu_threads);
                let _ = api.SetValue(&CODECAPI_AVEncNumWorkerThreads, &v_threads);

                // Bounded self-healing GOP on GPU hardware MFTs (~30-60s clean-point cadence so
                // any transient driver/DPB glitch self-heals instead of persisting for 9.7 hours),
                // while keeping long GOP on CPU fallback to avoid software IDR spikes.
                let gop_candidates: &[u32] = if is_hw_mft {
                    &[7_200, 14_400]
                } else {
                    &[7_200, 65_535, 1_048_575]
                };
                let max_kdist = if is_hw_mft { 7_200u32 } else { 65_535u32 };
                for &gop in gop_candidates {
                    let v_gop = make_variant_u32(gop);
                    if api.SetValue(&CODECAPI_AVEncMPVGOPSize, &v_gop).is_ok() {
                        break;
                    }
                }
                let v_kdist = make_variant_u32(max_kdist);
                let _ = api.SetValue(&CODECAPI_AVEncVideoMaxKeyframeDistance, &v_kdist);

                let rc_order = if is_hw_mft {
                    [
                        eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
                        eAVEncCommonRateControlMode_CBR.0 as u32,
                        eAVEncCommonRateControlMode_LowDelayVBR.0 as u32,
                    ]
                } else {
                    [
                        eAVEncCommonRateControlMode_LowDelayVBR.0 as u32,
                        eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
                        eAVEncCommonRateControlMode_CBR.0 as u32,
                    ]
                };
                for rc_mode in rc_order {
                    let v_rc = make_variant_u32(rc_mode);
                    if api.SetValue(&CODECAPI_AVEncCommonRateControlMode, &v_rc).is_ok() {
                        break;
                    }
                }

                *qp_state = (0, 0);
                Self::apply_rate_and_qp_props(
                    api,
                    (w_px, h_px),
                    bps_clamped,
                    is_hw_mft,
                    explicit_qp,
                    qp_state,
                );
            }
        }

        pub fn new(width: u32, height: u32, fps: u32, bitrate_bps: u32) -> Result<Self, String> {
            Self::new_with_codec(width, height, fps, bitrate_bps, false)
        }

        pub fn new_with_codec(
            width: u32,
            height: u32,
            fps: u32,
            bitrate_bps: u32,
            prefer_hevc: bool,
        ) -> Result<Self, String> {
            Self::new_with_codec_and_qp(width, height, fps, bitrate_bps, prefer_hevc, None)
        }

        pub fn new_with_codec_and_qp(
            width: u32,
            height: u32,
            fps: u32,
            bitrate_bps: u32,
            _prefer_hevc: bool,
            explicit_qp: Option<(u8, u8)>,
        ) -> Result<Self, String> {
            let prefer_hw = crate::net_profile::active_network_profile().win_prefer_hw_mft
                && !is_win_async_mft_in_cooldown();
            let mapped_qp = explicit_qp.map(|(qmin, qmax)| (u32::from(qmin), u32::from(qmax)));
            Self::new_internal(width, height, fps, bitrate_bps, prefer_hw, mapped_qp)
        }

        fn new_internal(
            width: u32,
            height: u32,
            fps: u32,
            bitrate_bps: u32,
            prefer_hw_mft: bool,
            explicit_qp_bounds: Option<(u32, u32)>,
        ) -> Result<Self, String> {
            struct InitializedMftConfig {
                codec_api: Option<ICodecAPI>,
                provides_output_samples: bool,
                output_buf_size: u32,
                in_cb_size: u32,
                in_cb_align: u32,
                in_negotiated_stride: i32,
                chosen_prof: u32,
                accepted_fps: u32,
                qp_state: (u32, u32),
            }

            struct SelectedMftInstance {
                transform: IMFTransform,
                activate: Option<IMFActivate>,
                dxgi_manager:
                    Option<windows::Win32::Media::MediaFoundation::IMFDXGIDeviceManager>,
                d3d11_device: Option<windows::Win32::Graphics::Direct3D11::ID3D11Device>,
                is_async_mft: bool,
                is_sw_cpu_mft: bool,
                cpu_720p_cap: bool,
                even_w: u32,
                even_h: u32,
                adapter_name: String,
                mft_name: String,
                cfg: InitializedMftConfig,
            }

            let orig_even_w = (width & !1).max(16);
            let orig_even_h = (height & !1).max(16);
            let allow_original_sw = explicit_qp_bounds.is_some_and(|(qmin, _)| qmin <= 10);
            let (hw_nominal_mft_fps, hw_runtime_fps, hw_bps_clamped) =
                super::compute_win_mft_ceilings(false, fps, bitrate_bps);
            let (cpu_nominal_mft_fps, cpu_runtime_fps, cpu_bps_clamped) =
                super::compute_win_mft_ceilings_for_mode(true, allow_original_sw, fps, bitrate_bps);

            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, 0).map_err(|e| format!("MFStartup failed: {e}"))?;

                let init_mft = |mft: &IMFTransform,
                                is_async: bool,
                                is_sw_cpu: bool,
                                w_px: u32,
                                h_px: u32|
                 -> Result<InitializedMftConfig, String> {
                    let is_hw = !is_sw_cpu;
                    let nominal_mft_fps = if is_hw {
                        hw_nominal_mft_fps
                    } else {
                        cpu_nominal_mft_fps
                    };
                    let eff_bps = if is_hw {
                        hw_bps_clamped
                    } else {
                        cpu_bps_clamped
                    };
                    if let Ok(attrs) = mft.GetAttributes() {
                        if is_async {
                            let _ = attrs.SetUINT32(
                                &windows::Win32::Media::MediaFoundation::MF_TRANSFORM_ASYNC_UNLOCK,
                                1,
                            );
                        }
                        let _ = attrs.SetUINT32(
                            &windows::Win32::Media::MediaFoundation::MF_LOW_LATENCY,
                            1,
                        );
                    }
                    let codec_api: Option<ICodecAPI> = mft.cast().ok();
                    let mut qp_state = (0u32, 0u32);
                    if let Some(ref api) = codec_api {
                        Self::apply_low_latency_props(
                            api,
                            (w_px, h_px),
                            eff_bps,
                            is_hw,
                            H264_PROFILE_HIGH,
                            explicit_qp_bounds,
                            &mut qp_state,
                        );
                    }

                    let frame_size_packed = ((w_px as u64) << 32) | (h_px as u64);
                    let frame_rate_packed = (u64::from(nominal_mft_fps) << 32) | 1u64;

                    let out_type: IMFMediaType =
                        MFCreateMediaType().map_err(|e| format!("MFCreateMediaType out: {e}"))?;
                    out_type
                        .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                        .map_err(|e| e.to_string())?;
                    out_type
                        .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                        .map_err(|e| e.to_string())?;
                    out_type
                        .SetUINT32(&MF_MT_AVG_BITRATE, eff_bps)
                        .map_err(|e| e.to_string())?;
                    out_type
                        .SetUINT64(&MF_MT_FRAME_SIZE, frame_size_packed)
                        .map_err(|e| e.to_string())?;
                    out_type
                        .SetUINT64(&MF_MT_FRAME_RATE, frame_rate_packed)
                        .map_err(|e| e.to_string())?;
                    out_type
                        .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                        .map_err(|e| e.to_string())?;
                    let _ = out_type.SetUINT32(
                        &windows::Win32::Media::MediaFoundation::MF_LOW_LATENCY,
                        1,
                    );
                    Self::tag_bt709_studio_color(&out_type);
                    Self::tag_visible_display_aperture(&out_type, w_px, h_px);
                    // Cascade `MF_MT_FRAME_RATE` across deduplicated candidates so Windows 10/Server
                    // SKUs where `mfh264enc.dll` enforces Level 4.1 `MaxMBPS` (`1920x1080 @ 30fps`)
                    // gracefully accept `30fps` nominal media type while hardware MFTs prefer `60fps`!
                    let mut fps_candidates = [0u32; 3];
                    let mut fps_cand_len = 0usize;
                    let out_fps_order: [u32; 3] = if is_hw {
                        [nominal_mft_fps, 60u32, 30u32]
                    } else {
                        [nominal_mft_fps, 30u32, 15u32]
                    };
                    for &cand_fps in &out_fps_order {
                        if !fps_candidates[..fps_cand_len].contains(&cand_fps) {
                            fps_candidates[fps_cand_len] = cand_fps;
                            fps_cand_len += 1;
                        }
                    }
                    // Prefer High (`100`) -> Main (`77`) -> Baseline (`66`) on GPU MFTs for
                    // +40% ClearType text sharpness (`0` B-frames), while preferring Baseline (`CAVLC`)
                    // on CPU fallback (`!is_hw`) to avoid costly multi-core CPU CABAC overhead!
                    let mut out_type_ok = false;
                    let base_prof = eAVEncH264VProfile_Base.0 as u32;
                    let mut chosen_prof = base_prof;
                    let mut accepted_fps = nominal_mft_fps;
                    let is_original_sw = !is_hw && explicit_qp_bounds.is_some_and(|(qmin, _)| qmin <= 10);
                    let prof_order: [u32; 3] = if is_hw || is_original_sw {
                        [H264_PROFILE_HIGH, H264_PROFILE_MAIN, base_prof]
                    } else {
                        [base_prof, H264_PROFILE_MAIN, H264_PROFILE_HIGH]
                    };
                    'out_attempt: for strip_aperture in [false, true] {
                        if strip_aperture {
                            Self::strip_optional_layout_attrs(&out_type);
                        }
                        for &prof_idc in &prof_order {
                            let _ = out_type.SetUINT32(&MF_MT_MPEG2_PROFILE, prof_idc);
                            for &try_fps in &fps_candidates[..fps_cand_len] {
                                let try_rate_packed = (u64::from(try_fps) << 32) | 1u64;
                                let _ = out_type.SetUINT64(&MF_MT_FRAME_RATE, try_rate_packed);
                                if mft.SetOutputType(0, &out_type, 0).is_ok() {
                                    chosen_prof = prof_idc;
                                    accepted_fps = try_fps;
                                    out_type_ok = true;
                                    break 'out_attempt;
                                }
                            }
                        }
                    }
                    if !out_type_ok {
                        return Err(format!(
                            "MFT SetOutputType(H264 High/Main/Base {w_px}x{h_px}) failed"
                        ));
                    }

                    let mut in_fps_candidates = [0u32; 4];
                    let mut in_fps_len = 0usize;
                    let in_fps_order: [u32; 4] = if is_hw {
                        [accepted_fps, nominal_mft_fps, 60u32, 30u32]
                    } else {
                        [accepted_fps, nominal_mft_fps, 30u32, 15u32]
                    };
                    for &cand_fps in &in_fps_order {
                        if !in_fps_candidates[..in_fps_len].contains(&cand_fps) {
                            in_fps_candidates[in_fps_len] = cand_fps;
                            in_fps_len += 1;
                        }
                    }
                    let accepted_rate_packed = (u64::from(accepted_fps) << 32) | 1u64;

                    let in_type: IMFMediaType =
                        MFCreateMediaType().map_err(|e| format!("MFCreateMediaType in: {e}"))?;
                    in_type
                        .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                        .map_err(|e| e.to_string())?;
                    in_type
                        .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
                        .map_err(|e| e.to_string())?;
                    in_type
                        .SetUINT64(&MF_MT_FRAME_SIZE, frame_size_packed)
                        .map_err(|e| e.to_string())?;
                    in_type
                        .SetUINT64(&MF_MT_FRAME_RATE, accepted_rate_packed)
                        .map_err(|e| e.to_string())?;
                    in_type
                        .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                        .map_err(|e| e.to_string())?;
                    let _ = in_type.SetUINT32(
                        &windows::Win32::Media::MediaFoundation::MF_LOW_LATENCY,
                        1,
                    );
                    Self::tag_bt709_studio_color(&in_type);
                    Self::tag_visible_display_aperture(&in_type, w_px, h_px);
                    let _ = in_type.SetUINT32(&MF_MT_DEFAULT_STRIDE, w_px);
                    let mut last_in_err = None;
                    'in_attempt: for strip_optional in [false, true] {
                        if strip_optional {
                            Self::strip_optional_layout_attrs(&in_type);
                        }
                        for &try_in_fps in &in_fps_candidates[..in_fps_len] {
                            let _ = in_type.SetUINT64(
                                &MF_MT_FRAME_RATE,
                                (u64::from(try_in_fps) << 32) | 1u64,
                            );
                            match mft.SetInputType(0, &in_type, 0) {
                                Ok(()) => {
                                    last_in_err = None;
                                    break 'in_attempt;
                                }
                                Err(e) => {
                                    last_in_err = Some(e);
                                }
                            }
                        }
                    }
                    if let Some(e) = last_in_err {
                        return Err(format!("MFT SetInputType(NV12 {w_px}x{h_px}) failed: {e}"));
                    }

                    // Re-apply low-latency / 0-B-frame properties AFTER SetOutputType/SetInputType
                    // because NVENC / AMD AMF / Intel QSV MFTs reset session config on SetOutputType!
                    if let Some(ref api) = codec_api {
                        Self::apply_low_latency_props(
                            api,
                            (w_px, h_px),
                            eff_bps,
                            is_hw,
                            chosen_prof,
                            explicit_qp_bounds,
                            &mut qp_state,
                        );
                    }

                    let mut in_info = MFT_INPUT_STREAM_INFO::default();
                    let _ = mft.GetInputStreamInfo(0, &mut in_info);
                    let in_negotiated_stride = mft
                        .GetInputCurrentType(0)
                        .ok()
                        .and_then(|mt| mt.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok())
                        .map(|u| u as i32)
                        .unwrap_or(w_px as i32);

                    let out_info = mft
                        .GetOutputStreamInfo(0)
                        .map_err(|e| format!("GetOutputStreamInfo failed: {e}"))?;
                    let provides_flags = (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32)
                        | (MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32);
                    let provides_output_samples = is_async || (out_info.dwFlags & provides_flags) != 0;
                    let out_buf_floor =
                        ((w_px as usize).saturating_mul(h_px as usize)).clamp(1024 * 1024, 8 * 1024 * 1024) as u32;
                    let output_buf_size = out_info.cbSize.max(out_buf_floor);

                    let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
                    let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);
                    Ok(InitializedMftConfig {
                        codec_api,
                        provides_output_samples,
                        output_buf_size,
                        in_cb_size: in_info.cbSize,
                        in_cb_align: in_info.cbAlignment,
                        in_negotiated_stride,
                        chosen_prof,
                        accepted_fps,
                        qp_state,
                    })
                };

                let shutdown_candidate_inst = |mut inst: SelectedMftInstance| {
                    let _ = inst.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
                    let _ = inst
                        .transform
                        .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
                    let _ = inst
                        .transform
                        .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
                    if inst.dxgi_manager.take().is_some() {
                        let _ = inst.transform.ProcessMessage(
                            windows::Win32::Media::MediaFoundation::MFT_MESSAGE_SET_D3D_MANAGER,
                            0,
                        );
                    }
                    drop(inst.d3d11_device.take());
                    if let Ok(sh) = inst.transform.cast::<IMFShutdown>() {
                        let _ = sh.Shutdown();
                    }
                    if let Some(act) = inst.activate.take() {
                        let _ = act.ShutdownObject();
                    }
                };

                // Try hardware/sync MFT candidates in display-attached + modern-capability order
                // before falling back to `CLSID_CMS_H264_ENCODER_MFT` (`<=1080p`, with `720p` safety fallback).
                // If an older secondary hardware MFT (e.g. GCN 1.0 `Radeon 520` VCE 1.0 capped at Level 4.1
                // `1080p@30fps`) downgrades `accepted_fps` below the requested `60fps` while another GPU MFT
                // (e.g. `Intel UHD Graphics 630` QuickSync) is available, keep probing for a full-FPS GPU MFT!
                let mut selected: Option<SelectedMftInstance> = None;
                let mut fallback_capped_hw: Option<SelectedMftInstance> = None;
                let desired_hw_fps = hw_nominal_mft_fps.min(60);

                if prefer_hw_mft {
                    match Self::enum_hw_or_sync_h264_mfts() {
                        Ok(candidates) => {
                            let cand_count = candidates.len();
                            for (idx, cand) in candidates.into_iter().enumerate() {
                                let MftCandidateEntry {
                                    activate: act,
                                    transform: mft,
                                    is_async,
                                    is_sw_cpu,
                                    adapter_luid,
                                    has_display_output,
                                    vendor_id,
                                    adapter_name,
                                    mft_name,
                                } = cand;
                                if selected.is_some() || (is_sw_cpu && fallback_capped_hw.is_some()) {
                                    if let Ok(sh) = mft.cast::<IMFShutdown>() {
                                        let _ = sh.Shutdown();
                                    }
                                    let _ = act.ShutdownObject();
                                    continue;
                                }
                                kuku_proto::record_diag_verbose(
                                    "video.encoder",
                                    &format!(
                                        "probing MFT candidate {idx}/{cand_count} name=\"{mft_name}\" adapter=\"{adapter_name}\" vendor=0x{vendor_id:04x} display_out={has_display_output} async={is_async} sw_cpu={is_sw_cpu}"
                                    ),
                                );
                                let (mut cw, mut ch) = if !is_sw_cpu {
                                    (orig_even_w, orig_even_h)
                                } else {
                                    Self::clamp_cpu_mft_dims_for_mode(
                                        orig_even_w,
                                        orig_even_h,
                                        allow_original_sw,
                                    )
                                };
                                let mut cand_cpu_720p_cap = false;
                                let mut bound_dxgi: Option<(
                                    windows::Win32::Media::MediaFoundation::IMFDXGIDeviceManager,
                                    windows::Win32::Graphics::Direct3D11::ID3D11Device,
                                )> = None;
                                let init_res = match init_mft(&mft, is_async, is_sw_cpu, cw, ch) {
                                    Ok(cfg) => Ok(cfg),
                                    Err(first_err) if is_async => {
                                        // Dual-GPU Optimus / AMD Advantage / VDD laptops often require an
                                        // `IMFDXGIDeviceManager` bound to the MFT's target `IDXGIAdapter`
                                        // (`MFT_ENUM_ADAPTER_LUID`) before `SetOutputType` succeeds.
                                        if let Some((mgr, dev)) =
                                            Self::try_bind_mft_dxgi_manager_with_luid(
                                                &act,
                                                &mft,
                                                adapter_luid,
                                            )
                                        {
                                            bound_dxgi = Some((mgr, dev));
                                            init_mft(&mft, is_async, is_sw_cpu, cw, ch)
                                        } else {
                                            Err(first_err)
                                        }
                                    }
                                    Err(first_err) if is_sw_cpu && (cw > 1280 || ch > 720) => {
                                        let mut retry_res = Err(first_err);
                                        if allow_original_sw && (cw > 1920 || ch > 1080) {
                                            let (cw1080, ch1080) =
                                                Self::clamp_cpu_mft_dims(orig_even_w, orig_even_h);
                                            if (cw1080, ch1080) != (cw, ch) {
                                                match init_mft(&mft, false, true, cw1080, ch1080) {
                                                    Ok(cfg) => {
                                                        cw = cw1080;
                                                        ch = ch1080;
                                                        retry_res = Ok(cfg);
                                                    }
                                                    Err(e1080) => retry_res = Err(e1080),
                                                }
                                            }
                                        }
                                        if retry_res.is_err() {
                                            let (cw720, ch720) = Self::clamp_cpu_mft_720p_dims(
                                                orig_even_w,
                                                orig_even_h,
                                            );
                                            if (cw720, ch720) != (cw, ch) {
                                                match init_mft(&mft, false, true, cw720, ch720) {
                                                    Ok(cfg) => {
                                                        cw = cw720;
                                                        ch = ch720;
                                                        cand_cpu_720p_cap = true;
                                                        retry_res = Ok(cfg);
                                                    }
                                                    Err(e720) => retry_res = Err(e720),
                                                }
                                            }
                                        }
                                        retry_res
                                    }
                                    Err(e) => Err(e),
                                };
                                match init_res {
                                    Ok(cfg) => {
                                        let (dxgi_manager, d3d11_device) = match bound_dxgi {
                                            Some((m, d)) => (Some(m), Some(d)),
                                            None => (None, None),
                                        };
                                        let inst = SelectedMftInstance {
                                            transform: mft,
                                            activate: Some(act),
                                            dxgi_manager,
                                            d3d11_device,
                                            is_async_mft: is_async,
                                            is_sw_cpu_mft: is_sw_cpu,
                                            cpu_720p_cap: cand_cpu_720p_cap,
                                            even_w: cw,
                                            even_h: ch,
                                            adapter_name,
                                            mft_name,
                                            cfg,
                                        };
                                        if !is_sw_cpu
                                            && desired_hw_fps > 30
                                            && inst.cfg.accepted_fps < desired_hw_fps
                                        {
                                            kuku_proto::record_diag_verbose(
                                                "video.encoder",
                                                &format!(
                                                    "stashing FPS-capped hardware MFT \"{}\" ({}) at {}fps < {}fps while probing remaining adapters",
                                                    inst.mft_name,
                                                    inst.adapter_name,
                                                    inst.cfg.accepted_fps,
                                                    desired_hw_fps
                                                ),
                                            );
                                            if fallback_capped_hw
                                                .as_ref()
                                                .is_none_or(|prev| {
                                                    inst.cfg.accepted_fps > prev.cfg.accepted_fps
                                                })
                                            {
                                                if let Some(old) = fallback_capped_hw.replace(inst) {
                                                    shutdown_candidate_inst(old);
                                                }
                                            } else {
                                                shutdown_candidate_inst(inst);
                                            }
                                        } else {
                                            if let Some(old) = fallback_capped_hw.take() {
                                                shutdown_candidate_inst(old);
                                            }
                                            selected = Some(inst);
                                        }
                                    }
                                    Err(err) => {
                                        record_mft_warn_once(&format!(
                                            "windows MFT candidate {idx}/{cand_count} (name=\"{mft_name}\" adapter=\"{adapter_name}\" async={is_async} sw_cpu={is_sw_cpu} {cw}x{ch}) init failed: {err}"
                                        ));
                                        if bound_dxgi.take().is_some() {
                                            let _ = mft.ProcessMessage(
                                                windows::Win32::Media::MediaFoundation::MFT_MESSAGE_SET_D3D_MANAGER,
                                                0,
                                            );
                                        }
                                        if let Ok(sh) = mft.cast::<IMFShutdown>() {
                                            let _ = sh.Shutdown();
                                        }
                                        let _ = act.ShutdownObject();
                                    }
                                }
                            }
                            if selected.is_none() {
                                selected = fallback_capped_hw.take();
                            }
                            if selected.is_none() {
                                record_mft_warn_once(&format!(
                                    "windows MFT all {cand_count} hw/sync candidates failed for {orig_even_w}x{orig_even_h}; falling back to CPU MFT"
                                ));
                            }
                        }
                        Err(e) => {
                            record_mft_warn_once(&format!(
                                "windows MFT enum_hw_or_sync_h264_mfts failed ({orig_even_w}x{orig_even_h}): {e}; falling back to CPU MFT"
                            ));
                        }
                    }
                }

                let SelectedMftInstance {
                    transform,
                    activate,
                    dxgi_manager,
                    d3d11_device,
                    is_async_mft,
                    is_sw_cpu_mft,
                    cpu_720p_cap,
                    even_w,
                    even_h,
                    adapter_name,
                    mft_name,
                    cfg:
                        InitializedMftConfig {
                            codec_api,
                            provides_output_samples,
                            output_buf_size,
                            in_cb_size,
                            in_cb_align,
                            in_negotiated_stride,
                            chosen_prof,
                            accepted_fps,
                            qp_state: applied_qp_bounds,
                        },
                } = if let Some(ok_inst) = selected {
                    ok_inst
                } else {
                    let create_cpu_mft = || -> Result<IMFTransform, String> {
                        CoCreateInstance(&CLSID_CMS_H264_ENCODER_MFT, None, CLSCTX_INPROC_SERVER)
                            .map_err(|e| format!("CoCreateInstance fallback H264 MFT failed: {e}"))
                    };
                    let mut cpu_mft = create_cpu_mft()?;
                    let (mut cw, mut ch) = Self::clamp_cpu_mft_dims_for_mode(
                        orig_even_w,
                        orig_even_h,
                        allow_original_sw,
                    );
                    let mut fallback_cpu_720p_cap = false;
                    let cfg = match init_mft(&cpu_mft, false, true, cw, ch) {
                        Ok(cfg) => cfg,
                        Err(first_err) if cw > 1280 || ch > 720 => {
                            let mut retry_res = Err(first_err);
                            if allow_original_sw && (cw > 1920 || ch > 1080) {
                                let (cw1080, ch1080) =
                                    Self::clamp_cpu_mft_dims(orig_even_w, orig_even_h);
                                if (cw1080, ch1080) != (cw, ch) {
                                    if let Ok(sh) = cpu_mft.cast::<IMFShutdown>() {
                                        let _ = sh.Shutdown();
                                    }
                                    cpu_mft = create_cpu_mft()?;
                                    cw = cw1080;
                                    ch = ch1080;
                                    retry_res = init_mft(&cpu_mft, false, true, cw, ch);
                                }
                            }
                            if retry_res.is_err() {
                                let (cw720, ch720) =
                                    Self::clamp_cpu_mft_720p_dims(orig_even_w, orig_even_h);
                                if (cw720, ch720) != (cw, ch) {
                                    if let Ok(sh) = cpu_mft.cast::<IMFShutdown>() {
                                        let _ = sh.Shutdown();
                                    }
                                    cpu_mft = create_cpu_mft()?;
                                    cw = cw720;
                                    ch = ch720;
                                    fallback_cpu_720p_cap = true;
                                    retry_res = init_mft(&cpu_mft, false, true, cw, ch);
                                }
                            }
                            retry_res?
                        }
                        Err(e) => return Err(e),
                    };
                    SelectedMftInstance {
                        transform: cpu_mft,
                        activate: None,
                        dxgi_manager: None,
                        d3d11_device: None,
                        is_async_mft: false,
                        is_sw_cpu_mft: true,
                        cpu_720p_cap: fallback_cpu_720p_cap,
                        even_w: cw,
                        even_h: ch,
                        adapter_name: "CPU".into(),
                        mft_name: "Microsoft H264 Encoder MFT".into(),
                        cfg,
                    }
                };

                let eff_bps_clamped = if !is_sw_cpu_mft {
                    hw_bps_clamped
                } else {
                    cpu_bps_clamped
                };

                let async_event_rx = if is_async_mft {
                    transform
                        .cast::<windows::Win32::Media::MediaFoundation::IMFMediaEventGenerator>()
                        .ok()
                        .and_then(|eg| {
                            let (ev_tx, ev_rx) = std::sync::mpsc::channel::<u32>();
                            let send_eg = SendEventGen(eg);
                            std::thread::Builder::new()
                                .name("kuku-mft-ev".into())
                                .spawn(move || {
                                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                                    let eg_holder = send_eg;
                                    let block_flags = windows::Win32::Media::MediaFoundation::MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0);
                                    while let Ok(ev) = eg_holder.0.GetEvent(block_flags) {
                                        let et = ev.GetType().unwrap_or(0);
                                        if ev_tx.send(et).is_err() {
                                            break;
                                        }
                                    }
                                })
                                .ok()
                                .map(|_| ev_rx)
                        })
                } else {
                    None
                };

                let nv12_bytes = ((even_w as usize) * (even_h as usize) * 3 / 2) as u32;
                let input_alloc_bytes = nv12_bytes.max(in_cb_size);
                let y_plane_bytes = (even_w as usize) * (even_h as usize);
                let align_mask = in_cb_align.max(64).next_power_of_two().saturating_sub(1);
                let mut used_2d_buffer = false;
                let mut initial_buf_pitch = in_negotiated_stride.max(even_w as i32);

                unsafe fn try_mf_create_2d_media_buffer(
                    width: u32,
                    height: u32,
                    fourcc: u32,
                    bottom_up: bool,
                ) -> windows::core::Result<IMFMediaBuffer> {
                    use windows::core::{HRESULT, Interface as _};
                    #[link(name = "kernel32")]
                    unsafe extern "system" {
                        fn GetModuleHandleW(lpModuleName: *const u16) -> *mut core::ffi::c_void;
                        fn LoadLibraryW(lpLibFileName: *const u16) -> *mut core::ffi::c_void;
                        fn GetProcAddress(
                            hModule: *mut core::ffi::c_void,
                            lpProcName: *const i8,
                        ) -> *const core::ffi::c_void;
                    }
                    type FnCreate2D = unsafe extern "system" fn(
                        u32,
                        u32,
                        u32,
                        i32,
                        *mut *mut core::ffi::c_void,
                    ) -> HRESULT;
                    let mfplat_w = windows::core::w!("mfplat.dll");
                    let mut hmod = unsafe { GetModuleHandleW(mfplat_w.as_ptr()) };
                    if hmod.is_null() {
                        hmod = unsafe { LoadLibraryW(mfplat_w.as_ptr()) };
                    }
                    if hmod.is_null() {
                        return Err(windows::core::Error::from_hresult(HRESULT(-2147467263_i32)));
                    }
                    let proc = unsafe { GetProcAddress(hmod, c"MFCreate2DMediaBuffer".as_ptr()) };
                    if proc.is_null() {
                        return Err(windows::core::Error::from_hresult(HRESULT(-2147467263_i32)));
                    }
                    let create_fn: FnCreate2D = unsafe { std::mem::transmute(proc) };
                    let mut raw_ptr: *mut core::ffi::c_void = ptr::null_mut();
                    let hr = unsafe {
                        create_fn(width, height, fourcc, i32::from(bottom_up), &mut raw_ptr)
                    };
                    hr.ok()?;
                    if raw_ptr.is_null() {
                        return Err(windows::core::Error::from_hresult(HRESULT(-2147467261_i32)));
                    }
                    Ok(unsafe { IMFMediaBuffer::from_raw(raw_ptr) })
                }

                let make_in_pair = |record_layout: &mut Option<(bool, i32)>| -> Result<(IMFSample, IMFMediaBuffer), String> {
                    let b = match try_mf_create_2d_media_buffer(
                        even_w,
                        even_h,
                        MFVideoFormat_NV12.data1,
                        false,
                    ) {
                        Ok(buf2d_media) => {
                            let mut locked_pitch = even_w as i32;
                            if let Ok(b2d) = buf2d_media.cast::<IMF2DBuffer>() {
                                let mut scan0: *mut u8 = ptr::null_mut();
                                let mut lp: i32 = 0;
                                if b2d.Lock2D(&mut scan0, &mut lp).is_ok() {
                                    if !scan0.is_null() && lp >= even_w as i32 {
                                        locked_pitch = lp;
                                        let stride = lp as usize;
                                        let total_rows = (even_h as usize) + (even_h as usize) / 2;
                                        let span =
                                            total_rows.saturating_sub(1) * stride + (even_w as usize);
                                        let slice = std::slice::from_raw_parts_mut(scan0, span);
                                        super::prefill_nv12_buffer_neutral(
                                            slice,
                                            stride * (even_h as usize),
                                        );
                                    }
                                    let _ = b2d.Unlock2D();
                                }
                            }
                            if record_layout.is_none() {
                                *record_layout = Some((true, locked_pitch));
                            }
                            buf2d_media
                        }
                        Err(_) => {
                            let b1d = MFCreateAlignedMemoryBuffer(input_alloc_bytes, align_mask)
                                .or_else(|_| MFCreateMemoryBuffer(input_alloc_bytes))
                                .map_err(|e| format!("MFCreateMemoryBuffer pool: {e}"))?;
                            let mut p_raw: *mut u8 = ptr::null_mut();
                            let mut max_l: u32 = 0;
                            if b1d.Lock(&mut p_raw, Some(&mut max_l), None).is_ok() {
                                if !p_raw.is_null() && max_l > 0 {
                                    let slice =
                                        std::slice::from_raw_parts_mut(p_raw, max_l as usize);
                                    super::prefill_nv12_buffer_neutral(slice, y_plane_bytes);
                                }
                                let _ = b1d.Unlock();
                            }
                            if record_layout.is_none() {
                                *record_layout = Some((false, even_w as i32));
                            }
                            b1d
                        }
                    };
                    let s = MFCreateSample().map_err(|e| format!("MFCreateSample pool: {e}"))?;
                    s.AddBuffer(&b).map_err(|e| e.to_string())?;
                    Ok((s, b))
                };
                let mut layout_probe: Option<(bool, i32)> = None;
                let mut input_ring = Vec::with_capacity(WIN_MFT_INPUT_RING_LEN);
                for _ in 0..WIN_MFT_INPUT_RING_LEN {
                    input_ring.push(make_in_pair(&mut layout_probe)?);
                }
                if let Some((is_2d, pitch_px)) = layout_probe {
                    used_2d_buffer = is_2d;
                    initial_buf_pitch = pitch_px;
                }
                let reusable_out_sample = if provides_output_samples {
                    None
                } else {
                    let s = MFCreateSample().map_err(|e| e.to_string())?;
                    let b = MFCreateMemoryBuffer(output_buf_size).map_err(|e| e.to_string())?;
                    s.AddBuffer(&b).map_err(|e| e.to_string())?;
                    Some(s)
                };

                static LAST_LOGGED_WIN_ENC_SIG: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(0);
                let enc_sig = (1u64 << 63)
                    | (u64::from(used_2d_buffer) << 50)
                    | (u64::from(is_async_mft) << 49)
                    | (u64::from(is_sw_cpu_mft) << 48)
                    | (u64::from(chosen_prof & 0xFFFF) << 32)
                    | (u64::from(even_h & 0xFFFF) << 16)
                    | u64::from(even_w & 0xFFFF);
                if LAST_LOGGED_WIN_ENC_SIG.swap(enc_sig, std::sync::atomic::Ordering::Relaxed)
                    != enc_sig
                {
                    kuku_proto::record_diag(
                        kuku_proto::DiagLevel::Info,
                        "video.encoder",
                        &format!(
                            "windows MFT ready name=\"{mft_name}\" adapter=\"{adapter_name}\" hw_async={is_async_mft} sw_cpu={is_sw_cpu_mft} prof={chosen_prof} {even_w}x{even_h}@{accepted_fps}fps bps={eff_bps_clamped} in_buf={} pitch={initial_buf_pitch} cb_size={in_cb_size} align={in_cb_align}",
                            if used_2d_buffer { "2d" } else { "1d" }
                        ),
                    );
                }

                let mut cached_sps = Vec::new();
                let mut cached_pps = Vec::new();
                if let Ok(cur_out) = transform.GetOutputCurrentType(0) {
                    Self::cache_sequence_header_from_media_type(
                        &cur_out,
                        &mut cached_sps,
                        &mut cached_pps,
                    );
                }

                Ok(Self {
                    transform,
                    activate,
                    codec_api,
                    dxgi_manager,
                    _d3d11_device: d3d11_device,
                    async_event_rx,
                    is_async_mft,
                    is_sw_cpu_mft,
                    hw_cooldown_fallback: is_sw_cpu_mft
                        && !prefer_hw_mft
                        && crate::net_profile::active_network_profile().win_prefer_hw_mft,
                    cpu_720p_cap,
                    initialized_original_sw: is_sw_cpu_mft && allow_original_sw,
                    pending_sw_original_reinit: false,
                    is_shut_down: false,
                    provides_output_samples,
                    input_ring,
                    ring_write_cursor: 0,
                    input_alloc_bytes,
                    strided_nv12_scratch: Vec::new(),
                    reusable_out_sample,
                    cached_sps,
                    cached_pps,
                    pending_outputs: std::collections::VecDeque::with_capacity(8),
                    staging_incomplete_au: None,
                    last_output_pts_100ns: None,
                    saw_multi_slice_au: false,
                    need_input_credits: 0,
                    async_empty_streak: 0,
                    sync_empty_streak: 0,
                    has_emitted_any_frame: false,
                    pending_force_idr: true,
                    awaiting_forced_kf_output: true,
                    forced_kf_latched: false,
                    applied_qp_bounds,
                    explicit_qp_bounds,
                    width: even_w,
                    height: even_h,
                    fps: if !is_sw_cpu_mft {
                        hw_runtime_fps
                    } else {
                        cpu_runtime_fps
                    },
                    bitrate_bps: eff_bps_clamped,
                    frame_index: 0,
                    next_pts_100ns: 0,
                    last_encode_at: None,
                })
            }
        }

        unsafe fn try_bind_mft_dxgi_manager_with_luid(
            act: &IMFActivate,
            mft: &IMFTransform,
            known_luid: Option<u64>,
        ) -> Option<(
            windows::Win32::Media::MediaFoundation::IMFDXGIDeviceManager,
            windows::Win32::Graphics::Direct3D11::ID3D11Device,
        )> {
            use windows::Win32::Foundation::HMODULE;
            use windows::Win32::Graphics::Direct3D::{
                D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN,
            };
            use windows::Win32::Graphics::Direct3D11::{
                D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, ID3D11Device,
                ID3D11Multithread,
            };
            use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory1};
            use windows::Win32::Media::MediaFoundation::{
                MFCreateDXGIDeviceManager, MFT_ENUM_ADAPTER_LUID, MFT_MESSAGE_SET_D3D_MANAGER,
            };

            unsafe {
                let target_luid = known_luid.or_else(|| act.GetUINT64(&MFT_ENUM_ADAPTER_LUID).ok());
                let mut matched_adapter: Option<IDXGIAdapter> = None;
                if let (Some(luid_u64), Ok(factory)) = (target_luid, CreateDXGIFactory1::<IDXGIFactory1>()) {
                    let low = (luid_u64 & 0xFFFF_FFFF) as u32;
                    let high = (luid_u64 >> 32) as i32;
                    let mut idx = 0u32;
                    while let Ok(ad1) = factory.EnumAdapters1(idx) {
                        idx += 1;
                        if let Ok(desc) = ad1.GetDesc1()
                            && desc.AdapterLuid.LowPart == low
                            && desc.AdapterLuid.HighPart == high
                        {
                            matched_adapter = ad1.cast::<IDXGIAdapter>().ok();
                            break;
                        }
                    }
                }
                let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
                let mut dev_opt: Option<ID3D11Device> = None;
                let driver_type = if matched_adapter.is_some() {
                    D3D_DRIVER_TYPE_UNKNOWN
                } else {
                    D3D_DRIVER_TYPE_HARDWARE
                };
                if D3D11CreateDevice(
                    matched_adapter.as_ref(),
                    driver_type,
                    HMODULE::default(),
                    flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut dev_opt),
                    None,
                    None,
                )
                .is_err()
                {
                    return None;
                }
                let dev = dev_opt?;
                if let Ok(mt) = dev.cast::<ID3D11Multithread>() {
                    let _ = mt.SetMultithreadProtected(true);
                }
                let mut reset_token: u32 = 0;
                let mut mgr_opt: Option<
                    windows::Win32::Media::MediaFoundation::IMFDXGIDeviceManager,
                > = None;
                MFCreateDXGIDeviceManager(&mut reset_token, &mut mgr_opt).ok()?;
                let mgr = mgr_opt?;
                mgr.ResetDevice(&dev, reset_token).ok()?;
                let mgr_unk: windows::core::IUnknown = mgr.cast().ok()?;
                mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, mgr_unk.as_raw() as usize)
                    .ok()?;
                Some((mgr, dev))
            }
        }

        unsafe fn read_activate_friendly_name(act: &IMFActivate) -> String {
            let mut pwstr = PWSTR::null();
            let mut cch: u32 = 0;
            unsafe {
                if act
                    .GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut pwstr, &mut cch)
                    .is_ok()
                    && !pwstr.is_null()
                {
                    let slice = std::slice::from_raw_parts(pwstr.0, cch as usize);
                    let s = String::from_utf16_lossy(slice).trim().to_owned();
                    CoTaskMemFree(Some(pwstr.0.cast_const().cast()));
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
            "Unknown MFT".into()
        }

        unsafe fn enum_hw_or_sync_h264_mfts() -> Result<Vec<MftCandidateEntry>, String> {
            use windows::Win32::Graphics::Dxgi::{
                CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
            };
            use windows::Win32::Media::MediaFoundation::{
                IMFAttributes, MFCreateAttributes, MFT_ENUM_ADAPTER_LUID, MFT_ENUM_FLAG,
                MFT_ENUM_FLAG_ASYNCMFT, MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER,
                MF_TRANSFORM_ASYNC,
            };
            unsafe fn try_mft_enum2(
                category: windows::core::GUID,
                flags: MFT_ENUM_FLAG,
                output_type: *const MFT_REGISTER_TYPE_INFO,
                attributes: &IMFAttributes,
                activates_out: *mut *mut Option<IMFActivate>,
                count_out: *mut u32,
            ) -> bool {
                use windows::core::{GUID, HRESULT, Interface as _};
                #[link(name = "kernel32")]
                unsafe extern "system" {
                    fn GetModuleHandleW(lpModuleName: *const u16) -> *mut core::ffi::c_void;
                    fn GetProcAddress(
                        hModule: *mut core::ffi::c_void,
                        lpProcName: *const i8,
                    ) -> *const core::ffi::c_void;
                }
                type FnMftEnum2 = unsafe extern "system" fn(
                    GUID,
                    u32,
                    *const MFT_REGISTER_TYPE_INFO,
                    *const MFT_REGISTER_TYPE_INFO,
                    *mut core::ffi::c_void,
                    *mut *mut *mut core::ffi::c_void,
                    *mut u32,
                ) -> HRESULT;
                let hmod = unsafe { GetModuleHandleW(windows::core::w!("mfplat.dll").as_ptr()) };
                if hmod.is_null() {
                    return false;
                }
                let proc = unsafe { GetProcAddress(hmod, c"MFTEnum2".as_ptr()) };
                if proc.is_null() {
                    return false;
                }
                let enum2_fn: FnMftEnum2 = unsafe { std::mem::transmute(proc) };
                unsafe {
                    enum2_fn(
                        category,
                        flags.0 as u32,
                        ptr::null(),
                        output_type,
                        attributes.as_raw(),
                        activates_out.cast(),
                        count_out,
                    )
                    .is_ok()
                }
            }
            let out_reg = MFT_REGISTER_TYPE_INFO {
                guidMajorType: MFMediaType_Video,
                guidSubtype: MFVideoFormat_H264,
            };
            unsafe {
                let flags = MFT_ENUM_FLAG(
                    MFT_ENUM_FLAG_HARDWARE.0
                        | MFT_ENUM_FLAG_ASYNCMFT.0
                        | MFT_ENUM_FLAG_SYNCMFT.0
                        | MFT_ENUM_FLAG_SORTANDFILTER.0,
                );
                let mut adapter_meta: Vec<(u64, bool, u32, String)> = Vec::new();
                if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
                    let mut ad_idx = 0u32;
                    while let Ok(ad1) = factory.EnumAdapters1(ad_idx) {
                        ad_idx += 1;
                        let Ok(desc) = ad1.GetDesc1() else {
                            continue;
                        };
                        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                            continue;
                        }
                        let luid_u64 = ((desc.AdapterLuid.HighPart as u32 as u64) << 32)
                            | u64::from(desc.AdapterLuid.LowPart);
                        let has_display_output = ad1.EnumOutputs(0).is_ok();
                        let end_pos = desc
                            .Description
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(desc.Description.len());
                        let ad_name =
                            String::from_utf16_lossy(&desc.Description[..end_pos]).trim().to_owned();
                        adapter_meta.push((luid_u64, has_display_output, desc.VendorId, ad_name));
                    }
                }

                let mut candidates: Vec<MftCandidateEntry> = Vec::new();
                let mut seen: Vec<(Option<GUID>, Option<u64>)> = Vec::new();
                let mut collect_activates = |activates_ptr: *mut Option<IMFActivate>,
                                             count: u32,
                                             adapter_luid: Option<u64>| {
                    if activates_ptr.is_null() || count == 0 {
                        if !activates_ptr.is_null() {
                            CoTaskMemFree(Some(activates_ptr.cast_const().cast()));
                        }
                        return;
                    }
                    let slice = std::slice::from_raw_parts_mut(activates_ptr, count as usize);
                    for item in slice.iter_mut() {
                        if let Some(act) = item.take() {
                            let clsid = act.GetGUID(&MFT_TRANSFORM_CLSID_Attribute).ok();
                            let eff_luid = act.GetUINT64(&MFT_ENUM_ADAPTER_LUID).ok().or(adapter_luid);
                            if seen.contains(&(clsid, eff_luid)) {
                                let _ = act.ShutdownObject();
                                continue;
                            }
                            seen.push((clsid, eff_luid));
                            let mft_name = Self::read_activate_friendly_name(&act);
                            let (has_display_output, vendor_id, adapter_name) = eff_luid
                                .and_then(|l| {
                                    adapter_meta
                                        .iter()
                                        .find(|(al, _, _, _)| *al == l)
                                        .map(|(_, disp, vid, name)| (*disp, *vid, name.clone()))
                                })
                                .unwrap_or_else(|| (false, 0, "Global".to_owned()));
                            match act.ActivateObject::<IMFTransform>() {
                                Ok(mft) => {
                                    let is_async = mft
                                        .GetAttributes()
                                        .ok()
                                        .and_then(|a| a.GetUINT32(&MF_TRANSFORM_ASYNC).ok())
                                        .unwrap_or(0)
                                        != 0;
                                    let is_sw_cpu =
                                        !is_async && clsid == Some(CLSID_CMS_H264_ENCODER_MFT);
                                    candidates.push(MftCandidateEntry {
                                        activate: act,
                                        transform: mft,
                                        is_async,
                                        is_sw_cpu,
                                        adapter_luid: eff_luid,
                                        has_display_output,
                                        vendor_id,
                                        adapter_name,
                                        mft_name,
                                    });
                                }
                                Err(err) => {
                                    record_mft_warn_once(&format!(
                                        "windows MFT ActivateObject failed (name=\"{mft_name}\" adapter=\"{adapter_name}\" clsid={clsid:?} luid={eff_luid:?}): {err}"
                                    ));
                                    let _ = act.ShutdownObject();
                                }
                            }
                        }
                    }
                    CoTaskMemFree(Some(activates_ptr.cast_const().cast()));
                };

                // 1. Adapter-scoped `MFTEnum2` pass across all hardware DXGI adapters so an
                //    `E_UNEXPECTED` (`0x8000FFFF`) `ActivateObject` failure on one GPU/VDD adapter
                //    never prevents Intel QSV / AMD AMF / secondary NVENC MFTs from activating.
                for &(luid_u64, _, _, _) in &adapter_meta {
                    let mut attrs_opt: Option<IMFAttributes> = None;
                    if MFCreateAttributes(&mut attrs_opt, 1).is_ok()
                        && let Some(attrs) = attrs_opt
                        && attrs.SetUINT64(&MFT_ENUM_ADAPTER_LUID, luid_u64).is_ok()
                    {
                        let mut ptr2: *mut Option<IMFActivate> = ptr::null_mut();
                        let mut cnt2: u32 = 0;
                        if try_mft_enum2(
                            MFT_CATEGORY_VIDEO_ENCODER,
                            flags,
                            &out_reg as *const MFT_REGISTER_TYPE_INFO,
                            &attrs,
                            &mut ptr2,
                            &mut cnt2,
                        ) {
                            collect_activates(ptr2, cnt2, Some(luid_u64));
                        }
                    }
                }

                // 2. Global `MFTEnumEx` pass for any remaining non-adapter-scoped hardware/sync MFTs.
                let mut activates_ptr: *mut Option<IMFActivate> = ptr::null_mut();
                let mut count: u32 = 0;
                let enum_ex_res = MFTEnumEx(
                    MFT_CATEGORY_VIDEO_ENCODER,
                    flags,
                    None,
                    Some(&out_reg as *const MFT_REGISTER_TYPE_INFO),
                    &mut activates_ptr,
                    &mut count,
                );
                if let Err(e) = enum_ex_res {
                    if candidates.is_empty() {
                        return Err(format!("MFTEnumEx H264 failed: {}", e));
                    }
                } else {
                    collect_activates(activates_ptr, count, None);
                }

                // Prioritize:
                // 1) Async hardware MFTs -> Sync hardware MFTs -> Software CPU fallback
                // 2) Display-attached GPUs (`has_display_output == true`, e.g. `Intel UHD 630`
                //    driving `display-0`) ahead of headless secondary OEM cards (e.g. `Radeon 520`)
                // 3) Modern NVENC (`0x10DE`) / Intel QuickSync (`0x8086`) / AMD (`0x1002`)
                candidates.sort_by_key(|c| {
                    let tier = if c.is_sw_cpu {
                        2u8
                    } else if c.is_async {
                        0u8
                    } else {
                        1u8
                    };
                    let display_rank = u8::from(!c.has_display_output);
                    let vendor_rank = match c.vendor_id {
                        0x10DE => 0u8,
                        0x8086 => 1u8,
                        0x1002 => 2u8,
                        _ => 3u8,
                    };
                    (tier, display_rank, vendor_rank)
                });
                if candidates.is_empty() {
                    Err("ActivateObject::<IMFTransform> failed for all enumerated MFTs".into())
                } else {
                    Ok(candidates)
                }
            }
        }

        pub fn dimensions(&self) -> (u32, u32) {
            (self.width, self.height)
        }

        pub fn bitrate_bps(&self) -> u32 {
            self.bitrate_bps
        }

        pub const fn supports_hevc() -> bool {
            false
        }

        pub fn is_hevc(&self) -> bool {
            false
        }

        pub fn is_hardware_accelerated(&self) -> bool {
            !self.is_sw_cpu_mft
        }

        pub fn set_bitrate(&mut self, bitrate_bps: u32) {
            let allow_original_sw =
                self.explicit_qp_bounds.is_some_and(|(qmin, _)| qmin <= 10);
            let (_, _, clamped) = super::compute_win_mft_ceilings_for_mode(
                self.is_sw_cpu_mft,
                allow_original_sw,
                self.fps,
                bitrate_bps,
            );
            if clamped.abs_diff(self.bitrate_bps) < 40_000 {
                return;
            }
            self.bitrate_bps = clamped;
            if let Some(ref api) = self.codec_api {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    Self::apply_rate_and_qp_props(
                        api,
                        (self.width, self.height),
                        clamped,
                        !self.is_sw_cpu_mft,
                        self.explicit_qp_bounds,
                        &mut self.applied_qp_bounds,
                    );
                }
            }
        }

        pub fn set_fps(&mut self, fps: u32) {
            let allow_original_sw =
                self.explicit_qp_bounds.is_some_and(|(qmin, _)| qmin <= 10);
            let (_, runtime_fps, _) = super::compute_win_mft_ceilings_for_mode(
                self.is_sw_cpu_mft,
                allow_original_sw,
                fps,
                self.bitrate_bps,
            );
            self.fps = runtime_fps;
        }

        pub fn set_quality_bounds(&mut self, qp_min: u8, qp_max: u8) {
            let raw_qmin = u32::from(qp_min).clamp(10, 36);
            let raw_qmax = u32::from(qp_max).clamp(raw_qmin + 4, 48);
            self.explicit_qp_bounds = Some((raw_qmin, raw_qmax));
            let qmin = super::effective_win_cpu_qp_min(
                raw_qmin,
                !self.is_sw_cpu_mft,
                self.explicit_qp_bounds,
            );
            let qmax = if !self.is_sw_cpu_mft {
                raw_qmax.max(46).clamp(qmin + 4, 48)
            } else {
                raw_qmax.clamp(qmin + 4, 48)
            };
            if self.is_sw_cpu_mft {
                let want_original_sw = raw_qmin <= 10;
                if want_original_sw != self.initialized_original_sw {
                    self.pending_sw_original_reinit = true;
                }
            }
            if self.applied_qp_bounds == (qmin, qmax) {
                return;
            }
            if let Some(ref api) = self.codec_api {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    let v_qmin = make_variant_u32(qmin);
                    let v_qmax = make_variant_u32(qmax);
                    let _ = api.SetValue(&CODECAPI_AVEncVideoMinQP, &v_qmin);
                    let _ = api.SetValue(&CODECAPI_AVEncVideoMaxQP, &v_qmax);
                    self.applied_qp_bounds = (qmin, qmax);
                }
            }
        }

        pub fn encode_iosurface(
            &mut self,
            _surface_id: u32,
            _force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            Err("IOSurface zero-copy encode is macOS-only".into())
        }

        pub fn encode_iosurface_scaled(
            &mut self,
            _surface_id: u32,
            _max_short_edge_px: u32,
            _force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            Err("IOSurface zero-copy encode is macOS-only".into())
        }

        fn push_encoded_unit(&mut self, annex_b: Vec<u8>, is_kf: bool) {
            if is_kf {
                self.pending_outputs.clear();
                self.awaiting_forced_kf_output = false;
            }
            self.pending_outputs.push_back((annex_b, is_kf));
        }

        fn next_input_ring_slot(&mut self) -> usize {
            let slot = self.ring_write_cursor % self.input_ring.len();
            self.ring_write_cursor = (self.ring_write_cursor + 1) % self.input_ring.len();
            slot
        }

        #[allow(clippy::too_many_arguments)]
        unsafe fn write_rgba_into_mft_input_buffer(
            in_buf: &IMFMediaBuffer,
            rgba: &[u8],
            src_w: u32,
            src_h: u32,
            even_w: u32,
            even_h: u32,
            input_alloc_bytes: u32,
            strided_scratch: &mut Vec<u8>,
        ) -> Result<(), String> {
            let nv12_len = (even_w as usize) * (even_h as usize) * 3 / 2;
            unsafe {
                if let Ok(buf_2d) = in_buf.cast::<IMF2DBuffer>() {
                    let mut scan0: *mut u8 = ptr::null_mut();
                    let mut pitch: i32 = 0;
                    if buf_2d.Lock2D(&mut scan0, &mut pitch).is_ok() {
                        if !scan0.is_null() && pitch >= even_w as i32 {
                            let stride = pitch as usize;
                            let total_rows = (even_h as usize) + (even_h as usize) / 2;
                            let span_len =
                                total_rows.saturating_sub(1) * stride + (even_w as usize);
                            let dst_slice = std::slice::from_raw_parts_mut(scan0, span_len);
                            let conv_res = super::rgba_to_nv12_scaled_strided_into_slice(
                                rgba,
                                (src_w, src_h),
                                (even_w, even_h),
                                stride,
                                dst_slice,
                                strided_scratch,
                            );
                            let _ = buf_2d.Unlock2D();
                            conv_res?;
                            let contig_len =
                                buf_2d.GetContiguousLength().unwrap_or(nv12_len as u32);
                            let max_len = in_buf.GetMaxLength().unwrap_or(contig_len);
                            in_buf
                                .SetCurrentLength(contig_len.min(max_len))
                                .map_err(|e| e.to_string())?;
                            return Ok(());
                        }
                        let _ = buf_2d.Unlock2D();
                    }
                }

                let mut dst_ptr: *mut u8 = ptr::null_mut();
                let mut max_len: u32 = 0;
                in_buf
                    .Lock(&mut dst_ptr, Some(&mut max_len), None)
                    .map_err(|e| format!("IMFMediaBuffer::Lock in: {e}"))?;
                if dst_ptr.is_null() {
                    let _ = in_buf.Unlock();
                    return Err("IMFMediaBuffer::Lock returned null".into());
                }
                let avail = max_len as usize;
                if avail < nv12_len {
                    let _ = in_buf.Unlock();
                    return Err(format!(
                        "IMFMediaBuffer::Lock capacity {avail} < required NV12 {nv12_len} bytes"
                    ));
                }
                let dst_slice = std::slice::from_raw_parts_mut(dst_ptr, avail);
                let conv_res = super::rgba_to_nv12_scaled_into_slice(
                    rgba,
                    src_w,
                    src_h,
                    even_w,
                    even_h,
                    &mut dst_slice[..nv12_len],
                );
                if conv_res.is_ok() && avail > nv12_len {
                    dst_slice[nv12_len..avail].fill(0x80);
                }
                let _ = in_buf.Unlock();
                conv_res?;
                let target_len = input_alloc_bytes
                    .max(nv12_len as u32)
                    .min(max_len);
                in_buf
                    .SetCurrentLength(target_len)
                    .map_err(|e| e.to_string())?;
                Ok(())
            }
        }

        unsafe fn ingest_mft_output_sample(
            &mut self,
            out_sample: &IMFSample,
            dw_status: u32,
            is_async_label: bool,
        ) -> Result<(), String> {
            let incomplete = (dw_status & MFT_OUTPUT_STATUS_INCOMPLETE_FLAG) != 0;
            unsafe {
                let clean_pt = out_sample
                    .GetUINT32(&MFSampleExtension_CleanPoint)
                    .unwrap_or(0)
                    != 0;
                let sample_pts = out_sample.GetSampleTime().ok();
                let contig = out_sample.ConvertToContiguousBuffer().map_err(|e| {
                    if is_async_label {
                        format!("Async MFT ConvertToContiguousBuffer failed: {e}")
                    } else {
                        e.to_string()
                    }
                })?;
                let mut out_ptr: *mut u8 = ptr::null_mut();
                let mut cur_len: u32 = 0;
                contig
                    .Lock(&mut out_ptr, None, Some(&mut cur_len))
                    .map_err(|e| {
                        if is_async_label {
                            format!("Async MFT buffer Lock failed: {e}")
                        } else {
                            e.to_string()
                        }
                    })?;
                let raw_bytes = if !out_ptr.is_null() && cur_len > 0 {
                    std::slice::from_raw_parts(out_ptr, cur_len as usize).to_vec()
                } else {
                    Vec::new()
                };
                let _ = contig.Unlock();
                if raw_bytes.is_empty() {
                    return Ok(());
                }

                let incomplete_mid_nal_continuation = self.staging_incomplete_au.is_some()
                    && (sample_pts.is_none() || sample_pts == self.last_output_pts_100ns)
                    && super::parse_annex_b_nal_spans(&raw_bytes).is_empty();
                let same_pts_continuation = sample_pts.is_some()
                    && sample_pts == self.last_output_pts_100ns
                    && (self.staging_incomplete_au.is_some() || !self.pending_outputs.is_empty());
                if super::h264_annex_b_is_continuation_slice(&raw_bytes)
                    || same_pts_continuation
                    || incomplete_mid_nal_continuation
                {
                    if !self.saw_multi_slice_au {
                        self.saw_multi_slice_au = true;
                        kuku_proto::record_diag_verbose(
                            "video.encoder",
                            "detected multi-slice H.264 MFT output; enabling sub-frame slice coalescing",
                        );
                    }
                    if let Some((mut st_au, mut st_kf, st_pts)) = self.staging_incomplete_au.take() {
                        let _ = super::append_h264_continuation_slices_annex_b(&mut st_au, &raw_bytes);
                        st_kf |= clean_pt;
                        if incomplete {
                            self.staging_incomplete_au = Some((st_au, st_kf, st_pts));
                        } else {
                            self.push_encoded_unit(st_au, st_kf);
                        }
                    } else if let Some(back) = self.pending_outputs.back_mut() {
                        let _ =
                            super::append_h264_continuation_slices_annex_b(&mut back.0, &raw_bytes);
                        back.1 |= clean_pt;
                        if back.1 {
                            self.awaiting_forced_kf_output = false;
                        }
                    } else {
                        // Head slice was already popped before multi-slice mode was observed;
                        // never forward an orphan `first_mb_in_slice > 0` chunk to WebCodecs,
                        // and force an immediate clean IDR on the next frame.
                        self.pending_force_idr = true;
                        self.awaiting_forced_kf_output = true;
                    }
                    return Ok(());
                }

                if let Some((st_au, st_kf, _)) = self.staging_incomplete_au.take() {
                    self.push_encoded_unit(st_au, st_kf);
                }

                if let Some((annex_b, is_kf)) = super::normalize_mf_h264_annex_b_with_clean_point(
                    &raw_bytes,
                    &mut self.cached_sps,
                    &mut self.cached_pps,
                    clean_pt,
                ) {
                    self.last_output_pts_100ns = sample_pts;
                    if incomplete {
                        self.staging_incomplete_au = Some((annex_b, is_kf, sample_pts));
                    } else {
                        self.push_encoded_unit(annex_b, is_kf);
                    }
                }
                Ok(())
            }
        }

        pub fn take_pending_output(&mut self) -> Option<(Vec<u8>, bool, u32, u32)> {
            self.pending_outputs
                .pop_front()
                .map(|(b, k)| (b, k, self.width, self.height))
        }

        fn trailing_slice_coalesce_wait_us(&self) -> Option<u64> {
            let has_pending_or_staging =
                !self.pending_outputs.is_empty() || self.staging_incomplete_au.is_some();
            if !has_pending_or_staging {
                return None;
            }
            if self.saw_multi_slice_au {
                return Some(4_500);
            }
            let is_hi_res_kf = u64::from(self.width).saturating_mul(u64::from(self.height))
                > 1920 * 1200
                && (self.pending_outputs.iter().any(|(_, is_kf)| *is_kf)
                    || self
                        .staging_incomplete_au
                        .as_ref()
                        .is_some_and(|(_, is_kf, _)| *is_kf));
            is_hi_res_kf.then_some(2_500)
        }

        unsafe fn coalesce_async_trailing_slices(&mut self, wait_us: u64) -> Result<(), String> {
            if !self.is_async_mft || wait_us == 0 {
                return Ok(());
            }
            use windows::Win32::Media::MediaFoundation::{
                METransformHaveOutput, METransformNeedInput,
            };
            let slice_deadline =
                std::time::Instant::now() + std::time::Duration::from_micros(wait_us);
            let mut have_output_count = 0u32;
            while std::time::Instant::now() < slice_deadline {
                let rem = slice_deadline.saturating_duration_since(std::time::Instant::now());
                if rem.is_zero() {
                    break;
                }
                let Some(et) = self
                    .async_event_rx
                    .as_ref()
                    .and_then(|rx| rx.recv_timeout(rem).ok())
                else {
                    break;
                };
                if et == METransformNeedInput.0 as u32 {
                    self.need_input_credits = self.need_input_credits.saturating_add(1);
                } else if et == METransformHaveOutput.0 as u32 {
                    have_output_count = have_output_count.saturating_add(1);
                    unsafe {
                        self.drain_async_outputs_once(&mut have_output_count)?;
                    }
                }
            }
            Ok(())
        }

        /// Polls non-blocking pending Async/Sync MFT encoder outputs without submitting a new input frame.
        #[allow(clippy::type_complexity)]
        pub fn poll_pending_outputs(
            &mut self,
        ) -> Result<Option<(Vec<u8>, bool, u32, u32)>, String> {
            if self.is_async_mft && !self.is_shut_down {
                use windows::Win32::Media::MediaFoundation::{
                    METransformHaveOutput, METransformNeedInput,
                };
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    let mut have_output_count = 0u32;
                    if let Some(ref rx) = self.async_event_rx {
                        for _ in 0..32 {
                            let Ok(et) = rx.try_recv() else {
                                break;
                            };
                            if et == METransformNeedInput.0 as u32 {
                                self.need_input_credits = self.need_input_credits.saturating_add(1);
                            } else if et == METransformHaveOutput.0 as u32 {
                                have_output_count = have_output_count.saturating_add(1);
                            }
                        }
                    }
                    if have_output_count > 0 {
                        self.drain_async_outputs_once(&mut have_output_count)?;
                    }
                    if let Some(wait_us) = self.trailing_slice_coalesce_wait_us() {
                        self.coalesce_async_trailing_slices(wait_us)?;
                    }
                }
            }
            let out = self.take_pending_output();
            if out.is_some() {
                self.async_empty_streak = 0;
                self.sync_empty_streak = 0;
                self.has_emitted_any_frame = true;
                if self.is_async_mft && self.frame_index >= 60 {
                    reset_win_async_mft_strikes_if_needed();
                }
            }
            Ok(out)
        }

        unsafe fn drain_async_outputs_once(
            &mut self,
            have_output_count: &mut u32,
        ) -> Result<(), String> {
            unsafe {
                while *have_output_count > 0 {
                    *have_output_count -= 1;
                    let mut out_data = [MFT_OUTPUT_DATA_BUFFER {
                        dwStreamID: 0,
                        pSample: ManuallyDrop::new(None),
                        dwStatus: 0,
                        pEvents: ManuallyDrop::new(None),
                    }];
                    let mut status: u32 = 0;
                    let res = self.transform.ProcessOutput(0, &mut out_data, &mut status);
                    let dw_status = out_data[0].dwStatus;
                    let out_sample_opt = ManuallyDrop::take(&mut out_data[0].pSample);
                    let _ = ManuallyDrop::take(&mut out_data[0].pEvents);
                    match res {
                        Ok(()) => {
                            if let Some(out_sample) = out_sample_opt {
                                self.ingest_mft_output_sample(&out_sample, dw_status, true)?;
                            }
                        }
                        Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                            if let Ok(new_out) = self.transform.GetOutputAvailableType(0, 0) {
                                let _ = self.transform.SetOutputType(0, &new_out, 0);
                                Self::cache_sequence_header_from_media_type(
                                    &new_out,
                                    &mut self.cached_sps,
                                    &mut self.cached_pps,
                                );
                            }
                        }
                        Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                            *have_output_count = 0;
                            break;
                        }
                        Err(e) => {
                            return Err(format!("Async MFT ProcessOutput failed: {e}"));
                        }
                    }
                }
                Ok(())
            }
        }

        unsafe fn drain_sync_outputs(&mut self) -> Result<(), String> {
            unsafe {
                for _ in 0..8 {
                    let alloc_sample: Option<IMFSample> = if self.provides_output_samples {
                        None
                    } else {
                        self.reusable_out_sample.clone()
                    };
                    let mut out_data = [MFT_OUTPUT_DATA_BUFFER {
                        dwStreamID: 0,
                        pSample: ManuallyDrop::new(alloc_sample),
                        dwStatus: 0,
                        pEvents: ManuallyDrop::new(None),
                    }];
                    let mut status: u32 = 0;
                    let res = self.transform.ProcessOutput(0, &mut out_data, &mut status);
                    let dw_status = out_data[0].dwStatus;
                    let out_sample_opt = ManuallyDrop::take(&mut out_data[0].pSample);
                    let _ = ManuallyDrop::take(&mut out_data[0].pEvents);

                    match res {
                        Ok(()) => {
                            if let Some(out_sample) = out_sample_opt {
                                self.ingest_mft_output_sample(&out_sample, dw_status, false)?;
                            }
                            if (dw_status & MFT_OUTPUT_STATUS_INCOMPLETE_FLAG) == 0
                                && !self.pending_outputs.is_empty()
                            {
                                // Continue one more iteration in case a queued sample remains,
                                // breaking cleanly on `MF_E_TRANSFORM_NEED_MORE_INPUT`.
                            }
                        }
                        Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                            if let Ok(new_out) = self.transform.GetOutputAvailableType(0, 0) {
                                let _ = self.transform.SetOutputType(0, &new_out, 0);
                                Self::cache_sequence_header_from_media_type(
                                    &new_out,
                                    &mut self.cached_sps,
                                    &mut self.cached_pps,
                                );
                            }
                        }
                        Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                            return Ok(());
                        }
                        Err(e) => {
                            return Err(format!("MFT ProcessOutput failed: {e}"));
                        }
                    }
                }
                Ok(())
            }
        }

        pub fn encode_rgba(
            &mut self,
            rgba: &[u8],
            src_w: u32,
            src_h: u32,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            self.encode_rgba_scaled(rgba, src_w, src_h, 0, force_keyframe)
        }

        pub fn encode_rgba_scaled(
            &mut self,
            rgba: &[u8],
            src_w: u32,
            src_h: u32,
            max_short_edge_px: u32,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            let prefer_hw_now = crate::net_profile::active_network_profile().win_prefer_hw_mft
                && !is_win_async_mft_in_cooldown();
            let (scaled_even_w, scaled_even_h) =
                super::compute_scaled_even_dims(src_w, src_h, max_short_edge_px);
            let allow_native_2k = self.explicit_qp_bounds.is_some_and(|(qmin, _)| qmin <= 10);
            let (mut even_w, mut even_h, _sw_ready_for_hw_retry, need_reinit) =
                super::plan_win_mft_frame_encode(
                    self.width,
                    self.height,
                    self.is_sw_cpu_mft,
                    self.cpu_720p_cap,
                    allow_native_2k,
                    self.pending_sw_original_reinit,
                    self.hw_cooldown_fallback,
                    prefer_hw_now,
                    self.frame_index,
                    scaled_even_w,
                    scaled_even_h,
                );
            if need_reinit {
                let prev_cpu_720p_cap = self.cpu_720p_cap;
                let saved_fps = self.fps;
                let saved_bps = self.bitrate_bps;
                let saved_qp = self.explicit_qp_bounds;
                // Shut down the old hardware MFT (`IMFShutdown::Shutdown` + `ShutdownObject`)
                // BEFORE opening the new MFT so NVENC/AMF/QSV VRAM sessions never overlap or leak!
                unsafe {
                    self.shutdown_mft_resources();
                }
                *self = Self::new_internal(
                    even_w,
                    even_h,
                    saved_fps,
                    saved_bps,
                    prefer_hw_now,
                    saved_qp,
                )?;
                self.async_empty_streak = 0;
                if self.is_sw_cpu_mft && prev_cpu_720p_cap {
                    self.cpu_720p_cap = true;
                }
                even_w = self.width;
                even_h = self.height;
            }

            if force_keyframe || self.frame_index == 0 {
                self.pending_force_idr = true;
                self.awaiting_forced_kf_output = true;
            }

            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

                if self.is_async_mft && self.async_event_rx.is_some() {
                    use windows::Win32::Media::MediaFoundation::{
                        METransformHaveOutput, METransformNeedInput,
                    };
                    let mut have_output_count = 0u32;
                    // 1. Harvest all ready non-blocking events from `"kuku-mft-ev"` and drain ready
                    //    outputs BEFORE acquiring an `input_ring` slot so in-flight samples recycle
                    //    cleanly and unsubmitted frames never overwrite in-flight buffers!
                    if let Some(ref rx) = self.async_event_rx {
                        for _ in 0..32 {
                            let Ok(et) = rx.try_recv() else {
                                break;
                            };
                            if et == METransformNeedInput.0 as u32 {
                                self.need_input_credits = self.need_input_credits.saturating_add(1);
                            } else if et == METransformHaveOutput.0 as u32 {
                                have_output_count = have_output_count.saturating_add(1);
                            }
                        }
                    }
                    if have_output_count > 0 {
                        self.drain_async_outputs_once(&mut have_output_count)?;
                        if let Some(ref rx) = self.async_event_rx {
                            while let Ok(et) = rx.try_recv() {
                                if et == METransformNeedInput.0 as u32 {
                                    self.need_input_credits =
                                        self.need_input_credits.saturating_add(1);
                                } else if et == METransformHaveOutput.0 as u32 {
                                    have_output_count = have_output_count.saturating_add(1);
                                }
                            }
                        }
                        if have_output_count > 0 {
                            self.drain_async_outputs_once(&mut have_output_count)?;
                        }
                    }
                    // 2. Zero-spin kernel event wait (`<= 3ms`) when awaiting `METransformNeedInput`.
                    if self.need_input_credits == 0 {
                        let deadline_in =
                            std::time::Instant::now() + std::time::Duration::from_millis(3);
                        while self.need_input_credits == 0 {
                            let now_w = std::time::Instant::now();
                            if now_w >= deadline_in {
                                break;
                            }
                            let rem = deadline_in.saturating_duration_since(now_w);
                            let got_ev = self
                                .async_event_rx
                                .as_ref()
                                .and_then(|rx| rx.recv_timeout(rem).ok());
                            let Some(first_et) = got_ev else {
                                break;
                            };
                            if first_et == METransformNeedInput.0 as u32 {
                                self.need_input_credits = self.need_input_credits.saturating_add(1);
                            } else if first_et == METransformHaveOutput.0 as u32 {
                                have_output_count = have_output_count.saturating_add(1);
                            }
                            if let Some(ref rx) = self.async_event_rx {
                                while let Ok(et) = rx.try_recv() {
                                    if et == METransformNeedInput.0 as u32 {
                                        self.need_input_credits =
                                            self.need_input_credits.saturating_add(1);
                                    } else if et == METransformHaveOutput.0 as u32 {
                                        have_output_count = have_output_count.saturating_add(1);
                                    }
                                }
                            }
                            if have_output_count > 0 {
                                self.drain_async_outputs_once(&mut have_output_count)?;
                            }
                        }
                    }

                    let mut fed_input = false;
                    let mut dt_100ns_for_primer: i64 =
                        (10_000_000i64 / i64::from(self.fps.max(1))).max(41_666);
                    if self.need_input_credits > 0 {
                        if let Some(ref api) = self.codec_api {
                            if self.pending_force_idr {
                                let v_kf = make_variant_u32(1);
                                if api.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &v_kf).is_err() {
                                    let v_kf_bool = make_variant_bool(true);
                                    let _ = api
                                        .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &v_kf_bool);
                                }
                                self.forced_kf_latched = true;
                            } else if self.forced_kf_latched {
                                let v_kf = make_variant_u32(0);
                                if api.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &v_kf).is_err() {
                                    let v_kf_bool = make_variant_bool(false);
                                    let _ = api
                                        .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &v_kf_bool);
                                }
                                self.forced_kf_latched = false;
                            }
                        }

                        let ring_slot = self.next_input_ring_slot();
                        let (in_sample, in_buf) = self.input_ring[ring_slot].clone();
                        Self::write_rgba_into_mft_input_buffer(
                            &in_buf,
                            rgba,
                            src_w,
                            src_h,
                            even_w,
                            even_h,
                            self.input_alloc_bytes,
                            &mut self.strided_nv12_scratch,
                        )?;

                        let now_enc = std::time::Instant::now();
                        let nominal_100ns =
                            (10_000_000i64 / i64::from(self.fps.max(1))).max(41_666);
                        let dt_100ns = match self.last_encode_at {
                            Some(prev) => (now_enc.saturating_duration_since(prev).as_nanos()
                                / 100)
                                .clamp(41_666, 1_250_000)
                                as i64,
                            None => nominal_100ns,
                        };
                        dt_100ns_for_primer = dt_100ns;
                        self.last_encode_at = Some(now_enc);
                        let pts_100ns = self.next_pts_100ns;
                        self.next_pts_100ns = self.next_pts_100ns.saturating_add(dt_100ns);
                        self.frame_index = self.frame_index.saturating_add(1);
                        let _ = in_sample.SetSampleTime(pts_100ns);
                        let _ = in_sample.SetSampleDuration(dt_100ns);

                        if self.transform.ProcessInput(0, &in_sample, 0).is_ok() {
                            self.need_input_credits -= 1;
                            fed_input = true;
                            self.pending_force_idr = false;
                        } else {
                            self.async_empty_streak = self.async_empty_streak.saturating_add(2);
                        }
                    } else {
                        self.async_empty_streak = self.async_empty_streak.saturating_add(1);
                    }

                    // 3. Zero-spin kernel event wait (`0% CPU` while GPU NVENC/AMF/QSV encodes!),
                    // waking in <15µs on `METransformHaveOutput` with 45ms warmup on Frame 0,
                    // 18ms cold-primer step for 1-frame-pipelined QSV/AMF, and 28ms on forced IDR.
                    let max_wait_ms = if !self.has_emitted_any_frame {
                        45
                    } else if self.awaiting_forced_kf_output {
                        28
                    } else {
                        8
                    };
                    let t_out = std::time::Instant::now();
                    let max_wait_dur = std::time::Duration::from_millis(max_wait_ms);
                    let primer_dur = std::time::Duration::from_millis(18);
                    let mut fed_cold_primer = false;
                    loop {
                        if let Some(ref rx) = self.async_event_rx {
                            while let Ok(et) = rx.try_recv() {
                                if et == METransformNeedInput.0 as u32 {
                                    self.need_input_credits =
                                        self.need_input_credits.saturating_add(1);
                                } else if et == METransformHaveOutput.0 as u32 {
                                    have_output_count = have_output_count.saturating_add(1);
                                }
                            }
                        }

                        if have_output_count > 0 {
                            self.drain_async_outputs_once(&mut have_output_count)?;
                        }

                        let has_satisfied_output = !self.pending_outputs.is_empty()
                            && self.staging_incomplete_au.is_none()
                            && (!force_keyframe || !self.awaiting_forced_kf_output);
                        if has_satisfied_output || !fed_input {
                            break;
                        }
                        let elapsed = t_out.elapsed();
                        if elapsed >= max_wait_dur {
                            break;
                        }
                        // If a 1-frame-pipelined QSV/AMF driver requests a second input before
                        // releasing Frame 0 IDR, write directly from `rgba` into a fresh ring slot
                        // without ever re-locking the in-flight `in_buf`!
                        if !self.has_emitted_any_frame
                            && !fed_cold_primer
                            && elapsed >= primer_dur
                            && self.need_input_credits > 0
                        {
                            fed_cold_primer = true;
                            let next_slot = self.next_input_ring_slot();
                            let (p_sample, p_buf) = self.input_ring[next_slot].clone();
                            if Self::write_rgba_into_mft_input_buffer(
                                &p_buf,
                                rgba,
                                src_w,
                                src_h,
                                even_w,
                                even_h,
                                self.input_alloc_bytes,
                                &mut self.strided_nv12_scratch,
                            )
                            .is_ok()
                            {
                                let p_pts = self.next_pts_100ns;
                                self.next_pts_100ns =
                                    self.next_pts_100ns.saturating_add(dt_100ns_for_primer);
                                self.frame_index = self.frame_index.saturating_add(1);
                                let _ = p_sample.SetSampleTime(p_pts);
                                let _ = p_sample.SetSampleDuration(dt_100ns_for_primer);
                                if self.transform.ProcessInput(0, &p_sample, 0).is_ok() {
                                    self.need_input_credits -= 1;
                                }
                            }
                        }

                        let rem_total = max_wait_dur.saturating_sub(t_out.elapsed());
                        if rem_total.is_zero() {
                            break;
                        }
                        let wait_step = if !self.has_emitted_any_frame
                            && !fed_cold_primer
                            && t_out.elapsed() < primer_dur
                        {
                            rem_total.min(primer_dur.saturating_sub(t_out.elapsed()))
                        } else {
                            rem_total
                        };
                        let got_ev = self
                            .async_event_rx
                            .as_ref()
                            .and_then(|rx| rx.recv_timeout(wait_step).ok());
                        if let Some(et) = got_ev {
                            if et == METransformNeedInput.0 as u32 {
                                self.need_input_credits =
                                    self.need_input_credits.saturating_add(1);
                            } else if et == METransformHaveOutput.0 as u32 {
                                have_output_count = have_output_count.saturating_add(1);
                            }
                        } else if wait_step >= rem_total {
                            break;
                        }
                    }

                    // When an MFT emits sub-frame slices without setting `MFT_OUTPUT_STATUS_INCOMPLETE`,
                    // coalesce any trailing continuation slices arriving within <= 4.5ms (or <= 2.5ms
                    // on high-res keyframes before `saw_multi_slice_au` latches) before popping.
                    if let Some(wait_us) = self.trailing_slice_coalesce_wait_us() {
                        self.coalesce_async_trailing_slices(wait_us)?;
                    }

                    if let Some((annex_b, is_kf)) = self.pending_outputs.pop_front() {
                        self.async_empty_streak = 0;
                        self.has_emitted_any_frame = true;
                        if self.frame_index >= 60 {
                            reset_win_async_mft_strikes_if_needed();
                        }
                        return Ok((annex_b, is_kf, self.width, self.height));
                    }
                    self.async_empty_streak = self.async_empty_streak.saturating_add(1);
                    let stall_limit = if self.has_emitted_any_frame { 24 } else { 16 };
                    if self.async_empty_streak >= stall_limit {
                        // GPU driver Async MFT stalled -> enter temporary cooldown and fall back to
                        // CPU MFT, allowing automatic hardware encoder recovery after cooldown.
                        let cooldown_ms = record_win_async_mft_stall();
                        record_mft_warn_once(&format!(
                            "Windows Async HW MFT stalled; cooling down for {}s before retrying HW encoder",
                            cooldown_ms / 1000
                        ));
                        let (cw, ch) = if self.cpu_720p_cap {
                            Self::clamp_cpu_mft_720p_dims(even_w, even_h)
                        } else {
                            Self::clamp_cpu_mft_dims_for_mode(even_w, even_h, allow_native_2k)
                        };
                        let saved_fps = self.fps;
                        let saved_bps = self.bitrate_bps;
                        let saved_qp = self.explicit_qp_bounds;
                        self.shutdown_mft_resources();
                        *self = Self::new_internal(
                            cw,
                            ch,
                            saved_fps,
                            saved_bps,
                            false,
                            saved_qp,
                        )?;
                        return self.encode_rgba_scaled(
                            rgba,
                            src_w,
                            src_h,
                            max_short_edge_px,
                            true,
                        );
                    }
                    return Ok((Vec::new(), false, self.width, self.height));
                }

                if let Some(ref api) = self.codec_api {
                    if self.pending_force_idr {
                        let v_kf = make_variant_u32(1);
                        if api.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &v_kf).is_err() {
                            let v_kf_bool = make_variant_bool(true);
                            let _ = api.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &v_kf_bool);
                        }
                        self.forced_kf_latched = true;
                    } else if self.forced_kf_latched {
                        let v_kf = make_variant_u32(0);
                        if api.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &v_kf).is_err() {
                            let v_kf_bool = make_variant_bool(false);
                            let _ = api.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &v_kf_bool);
                        }
                        self.forced_kf_latched = false;
                    }
                }

                let ring_slot = self.next_input_ring_slot();
                let (in_sample, in_buf) = self.input_ring[ring_slot].clone();
                Self::write_rgba_into_mft_input_buffer(
                    &in_buf,
                    rgba,
                    src_w,
                    src_h,
                    even_w,
                    even_h,
                    self.input_alloc_bytes,
                    &mut self.strided_nv12_scratch,
                )?;

                let now_enc = std::time::Instant::now();
                let nominal_100ns = (10_000_000i64 / i64::from(self.fps.max(1))).max(41_666);
                let dt_100ns = match self.last_encode_at {
                    Some(prev) => (now_enc.saturating_duration_since(prev).as_nanos() / 100)
                        .clamp(41_666, 1_250_000) as i64,
                    None => nominal_100ns,
                };
                self.last_encode_at = Some(now_enc);
                let pts_100ns = self.next_pts_100ns;
                self.next_pts_100ns = self.next_pts_100ns.saturating_add(dt_100ns);
                self.frame_index = self.frame_index.saturating_add(1);
                let _ = in_sample.SetSampleTime(pts_100ns);
                let _ = in_sample.SetSampleDuration(dt_100ns);

                const MF_E_NOTACCEPTING_CODE: i32 = 0xC00D_36B5_u32 as i32;
                if let Err(e) = self.transform.ProcessInput(0, &in_sample, 0) {
                    if e.code().0 == MF_E_NOTACCEPTING_CODE {
                        // Drain any uncollected output buffer before retrying `ProcessInput`
                        // instead of treating `MF_E_NOTACCEPTING` as a fatal MFT reset!
                        self.drain_sync_outputs()?;
                        self.transform
                            .ProcessInput(0, &in_sample, 0)
                            .map_err(|e2| format!("MFT ProcessInput retry failed: {e2}"))?;
                    } else {
                        return Err(format!("MFT ProcessInput failed: {e}"));
                    }
                }
                self.pending_force_idr = false;

                self.drain_sync_outputs()?;
                if let Some((annex_b, is_kf)) = self.pending_outputs.pop_front() {
                    self.sync_empty_streak = 0;
                    self.has_emitted_any_frame = true;
                    return Ok((annex_b, is_kf, self.width, self.height));
                }
                self.sync_empty_streak = self.sync_empty_streak.saturating_add(1);
                if self.sync_empty_streak >= 12 {
                    return Err("Sync MFT produced 12 consecutive empty outputs".into());
                }
                Ok((Vec::new(), false, self.width, self.height))
            }
        }
    }
}

#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinuxFfmpegCodec {
    H264Nvenc,
    H264Vaapi,
    H264Qsv,
    Libx264,
    HevcNvenc,
    HevcVaapi,
    HevcQsv,
}

#[cfg(any(target_os = "linux", test))]
impl LinuxFfmpegCodec {
    const fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::H264Nvenc => "h264_nvenc",
            Self::H264Vaapi => "h264_vaapi",
            Self::H264Qsv => "h264_qsv",
            Self::Libx264 => "libx264",
            Self::HevcNvenc => "hevc_nvenc",
            Self::HevcVaapi => "hevc_vaapi",
            Self::HevcQsv => "hevc_qsv",
        }
    }

    const fn is_hevc(self) -> bool {
        matches!(self, Self::HevcNvenc | Self::HevcVaapi | Self::HevcQsv)
    }

    #[cfg(target_os = "linux")]
    const fn is_hardware_accelerated(self) -> bool {
        !matches!(self, Self::Libx264)
    }

    const fn output_format(self) -> &'static str {
        if self.is_hevc() { "hevc" } else { "h264" }
    }
}

#[cfg(any(target_os = "linux", test))]
fn build_linux_ffmpeg_args(
    codec: LinuxFfmpegCodec,
    width: u32,
    height: u32,
    fps: u32,
    bitrate_bps: u32,
) -> Vec<String> {
    let fps = fps.clamp(5, 144);
    let bps = bitrate_bps.clamp(150_000, 60_000_000);
    let gop = fps.saturating_mul(4).clamp(60, 240);
    let nvenc_bufsize = (bps / 2).max(150_000);
    let is_vaapi = matches!(
        codec,
        LinuxFfmpegCodec::H264Vaapi | LinuxFfmpegCodec::HevcVaapi
    );

    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-fflags".into(),
        "nobuffer".into(),
        "-flags".into(),
        "low_delay".into(),
    ];
    if is_vaapi {
        args.push("-vaapi_device".into());
        args.push("/dev/dri/renderD128".into());
    }
    args.extend([
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "nv12".into(),
        "-s".into(),
        format!("{width}x{height}"),
        "-r".into(),
        fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
    ]);
    if is_vaapi {
        args.push("-vf".into());
        args.push("format=nv12,hwupload".into());
    }
    args.push("-c:v".into());
    args.push(codec.ffmpeg_name().into());

    match codec {
        LinuxFfmpegCodec::H264Nvenc | LinuxFfmpegCodec::HevcNvenc => {
            args.extend([
                "-preset".into(),
                "p1".into(),
                "-tune".into(),
                "ull".into(),
                "-rc".into(),
                "cbr".into(),
                "-zerolatency".into(),
                "1".into(),
                "-bf".into(),
                "0".into(),
                "-forced-idr".into(),
                "1".into(),
                "-g".into(),
                gop.to_string(),
                "-b:v".into(),
                bps.to_string(),
                "-maxrate".into(),
                bps.to_string(),
                "-bufsize".into(),
                nvenc_bufsize.to_string(),
                "-aud".into(),
                "1".into(),
            ]);
        }
        LinuxFfmpegCodec::H264Vaapi | LinuxFfmpegCodec::HevcVaapi => {
            args.extend([
                "-rc_mode".into(),
                "CBR".into(),
                "-bf".into(),
                "0".into(),
                "-g".into(),
                gop.to_string(),
                "-b:v".into(),
                bps.to_string(),
                "-maxrate".into(),
                bps.to_string(),
                "-bufsize".into(),
                bps.to_string(),
                "-aud".into(),
                "1".into(),
            ]);
        }
        LinuxFfmpegCodec::H264Qsv | LinuxFfmpegCodec::HevcQsv => {
            args.extend([
                "-preset".into(),
                "veryfast".into(),
                "-look_ahead".into(),
                "0".into(),
                "-async_depth".into(),
                "1".into(),
                "-bf".into(),
                "0".into(),
                "-g".into(),
                gop.to_string(),
                "-b:v".into(),
                bps.to_string(),
                "-maxrate".into(),
                bps.to_string(),
                "-bufsize".into(),
                bps.to_string(),
                "-aud".into(),
                "1".into(),
            ]);
        }
        LinuxFfmpegCodec::Libx264 => {
            args.extend([
                "-preset".into(),
                "ultrafast".into(),
                "-tune".into(),
                "zerolatency".into(),
                "-bf".into(),
                "0".into(),
                "-g".into(),
                gop.to_string(),
                "-b:v".into(),
                bps.to_string(),
                "-maxrate".into(),
                bps.to_string(),
                "-bufsize".into(),
                bps.to_string(),
                "-x264-params".into(),
                "aud=1:scenecut=0:repeat-headers=1:rc-lookahead=0:sync-lookahead=0:bframes=0"
                    .into(),
            ]);
        }
    }

    args.extend([
        "-f".into(),
        codec.output_format().into(),
        "-flush_packets".into(),
        "1".into(),
        "pipe:1".into(),
    ]);
    args
}

#[cfg(any(target_os = "linux", test))]
fn find_annex_b_start_codes(raw: &[u8]) -> Vec<(usize, usize)> {
    let mut starts = Vec::new();
    let mut i = 0usize;
    let len = raw.len();
    while i + 3 <= len {
        if i + 4 <= len && raw[i..i + 4] == [0, 0, 0, 1] {
            starts.push((i, i + 4));
            i += 4;
        } else if raw[i..i + 3] == [0, 0, 1] {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    starts
}

#[cfg(test)]
fn annex_b_au_has_keyframe(raw: &[u8], is_hevc: bool) -> bool {
    let starts = find_annex_b_start_codes(raw);
    for (idx, &(_, nal_start)) in starts.iter().enumerate() {
        let nal_end = starts.get(idx + 1).map_or(raw.len(), |&(sc, _)| sc);
        if nal_start >= nal_end {
            continue;
        }
        if is_hevc {
            if nal_start + 1 >= nal_end {
                continue;
            }
            let nt = (raw[nal_start] >> 1) & 0x3f;
            if nt == 19 || nt == 20 {
                return true;
            }
        } else {
            let nt = raw[nal_start] & 0x1f;
            if nt == 5 || nt == 7 {
                return true;
            }
        }
    }
    false
}

#[cfg(any(target_os = "linux", test))]
fn drain_annex_b_aus_from_buf(
    acc: &mut Vec<u8>,
    is_hevc: bool,
    flush_vcl_tail: bool,
    eof: bool,
) -> Vec<(Vec<u8>, bool)> {
    let starts = find_annex_b_start_codes(acc);
    if starts.is_empty() {
        if eof || acc.len() > 4 * 1024 * 1024 {
            acc.clear();
        } else if acc.len() > 3 {
            let keep_from = acc.len() - 3;
            acc.drain(..keep_from);
        }
        return Vec::new();
    }

    let closed_count = if flush_vcl_tail || eof {
        starts.len()
    } else {
        starts.len().saturating_sub(1)
    };
    if closed_count == 0 {
        if starts[0].0 > 0 {
            acc.drain(..starts[0].0);
        }
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut cur_au_start = starts[0].0;
    let mut cur_au_has_any = false;
    let mut cur_au_has_vcl = false;
    let mut cur_au_kf = false;
    let mut consumed_up_to = 0usize;

    for idx in 0..closed_count {
        let (sc_pos, nal_start) = starts[idx];
        let nal_end = starts.get(idx + 1).map_or(acc.len(), |&(next_sc, _)| next_sc);
        if nal_start >= nal_end {
            continue;
        }
        let (is_aud, is_param_or_sei, is_vcl, is_first_slice, is_kf_nal) = if is_hevc {
            if nal_start + 1 >= nal_end {
                continue;
            }
            let nt = (acc[nal_start] >> 1) & 0x3f;
            let vcl = nt <= 31;
            let first_slice = vcl && nal_start + 2 < nal_end && (acc[nal_start + 2] & 0x80) != 0;
            (
                nt == 35,
                matches!(nt, 32..=34 | 39),
                vcl,
                first_slice,
                nt == 19 || nt == 20,
            )
        } else {
            let nt = acc[nal_start] & 0x1f;
            let vcl = matches!(nt, 1..=5);
            let first_slice = vcl && nal_start + 1 < nal_end && (acc[nal_start + 1] & 0x80) != 0;
            (
                nt == 9,
                matches!(nt, 6..=8),
                vcl,
                first_slice,
                nt == 5 || nt == 7,
            )
        };

        let starts_new_au =
            cur_au_has_any && (is_aud || (cur_au_has_vcl && (is_param_or_sei || is_first_slice)));
        if starts_new_au {
            if cur_au_has_vcl && cur_au_start < sc_pos {
                out.push((acc[cur_au_start..sc_pos].to_vec(), cur_au_kf));
            }
            consumed_up_to = sc_pos;
            cur_au_start = sc_pos;
            cur_au_has_any = false;
            cur_au_has_vcl = false;
            cur_au_kf = false;
        }

        if !cur_au_has_any {
            cur_au_start = sc_pos;
            cur_au_has_any = true;
        }
        if is_vcl {
            cur_au_has_vcl = true;
        }
        if is_kf_nal {
            cur_au_kf = true;
        }
    }

    if (flush_vcl_tail || eof) && cur_au_has_any {
        if cur_au_has_vcl && cur_au_start < acc.len() {
            out.push((acc[cur_au_start..].to_vec(), cur_au_kf));
            consumed_up_to = acc.len();
        } else if eof {
            consumed_up_to = acc.len();
        }
    }

    if consumed_up_to > 0 {
        acc.drain(..consumed_up_to);
    } else if starts[0].0 > 0 {
        acc.drain(..starts[0].0);
    }
    out
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(test), allow(dead_code))]
fn parse_annex_b_aus(raw: &[u8], is_hevc: bool) -> Vec<(Vec<u8>, bool)> {
    let mut buf = raw.to_vec();
    drain_annex_b_aus_from_buf(&mut buf, is_hevc, true, true)
}

#[cfg(target_os = "linux")]
mod linux_hw {
    use super::LinuxFfmpegCodec;
    use std::collections::VecDeque;
    use std::io::{Read, Write};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    use std::sync::{Arc, Condvar, Mutex, OnceLock};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    const OUTPUT_QUEUE_CAP: usize = 4;
    const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
    const BITRATE_REINIT_DEBOUNCE: Duration = Duration::from_secs(1);

    struct LinuxEncoderProbeResult {
        h264_codec: Option<LinuxFfmpegCodec>,
        hevc_codec: Option<LinuxFfmpegCodec>,
    }

    fn probe_single_codec(codec: LinuxFfmpegCodec) -> Result<bool, std::io::Error> {
        if matches!(
            codec,
            LinuxFfmpegCodec::H264Vaapi | LinuxFfmpegCodec::HevcVaapi
        ) && !std::path::Path::new("/dev/dri/renderD128").exists()
        {
            return Ok(false);
        }
        let args = super::build_linux_ffmpeg_args(codec, 64, 64, 30, 500_000);
        let mut child = Command::new("ffmpeg")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;

        let stdout_handle = child.stdout.take().map(|mut stdout| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = stdout.read_to_end(&mut buf);
                buf
            })
        });

        if let Some(mut stdin) = child.stdin.take() {
            let mut nv12 = vec![0x80u8; 64 * 64 * 3 / 2];
            nv12[..64 * 64].fill(0x10);
            let _ = stdin.write_all(&nv12);
        }

        let deadline = Instant::now() + PROBE_TIMEOUT;
        let exited_ok = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        break false;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
            }
        };

        let out_bytes = stdout_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        if !exited_ok || out_bytes.is_empty() {
            return Ok(false);
        }
        Ok(!super::parse_annex_b_aus(&out_bytes, codec.is_hevc()).is_empty())
    }

    fn probe_linux_ffmpeg_encoders() -> &'static LinuxEncoderProbeResult {
        static PROBE: OnceLock<LinuxEncoderProbeResult> = OnceLock::new();
        PROBE.get_or_init(|| {
            let mut h264_codec = None;
            let mut ffmpeg_missing = false;
            for cand in [
                LinuxFfmpegCodec::H264Nvenc,
                LinuxFfmpegCodec::H264Vaapi,
                LinuxFfmpegCodec::H264Qsv,
                LinuxFfmpegCodec::Libx264,
            ] {
                match probe_single_codec(cand) {
                    Ok(true) => {
                        h264_codec = Some(cand);
                        break;
                    }
                    Ok(false) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        ffmpeg_missing = true;
                        break;
                    }
                    Err(_) => {}
                }
            }

            let mut hevc_codec = None;
            if !ffmpeg_missing {
                for cand in [
                    LinuxFfmpegCodec::HevcNvenc,
                    LinuxFfmpegCodec::HevcVaapi,
                    LinuxFfmpegCodec::HevcQsv,
                ] {
                    match probe_single_codec(cand) {
                        Ok(true) => {
                            hevc_codec = Some(cand);
                            break;
                        }
                        Ok(false) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                        Err(_) => {}
                    }
                }
            }

            kuku_proto::record_diag(
                if h264_codec.is_some() {
                    kuku_proto::DiagLevel::Info
                } else {
                    kuku_proto::DiagLevel::Warn
                },
                "video.encoder",
                &format!(
                    "Linux ffmpeg probe finished: h264={:?} hevc={:?} (ffmpeg_missing={ffmpeg_missing})",
                    h264_codec.map(LinuxFfmpegCodec::ffmpeg_name),
                    hevc_codec.map(LinuxFfmpegCodec::ffmpeg_name),
                ),
            );

            LinuxEncoderProbeResult {
                h264_codec,
                hevc_codec,
            }
        })
    }

    struct OutputQueueState {
        queue: VecDeque<(Vec<u8>, bool, u32, u32)>,
        eof: bool,
    }

    fn push_au_bounded(
        shared: &Arc<(Mutex<OutputQueueState>, Condvar)>,
        au: Vec<u8>,
        is_kf: bool,
        width: u32,
        height: u32,
    ) {
        if au.is_empty() {
            return;
        }
        if let Ok(mut st) = shared.0.lock() {
            if is_kf {
                // Keep keyframes cleanly and drop stale queued P-frames ahead of a fresh IDR.
                st.queue.retain(|(_, k, _, _)| *k);
            }
            while st.queue.len() >= OUTPUT_QUEUE_CAP {
                if let Some(pos) = st.queue.iter().position(|(_, k, _, _)| !*k) {
                    st.queue.remove(pos);
                } else {
                    st.queue.pop_front();
                }
            }
            st.queue.push_back((au, is_kf, width, height));
            shared.1.notify_all();
        }
    }

    fn linux_fd_has_pending_read(stdout: &ChildStdout, timeout_ms: i32) -> bool {
        use std::os::unix::io::AsRawFd;
        let mut pfd = libc::pollfd {
            fd: stdout.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: valid single-element stack `pollfd` referencing an open `ChildStdout` fd.
        let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        rc > 0 && (pfd.revents & libc::POLLIN) != 0
    }

    fn spawn_ffmpeg_child(
        codec: LinuxFfmpegCodec,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_bps: u32,
        shared: &Arc<(Mutex<OutputQueueState>, Condvar)>,
    ) -> Result<(Child, ChildStdin, JoinHandle<()>), String> {
        let args = super::build_linux_ffmpeg_args(codec, width, height, fps, bitrate_bps);
        let mut child = Command::new("ffmpeg")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn ffmpeg ({}): {e}", codec.ffmpeg_name()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "ffmpeg stdin pipe unavailable".to_owned())?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "ffmpeg stdout pipe unavailable".to_owned())?;

        if let Ok(mut st) = shared.0.lock() {
            st.eof = false;
        }

        let shared_rx = Arc::clone(shared);
        let is_hevc = codec.is_hevc();
        let reader_thread = std::thread::Builder::new()
            .name("kuku-ffmpeg-rx".into())
            .spawn(move || {
                let mut buf = [0u8; 64 * 1024];
                let mut acc = Vec::with_capacity(128 * 1024);
                loop {
                    match stdout.read(&mut buf) {
                        Ok(0) => {
                            for (au, is_kf) in
                                super::drain_annex_b_aus_from_buf(&mut acc, is_hevc, true, true)
                            {
                                push_au_bounded(&shared_rx, au, is_kf, width, height);
                            }
                            if let Ok(mut st) = shared_rx.0.lock() {
                                st.eof = true;
                                shared_rx.1.notify_all();
                            }
                            break;
                        }
                        Ok(n) => {
                            acc.extend_from_slice(&buf[..n]);
                            for (au, is_kf) in
                                super::drain_annex_b_aus_from_buf(&mut acc, is_hevc, false, false)
                            {
                                push_au_bounded(&shared_rx, au, is_kf, width, height);
                            }
                            if !acc.is_empty() && !linux_fd_has_pending_read(&stdout, 1) {
                                for (au, is_kf) in super::drain_annex_b_aus_from_buf(
                                    &mut acc, is_hevc, true, false,
                                ) {
                                    push_au_bounded(&shared_rx, au, is_kf, width, height);
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => {
                            if let Ok(mut st) = shared_rx.0.lock() {
                                st.eof = true;
                                shared_rx.1.notify_all();
                            }
                            break;
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to spawn ffmpeg reader thread: {e}"))?;

        Ok((child, stdin, reader_thread))
    }

    pub struct VideoToolboxH264Encoder {
        codec: LinuxFfmpegCodec,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_bps: u32,
        applied_bitrate_bps: u32,
        child: Option<Child>,
        stdin: Option<ChildStdin>,
        reader_thread: Option<JoinHandle<()>>,
        shared: Arc<(Mutex<OutputQueueState>, Condvar)>,
        nv12_scratch: Vec<u8>,
        frames_sent: u64,
        empty_streak: u8,
        last_restarted_at: Instant,
    }

    impl Drop for VideoToolboxH264Encoder {
        fn drop(&mut self) {
            self.shutdown_child(true);
        }
    }

    impl VideoToolboxH264Encoder {
        pub fn new(width: u32, height: u32, fps: u32, bitrate_bps: u32) -> Result<Self, String> {
            Self::new_with_codec_and_qp(width, height, fps, bitrate_bps, false, None)
        }

        pub fn new_with_codec(
            width: u32,
            height: u32,
            fps: u32,
            bitrate_bps: u32,
            prefer_hevc: bool,
        ) -> Result<Self, String> {
            Self::new_with_codec_and_qp(width, height, fps, bitrate_bps, prefer_hevc, None)
        }

        pub fn new_with_codec_and_qp(
            width: u32,
            height: u32,
            fps: u32,
            bitrate_bps: u32,
            prefer_hevc: bool,
            _explicit_qp: Option<(u8, u8)>,
        ) -> Result<Self, String> {
            let probe = probe_linux_ffmpeg_encoders();
            let codec = if prefer_hevc {
                probe.hevc_codec.or(probe.h264_codec)
            } else {
                probe.h264_codec
            }
            .ok_or_else(|| "No working ffmpeg H.264/HEVC encoder found on Linux".to_owned())?;

            let even_w = (width & !1).clamp(16, 4096);
            let even_h = (height & !1).clamp(16, 4096);
            let eff_fps = fps.clamp(5, 144);
            let eff_bps = bitrate_bps.clamp(150_000, 60_000_000);
            let shared = Arc::new((
                Mutex::new(OutputQueueState {
                    queue: VecDeque::with_capacity(OUTPUT_QUEUE_CAP),
                    eof: false,
                }),
                Condvar::new(),
            ));
            let (child, stdin, reader_thread) =
                spawn_ffmpeg_child(codec, even_w, even_h, eff_fps, eff_bps, &shared)?;
            let nv12_len = (even_w as usize) * (even_h as usize) * 3 / 2;

            Ok(Self {
                codec,
                width: even_w,
                height: even_h,
                fps: eff_fps,
                bitrate_bps: eff_bps,
                applied_bitrate_bps: eff_bps,
                child: Some(child),
                stdin: Some(stdin),
                reader_thread: Some(reader_thread),
                shared,
                nv12_scratch: vec![0u8; nv12_len],
                frames_sent: 0,
                empty_streak: 0,
                last_restarted_at: Instant::now(),
            })
        }

        pub fn supports_hevc() -> bool {
            probe_linux_ffmpeg_encoders().hevc_codec.is_some()
        }

        pub fn is_hevc(&self) -> bool {
            self.codec.is_hevc()
        }

        pub fn is_hardware_accelerated(&self) -> bool {
            self.codec.is_hardware_accelerated()
        }

        pub fn dimensions(&self) -> (u32, u32) {
            (self.width, self.height)
        }

        pub fn bitrate_bps(&self) -> u32 {
            self.bitrate_bps
        }

        pub fn set_bitrate(&mut self, bitrate_bps: u32) {
            self.bitrate_bps = bitrate_bps.clamp(150_000, 60_000_000);
        }

        pub fn set_fps(&mut self, fps: u32) {
            self.fps = fps.clamp(5, 144);
        }

        pub fn set_quality_bounds(&mut self, _qp_min: u8, _qp_max: u8) {}

        pub fn encode_iosurface(
            &mut self,
            _surface_id: u32,
            _force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            Err("IOSurface zero-copy encode is macOS-only".into())
        }

        pub fn encode_iosurface_scaled(
            &mut self,
            _surface_id: u32,
            _max_short_edge_px: u32,
            _force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            Err("IOSurface zero-copy encode is macOS-only".into())
        }

        pub fn take_pending_output(&mut self) -> Option<(Vec<u8>, bool, u32, u32)> {
            self.shared
                .0
                .lock()
                .ok()
                .and_then(|mut st| st.queue.pop_front())
        }

        #[allow(clippy::type_complexity)]
        pub fn poll_pending_outputs(
            &mut self,
        ) -> Result<Option<(Vec<u8>, bool, u32, u32)>, String> {
            if let Some(au) = self.take_pending_output() {
                self.empty_streak = 0;
                return Ok(Some(au));
            }
            let eof = self
                .shared
                .0
                .lock()
                .map(|st| st.eof && st.queue.is_empty())
                .unwrap_or(false);
            if eof && self.frames_sent > 0 {
                return Err("ffmpeg encoder child exited unexpectedly".into());
            }
            Ok(None)
        }

        pub fn encode_rgba(
            &mut self,
            rgba: &[u8],
            src_w: u32,
            src_h: u32,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            self.encode_rgba_scaled(rgba, src_w, src_h, 0, force_keyframe)
        }

        pub fn encode_rgba_scaled(
            &mut self,
            rgba: &[u8],
            src_w: u32,
            src_h: u32,
            max_short_edge_px: u32,
            force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            let sw = src_w as usize;
            let sh = src_h as usize;
            if !(2..=32_768).contains(&sw) || !(2..=32_768).contains(&sh) {
                return Err("RGBA source dimensions out of supported 2..=32768 range".into());
            }
            let needed = sw
                .checked_mul(4)
                .and_then(|st| st.checked_mul(sh))
                .ok_or_else(|| "RGBA source buffer size overflow".to_owned())?;
            if rgba.len() < needed {
                return Err("RGBA frame shorter than expected dimensions".into());
            }

            let (dst_w, dst_h) = super::compute_scaled_even_dims(src_w, src_h, max_short_edge_px);
            let bitrate_changed_significantly = (u64::from(
                self.bitrate_bps.abs_diff(self.applied_bitrate_bps),
            ) * 100)
                >= u64::from(self.applied_bitrate_bps.max(1)) * 35
                && self.last_restarted_at.elapsed() >= BITRATE_REINIT_DEBOUNCE;
            let child_eof = self
                .shared
                .0
                .lock()
                .map(|st| st.eof)
                .unwrap_or(self.stdin.is_none());

            if dst_w != self.width
                || dst_h != self.height
                || (force_keyframe && self.frames_sent > 0)
                || bitrate_changed_significantly
                || self.stdin.is_none()
                || child_eof
            {
                self.restart_child(dst_w, dst_h, force_keyframe || dst_w != self.width || dst_h != self.height)?;
            }

            let nv12_len = (dst_w as usize) * (dst_h as usize) * 3 / 2;
            if self.nv12_scratch.len() != nv12_len {
                self.nv12_scratch.resize(nv12_len, 0);
            }
            super::rgba_to_nv12_scaled_into_slice(
                rgba,
                src_w,
                src_h,
                dst_w,
                dst_h,
                &mut self.nv12_scratch,
            )?;

            let write_res = match self.stdin.as_mut() {
                Some(stdin) => stdin.write_all(&self.nv12_scratch),
                None => Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "ffmpeg stdin closed",
                )),
            };
            if write_res.is_err() {
                self.restart_child(dst_w, dst_h, true)?;
                let stdin = self
                    .stdin
                    .as_mut()
                    .ok_or_else(|| "ffmpeg stdin closed after restart".to_owned())?;
                stdin
                    .write_all(&self.nv12_scratch)
                    .map_err(|e| format!("ffmpeg stdin write failed after restart: {e}"))?;
            }

            let expect_idr = self.frames_sent == 0 || force_keyframe;
            self.frames_sent = self.frames_sent.saturating_add(1);
            let wait_budget = if expect_idr {
                Duration::from_millis(120)
            } else {
                Duration::from_millis(15)
            };

            let deadline = Instant::now() + wait_budget;
            let mut guard = self
                .shared
                .0
                .lock()
                .map_err(|_| "ffmpeg output queue lock poisoned".to_owned())?;
            loop {
                if let Some(au) = guard.queue.pop_front() {
                    self.empty_streak = 0;
                    return Ok(au);
                }
                if guard.eof {
                    return Err("ffmpeg encoder closed output before producing frame".into());
                }
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    break;
                }
                let (next_guard, wait_res) = self
                    .shared
                    .1
                    .wait_timeout(guard, rem)
                    .map_err(|_| "ffmpeg output condvar poisoned".to_owned())?;
                guard = next_guard;
                if let Some(au) = guard.queue.pop_front() {
                    self.empty_streak = 0;
                    return Ok(au);
                }
                if wait_res.timed_out() {
                    break;
                }
            }
            drop(guard);

            self.empty_streak = self.empty_streak.saturating_add(1);
            if self.empty_streak >= 24 {
                return Err("Linux ffmpeg encoder produced 24 consecutive empty polls".into());
            }
            Ok((Vec::new(), false, self.width, self.height))
        }

        fn shutdown_child(&mut self, clear_queue: bool) {
            drop(self.stdin.take());
            if let Some(mut child) = self.child.take() {
                if child.try_wait().ok().flatten().is_none() {
                    let _ = child.kill();
                }
                let _ = child.wait();
            }
            if let Some(h) = self.reader_thread.take() {
                let _ = h.join();
            }
            if clear_queue && let Ok(mut st) = self.shared.0.lock() {
                st.queue.clear();
            }
        }

        fn restart_child(
            &mut self,
            width: u32,
            height: u32,
            clear_queue: bool,
        ) -> Result<(), String> {
            self.shutdown_child(clear_queue);
            let (child, stdin, reader_thread) = spawn_ffmpeg_child(
                self.codec,
                width,
                height,
                self.fps,
                self.bitrate_bps,
                &self.shared,
            )?;
            self.width = width;
            self.height = height;
            self.applied_bitrate_bps = self.bitrate_bps;
            self.child = Some(child);
            self.stdin = Some(stdin);
            self.reader_thread = Some(reader_thread);
            self.frames_sent = 0;
            self.empty_streak = 0;
            self.last_restarted_at = Instant::now();
            Ok(())
        }
    }
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux"
)))]
mod stub_vt {
    pub struct VideoToolboxH264Encoder;

    impl VideoToolboxH264Encoder {
        pub fn new(_width: u32, _height: u32, _fps: u32, _bitrate_bps: u32) -> Result<Self, String> {
            Err("Hardware H.264 encoder is only available on macOS/Windows hosts".into())
        }

        pub fn new_with_codec(
            _width: u32,
            _height: u32,
            _fps: u32,
            _bitrate_bps: u32,
            _prefer_hevc: bool,
        ) -> Result<Self, String> {
            Err("Hardware H.264/HEVC encoder is only available on macOS/Windows hosts".into())
        }

        pub fn new_with_codec_and_qp(
            _width: u32,
            _height: u32,
            _fps: u32,
            _bitrate_bps: u32,
            _prefer_hevc: bool,
            _explicit_qp: Option<(u8, u8)>,
        ) -> Result<Self, String> {
            Err("Hardware H.264/HEVC encoder is only available on macOS/Windows hosts".into())
        }

        pub const fn supports_hevc() -> bool {
            false
        }

        pub fn is_hevc(&self) -> bool {
            false
        }

        pub fn is_hardware_accelerated(&self) -> bool {
            false
        }

        pub fn dimensions(&self) -> (u32, u32) {
            (0, 0)
        }

        pub fn bitrate_bps(&self) -> u32 {
            0
        }

        pub fn set_bitrate(&mut self, _bitrate_bps: u32) {}

        pub fn set_fps(&mut self, _fps: u32) {}

        pub fn set_quality_bounds(&mut self, _qp_min: u8, _qp_max: u8) {}

        pub fn encode_iosurface(
            &mut self,
            _surface_id: u32,
            _force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            Err("Hardware H.264 encoder is only available on macOS/Windows hosts".into())
        }

        pub fn encode_iosurface_scaled(
            &mut self,
            _surface_id: u32,
            _max_short_edge_px: u32,
            _force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            Err("Hardware H.264 encoder is only available on macOS/Windows hosts".into())
        }

        pub fn take_pending_output(&mut self) -> Option<(Vec<u8>, bool, u32, u32)> {
            None
        }

        #[allow(clippy::type_complexity)]
        pub fn poll_pending_outputs(
            &mut self,
        ) -> Result<Option<(Vec<u8>, bool, u32, u32)>, String> {
            Ok(self.take_pending_output())
        }

        pub fn encode_rgba(
            &mut self,
            _rgba: &[u8],
            _src_w: u32,
            _src_h: u32,
            _force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            Err("Hardware H.264 encoder is only available on macOS/Windows hosts".into())
        }

        pub fn encode_rgba_scaled(
            &mut self,
            _rgba: &[u8],
            _src_w: u32,
            _src_h: u32,
            _max_short_edge_px: u32,
            _force_keyframe: bool,
        ) -> Result<(Vec<u8>, bool, u32, u32), String> {
            Err("Hardware H.264 encoder is only available on macOS/Windows hosts".into())
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use macos_vt::VideoToolboxH264Encoder;
#[cfg(target_os = "windows")]
pub use win_mf::VideoToolboxH264Encoder;
#[cfg(target_os = "linux")]
pub use linux_hw::VideoToolboxH264Encoder;
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux"
)))]
pub use stub_vt::VideoToolboxH264Encoder;

#[cfg(test)]
mod cross_platform_h264_tests {
    use super::*;

    #[test]
    fn rgba_to_nv12_converts_luma_and_chroma_planes_cleanly() {
        let (w, h) = (4u32, 4u32);
        // Pure red RGBA pixels: [255, 0, 0, 255]
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            rgba.extend_from_slice(&[255, 0, 0, 255]);
        }
        let mut nv12 = Vec::new();
        rgba_to_nv12(&rgba, w, w, h, &mut nv12).unwrap();
        assert_eq!(nv12.len(), (w * h * 3 / 2) as usize);
        // BT.709 studio red: Y ~= 63, U ~= 102, V ~= 240
        assert!((nv12[0] as i32 - 63).abs() <= 2);
        assert!((nv12[16] as i32 - 102).abs() <= 2);
        assert!((nv12[17] as i32 - 240).abs() <= 2);

        // Single-pass scaled 8x8 -> 4x4 conversion with zero intermediate RGBA buffer
        let mut rgba_8 = Vec::with_capacity(8 * 8 * 4);
        for _ in 0..64 {
            rgba_8.extend_from_slice(&[255, 0, 0, 255]);
        }
        let mut scaled_nv12 = vec![0u8; 4 * 4 * 3 / 2];
        rgba_to_nv12_scaled_into_slice(&rgba_8, 8, 8, 4, 4, &mut scaled_nv12).unwrap();
        assert!((scaled_nv12[0] as i32 - 63).abs() <= 2);
        assert!((scaled_nv12[16] as i32 - 102).abs() <= 2);
        assert!((scaled_nv12[17] as i32 - 240).abs() <= 2);
    }

    #[test]
    fn compute_scaled_even_dims_bounds_ultrawide_within_level_42_box() {
        // 21.6:10 ultrawide virtual display (`2772x1280`) capped at 1080p box -> `1920x886`
        assert_eq!(compute_scaled_even_dims(2772, 1280, 1080), (1920, 886));
        // Native `0` preserves full even resolution for `Ultra` preset up to 4096-px silicon limit
        assert_eq!(compute_scaled_even_dims(2772, 1280, 0), (2772, 1280));
        assert_eq!(compute_scaled_even_dims(3840, 2160, 0), (3840, 2160));
        // 32:9 super-ultrawide (`5120x1440`) capped at 1080p -> `1920x540` (`4,080 <= 8,192` MBs)
        let (uw_w, uw_h) = compute_scaled_even_dims(5120, 1440, 1080);
        assert_eq!((uw_w, uw_h), (1920, 540));
        assert!(uw_w.div_ceil(16) * uw_h.div_ceil(16) <= 8_192);
        // 32:9 super-ultrawide (`5120x1440`) in `0` (`Ultra`) mode clamps cleanly to `4096x1152`
        assert_eq!(compute_scaled_even_dims(5120, 1440, 0), (4096, 1152));
        // `1088` short-edge ceiling still enforces Level 4.2 (`<= 8,192` macroblocks)
        let (l42_w, l42_h) = compute_scaled_even_dims(3840, 2160, 1088);
        assert!(l42_w.div_ceil(16) * l42_h.div_ceil(16) <= 8_192);
        // Standard 16:9 2K (`2560x1440`) capped at 1080p -> `1920x1080`
        assert_eq!(compute_scaled_even_dims(2560, 1440, 1080), (1920, 1080));
        // Portrait mobile (`1080x2400`) capped at 1080p -> `864x1920`
        assert_eq!(compute_scaled_even_dims(1080, 2400, 1080), (864, 1920));
        // Level 5.0/5.1/5.2 2K/2.5K/4K preservation (`short_cap > 1088`):
        // 16:10 2.5K WQXGA (`2560x1600`), 21:9 2K ultrawide (`3440x1440`), 20:9 2K (`3200x1440`), and 4K (`3840x2160`)
        assert_eq!(compute_scaled_even_dims(2560, 1600, 1440), (2560, 1600));
        assert_eq!(compute_scaled_even_dims(3440, 1440, 1440), (3440, 1440));
        assert_eq!(compute_scaled_even_dims(3200, 1440, 1440), (3200, 1440));
        assert_eq!(compute_scaled_even_dims(3840, 2160, 2160), (3840, 2160));
        // Tiny/zero/odd & u32::MAX inputs never panic or underflow 16x16
        assert_eq!(compute_scaled_even_dims(0, 0, 0), (16, 16));
        assert_eq!(compute_scaled_even_dims(1, 15, 1080), (16, 16));
        assert_eq!(compute_scaled_even_dims(17, 19, 0), (16, 18));
        let (max_w, max_h) = compute_scaled_even_dims(u32::MAX, u32::MAX, u32::MAX);
        assert_eq!((max_w, max_h), (4096, 4096));
    }

    #[test]
    fn rgba_bilinear_groups_match_center_samples_across_resolution_changes() {
        let mut scaler = RgbaBilinearRowScaler::new();
        // Reuse larger scratch rows, including for a near miss with the same
        // output width. Only the current source width determines the phases.
        for (sw, sh, dw, dh) in [
            (96, 36, 64, 24),
            (95, 36, 64, 24),
            (80, 32, 60, 24),
            (72, 31, 54, 28),
            (60, 31, 40, 23),
        ] {
            let mut src = vec![0u8; sw * sh * 4];
            for (i, byte) in src.iter_mut().enumerate() {
                *byte = ((i * 73) ^ (i >> 3) ^ (i >> 7)) as u8;
            }
            let mut dst = vec![0u8; dw * dh * 4];
            scaler.scale_rows_into(
                (sw as u32, sh as u32),
                (dw as u32, dh as u32),
                &mut dst,
                |y, row| row.copy_from_slice(&src[y * sw * 4..(y + 1) * sw * 4]),
            );
            for (i, out) in dst.as_chunks::<4>().0.iter().enumerate() {
                let (x0, x1, wx) = bilinear_center_sample_coord(i % dw, sw, dw);
                let (y0, y1, wy) = bilinear_center_sample_coord(i / dw, sh, dh);
                for (c, &actual) in out[..3].iter().enumerate() {
                    let sample = |x: usize, y: usize| u32::from(src[(y * sw + x) * 4 + c]);
                    let sum = sample(x0, y0) * (256 - wx) * (256 - wy)
                        + sample(x1, y0) * wx * (256 - wy)
                        + sample(x0, y1) * (256 - wx) * wy
                        + sample(x1, y1) * wx * wy;
                    assert_eq!(actual, ((sum + 32_768) >> 16) as u8);
                }
                assert_eq!(out[3], 255);
            }
        }
    }

    #[test]
    fn rgba_bilinear_row_scaler_preserves_1px_white_lines_from_4k_to_1080p_and_2k() {
        const SRC_W: u32 = 3840;
        const SRC_H: u32 = 2160;
        let mut scaler = RgbaBilinearRowScaler::new();

        for &(dst_w, dst_h) in &[(1920u32, 1080u32), (2560u32, 1440u32)] {
            // Test all 3 modulo-3 phase alignments (`1919, 1920, 1921` and `1079, 1080, 1081`)
            for phase in 0..3usize {
                let line_x = 1919 + phase;
                let line_y = 1079 + phase;
                let mut row_loads = vec![0u32; SRC_H as usize];
                let mut dst = vec![0u8; (dst_w * dst_h * 4) as usize];

                scaler.scale_rows_into((SRC_W, SRC_H), (dst_w, dst_h), &mut dst, |sy, out_row| {
                    row_loads[sy] += 1;
                    if sy == line_y {
                        out_row.fill(255);
                    } else {
                        out_row.fill(0);
                        for px in out_row.as_chunks_mut::<4>().0 {
                            px[3] = 255;
                        }
                        let v_off = line_x * 4;
                        out_row[v_off] = 255;
                        out_row[v_off + 1] = 255;
                        out_row[v_off + 2] = 255;
                    }
                });

                assert!(
                    row_loads.iter().all(|&c| c <= 1),
                    "each 4K source row must be loaded at most once for {dst_w}x{dst_h} (phase={phase})"
                );

                // 1) Every output row `dy` MUST retain the 1px vertical white line (`max_r > 0`)
                for dy in 0..(dst_h as usize) {
                    let row = &dst[dy * (dst_w as usize) * 4..(dy + 1) * (dst_w as usize) * 4];
                    let max_v = row.as_chunks::<4>().0.iter().map(|px| px[0]).max().unwrap_or(0);
                    assert!(
                        max_v >= 64,
                        "1px vertical line at x={line_x} dropped out on row dy={dy} ({SRC_W}x{SRC_H} -> {dst_w}x{dst_h}): max_v={max_v}"
                    );
                }

                // 2) Every output column `dx` MUST retain the 1px horizontal white line (`max_r > 0`)
                let mut best_row_min = 0u8;
                for dy in 0..(dst_h as usize) {
                    let row = &dst[dy * (dst_w as usize) * 4..(dy + 1) * (dst_w as usize) * 4];
                    let row_min = row.as_chunks::<4>().0.iter().map(|px| px[0]).min().unwrap_or(0);
                    best_row_min = best_row_min.max(row_min);
                }
                assert!(
                    best_row_min >= 64,
                    "1px horizontal line at y={line_y} dropped out ({SRC_W}x{SRC_H} -> {dst_w}x{dst_h}): best_row_min={best_row_min}"
                );
            }
        }
    }

    #[test]
    fn nv12_converters_handle_tiny_odd_and_reject_malformed_slices_without_panicking() {
        // Reject `src_w < even_w` (previously risked reading past end of row on small stride)
        let buf_10x16 = vec![128u8; 16 * 16 * 4];
        let mut out = vec![0u8; 16 * 16 * 3 / 2];
        assert!(rgba_to_nv12_into_slice(&buf_10x16, 10, 16, 16, &mut out).is_err());

        let mut vec_out = Vec::new();
        assert!(rgba_to_nv12(&[], 4, u32::MAX, u32::MAX, &mut vec_out).is_err());
        assert!(rgba_to_nv12(&buf_10x16, 16, 15, 16, &mut vec_out).is_err());
        assert!(rgba_to_nv12(&buf_10x16[..64], 16, 16, 16, &mut vec_out).is_err());

        // Odd source dimensions (`17x19`) with even target (`16x18`) crop/stride-step cleanly
        let odd_rgba = vec![200u8; 17 * 19 * 4];
        let mut odd_nv12 = vec![0u8; 16 * 18 * 3 / 2];
        rgba_to_nv12_scaled_into_slice(&odd_rgba, 17, 19, 16, 16, &mut odd_nv12[..16 * 16 * 3 / 2])
            .unwrap();
        rgba_to_nv12_into_slice(&odd_rgba, 17, 16, 18, &mut odd_nv12).unwrap();

        // Tiny `2x2 -> 16x16` upscale succeeds with zero out-of-bounds reads
        let tiny_rgba = vec![90u8; 2 * 2 * 4];
        let mut up_nv12 = vec![0u8; 16 * 16 * 3 / 2];
        rgba_to_nv12_scaled_into_slice(&tiny_rgba, 2, 2, 16, 16, &mut up_nv12).unwrap();

        // `0x0` / `1x1` / odd `dst` / short `out_nv12` return clean `Err` without panicking
        assert!(rgba_to_nv12_scaled_into_slice(&tiny_rgba, 1, 2, 16, 16, &mut up_nv12).is_err());
        assert!(rgba_to_nv12_scaled_into_slice(&odd_rgba, 17, 19, 15, 16, &mut up_nv12).is_err());
        assert!(rgba_to_nv12_scaled_into_slice(&tiny_rgba, 2, 2, 16, 16, &mut up_nv12[..10]).is_err());

        // Multi-band odd-source HD downscale (`1921x1081 -> 1280x720`)
        let hd_odd_rgba = vec![140u8; 1921 * 1081 * 4];
        let mut hd_nv12 = vec![0u8; 1280 * 720 * 3 / 2];
        rgba_to_nv12_scaled_into_slice(&hd_odd_rgba, 1921, 1081, 1280, 720, &mut hd_nv12).unwrap();
    }

    #[test]
    fn normalize_mf_annex_b_caches_sps_pps_and_prepends_to_idr() {
        let mut sps = Vec::new();
        let mut pps = Vec::new();
        // First buffer has SPS(7) + PPS(8) + IDR(5) with 3-byte and 4-byte start codes
        let first = [
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1f, // SPS
            0, 0, 1, 0x68, 0xce, 0x3c, 0x80, // PPS
            0, 0, 0, 1, 0x65, 0x88, 0x84, // IDR
        ];
        let (out1, idr1) = normalize_mf_h264_annex_b(&first, &mut sps, &mut pps).unwrap();
        assert!(idr1);
        assert_eq!(sps, vec![0x67, 0x42, 0x00, 0x1f]);
        assert_eq!(pps, vec![0x68, 0xce, 0x3c, 0x80]);
        assert!(out1.starts_with(&[0, 0, 0, 1, 0x67]));

        // Subsequent P-frame (NAL 1) must NOT be marked IDR
        let p_raw = [0, 0, 0, 1, 0x41, 0x9a, 0x22];
        let (_, idr2) = normalize_mf_h264_annex_b(&p_raw, &mut sps, &mut pps).unwrap();
        assert!(!idr2);

        // Subsequent bare IDR without inline SPS/PPS gets cached SPS+PPS prepended automatically
        let bare_idr = [0, 0, 0, 1, 0x65, 0x11, 0x22];
        let (out3, idr3) = normalize_mf_h264_annex_b(&bare_idr, &mut sps, &mut pps).unwrap();
        assert!(idr3);
        assert!(out3.starts_with(&[0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1f, 0, 0, 0, 1, 0x68]));
    }

    #[test]
    fn normalize_mf_annex_b_handles_hw_mft_midstream_aud_sei_idr_and_clean_point_without_headers() {
        let mut sps = Vec::new();
        let mut pps = Vec::new();
        // Out-of-band `MF_MT_MPEG_SEQUENCE_HEADER` blob with trailing 0x00 padding (QSV / NVENC)
        let seq_hdr_blob = [
            0, 0, 0, 1, 0x67, 0x64, 0x00, 0x28, 0x00, 0x00, // SPS + trailing 0s
            0, 0, 0, 1, 0x68, 0xee, 0x3c, 0xb0, 0x00, // PPS + trailing 0
        ];
        extract_sps_pps_from_annex_b(&seq_hdr_blob, &mut sps, &mut pps);
        assert_eq!(sps, vec![0x67, 0x64, 0x00, 0x28]);
        assert_eq!(pps, vec![0x68, 0xee, 0x3c, 0xb0]);

        // Mid-stream `CODECAPI_AVEncVideoForceKeyFrame` output with AUD(9) + SEI(6) + IDR(5) and NO inline SPS/PPS:
        // AUD(9) must remain strictly first per ITU-T H.264 §7.4.1.2.3, followed by SPS(7) -> PPS(8) -> SEI(6) -> IDR(5).
        let hw_forced_idr = [
            0, 0, 0, 1, 0x09, 0xf0, // AUD (NAL 9)
            0, 0, 0, 1, 0x06, 0x05, 0x01, 0xaa, // SEI (NAL 6)
            0, 0, 0, 1, 0x65, 0x88, 0x80, // IDR (NAL 5)
        ];
        let (out_aud_idr, is_kf1) =
            normalize_mf_h264_annex_b_with_clean_point(&hw_forced_idr, &mut sps, &mut pps, false)
                .unwrap();
        assert!(is_kf1);
        assert_eq!(
            out_aud_idr,
            vec![
                0, 0, 0, 1, 0x09, 0xf0, // AUD first
                0, 0, 0, 1, 0x67, 0x64, 0x00, 0x28, // Cached SPS
                0, 0, 0, 1, 0x68, 0xee, 0x3c, 0xb0, // Cached PPS
                0, 0, 0, 1, 0x06, 0x05, 0x01, 0xaa, // SEI
                0, 0, 0, 1, 0x65, 0x88, 0x80, // IDR
            ]
        );

        // Hardware MFT recovery Intra slice (`NAL 1`) flagged via `MFSampleExtension_CleanPoint = 1`
        let clean_point_i_slice = [0, 0, 0, 1, 0x41, 0x9a, 0x55];
        let (out_cp, is_kf2) = normalize_mf_h264_annex_b_with_clean_point(
            &clean_point_i_slice,
            &mut sps,
            &mut pps,
            true,
        )
        .unwrap();
        assert!(is_kf2);
        assert_eq!(
            out_cp,
            vec![
                0, 0, 0, 1, 0x67, 0x64, 0x00, 0x28, // Cached SPS
                0, 0, 0, 1, 0x68, 0xee, 0x3c, 0xb0, // Cached PPS
                0, 0, 0, 1, 0x41, 0x9a, 0x55, // Recovery Intra slice
            ]
        );
    }

    #[test]
    fn win_mft_ceilings_distinguish_true_cpu_mft_from_sync_hw_mft() {
        // Synchronous hardware MFT (`is_sw_cpu_mft == false`): full 144 FPS and 60 Mbps headroom,
        // no 1080p CPU dimension clamping.
        assert_eq!(
            compute_win_mft_ceilings(false, 144, 50_000_000),
            (144, 144, 50_000_000)
        );
        assert_eq!(
            compute_win_mft_ceilings(false, 120, 80_000_000),
            (120, 120, 60_000_000)
        );

        // True CPU MFT (`CLSID_CMS_H264_ENCODER_MFT`, `is_sw_cpu_mft == true`):
        // manual FPS raised to 60 (`15..=60` nominal init, `1..=60` runtime) and bitrate to 20 Mbps,
        // while keeping `<= 1920x1080` dimension safety clamp (`<= 1280x720` when 720p-capped).
        assert_eq!(
            compute_win_mft_ceilings(true, 120, 45_000_000),
            (60, 60, 20_000_000)
        );
        assert_eq!(
            compute_win_mft_ceilings(true, 10, 16_000_000),
            (15, 10, 16_000_000)
        );
        assert_eq!(clamp_win_cpu_mft_dims(3840, 2160, false), (1920, 1080));
        assert_eq!(clamp_win_cpu_mft_dims(2560, 1440, true), (1280, 720));

        // Original clarity mode (`allow_native_2k == true`) preserves 2560x1440 & 2560x1600 1:1
        // unscaled, relaxes CPU QP floor to 12, and opens 32 Mbps bitrate allowance.
        assert_eq!(
            clamp_win_cpu_mft_dims_for_mode(2560, 1440, false, true),
            (2560, 1440)
        );
        assert_eq!(
            clamp_win_cpu_mft_dims_for_mode(2560, 1600, false, true),
            (2560, 1600)
        );
        assert_eq!(
            compute_win_mft_ceilings_for_mode(true, true, 60, 32_000_000),
            (60, 60, 32_000_000)
        );
        assert_eq!(effective_win_cpu_qp_min(10, false, Some((10, 22))), 12);
        assert_eq!(effective_win_cpu_qp_min(10, false, Some((12, 29))), 18);
        assert_eq!(effective_win_cpu_qp_min(10, false, Some((15, 32))), 18);
    }

    #[test]
    fn calc_h264_q_values_clamps_high_motion_blur_and_scales_with_bitrate() {
        let (qmin_low, qmax_low, qual_low) = calc_h264_q_values(1920, 1080, 600_000);
        let (qmin_mid, qmax_mid, qual_mid) = calc_h264_q_values(1920, 1080, 6_000_000);
        let (qmin_hi, qmax_hi, qual_hi) = calc_h264_q_values(1920, 1080, 16_000_000);
        assert!(qmin_hi < qmin_mid && qmin_mid <= qmin_low);
        assert!(qmax_hi < qmax_mid && qmax_mid <= qmax_low);
        assert!(qmax_low <= 44, "QP ceiling must stay <= 44 to prevent QP 51 macroblock soup");
        assert!(qual_hi > qual_mid && qual_mid > qual_low);
    }

    #[test]
    fn rgba_to_nv12_handles_odd_tail_widths_and_multi_band_frames() {
        for &(w, h) in &[(18u32, 6u32), (26, 8), (34, 10), (1280, 720)] {
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                px[0] = ((i * 73) & 0xff) as u8;
                px[1] = ((i * 151 + 19) & 0xff) as u8;
                px[2] = ((i * 211 + 83) & 0xff) as u8;
                px[3] = 255;
            }
            let mut nv12 = Vec::new();
            rgba_to_nv12(&rgba, w, w, h, &mut nv12).unwrap();
            assert_eq!(nv12.len(), (w * h * 3 / 2) as usize);

            // Verify against direct scalar reference across entire frame
            let ew = w as usize;
            let eh = h as usize;
            let mut ref_nv12 = vec![0u8; ew * eh * 3 / 2];
            let (ref_y, ref_uv) = ref_nv12.split_at_mut(ew * eh);
            for py in (0..eh).step_by(2) {
                let r0 = &rgba[py * ew * 4..(py + 1) * ew * 4];
                let r1 = &rgba[(py + 1) * ew * 4..(py + 2) * ew * 4];
                let (yr0, yr1) = ref_y[py * ew..(py + 2) * ew].split_at_mut(ew);
                let uvr = &mut ref_uv[(py / 2) * ew..(py / 2 + 1) * ew];
                convert_rgba_row_pair_to_nv12_scalar_tail(r0, r1, 0, ew, yr0, yr1, uvr);
            }
            assert_eq!(nv12, ref_nv12, "NV12 mismatch for {w}x{h}");

            #[cfg(target_arch = "x86_64")]
            {
                if std::arch::is_x86_feature_detected!("ssse3") {
                    let mut ssse3_nv12 = vec![0u8; ew * eh * 3 / 2];
                    let (sy, suv) = ssse3_nv12.split_at_mut(ew * eh);
                    unsafe {
                        convert_rgba_band_to_nv12_ssse3(&rgba, ew * 4, ew, 0, sy, suv);
                    }
                    assert_eq!(ssse3_nv12, ref_nv12, "SSSE3 NV12 mismatch for {w}x{h}");
                }
                if std::arch::is_x86_feature_detected!("avx2") {
                    let mut avx2_nv12 = vec![0u8; ew * eh * 3 / 2];
                    let (ay, auv) = avx2_nv12.split_at_mut(ew * eh);
                    unsafe {
                        convert_rgba_band_to_nv12_avx2(&rgba, ew * 4, ew, 0, ay, auv);
                    }
                    assert_eq!(avx2_nv12, ref_nv12, "AVX2 NV12 mismatch for {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn strided_2d_nv12_and_neutral_prefill_eliminate_zero_chroma_green_padding() {
        // Reproduce Issue #8 geometry: 1920x1080 active picture inside a 2048-pitched x 1088-aligned
        // hardware NV12 surface (`cbSize = 3_342_336` bytes > `3_110_400` tightly packed bytes).
        let (w, h) = (1920u32, 1080u32);
        let stride = 2048usize;
        let aligned_cb_size = stride * 1088 * 3 / 2;
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            px[0] = ((i * 37 + 11) & 0xff) as u8;
            px[1] = ((i * 91 + 53) & 0xff) as u8;
            px[2] = ((i * 173 + 129) & 0xff) as u8;
            px[3] = 255;
        }

        let mut tight_ref = vec![0u8; (w as usize) * (h as usize) * 3 / 2];
        rgba_to_nv12_scaled_into_slice(&rgba, w, h, w, h, &mut tight_ref).unwrap();

        let mut pitched_buf = vec![0u8; aligned_cb_size];
        prefill_nv12_buffer_neutral(&mut pitched_buf, stride * (h as usize));
        // Before frame conversion, zero bytes (`0x00`, neon green `U=0, V=0`) must not exist anywhere.
        assert!(
            !pitched_buf.contains(&0u8),
            "neutral NV12 prefill must never leave 0x00 green chroma bytes"
        );

        let mut scratch = Vec::new();
        let total_2d_rows = (h as usize) + (h as usize) / 2;
        let min_span = (total_2d_rows - 1) * stride + (w as usize);
        // Works even when destination slice ends right at the final active pixel of the last UV row!
        rgba_to_nv12_scaled_strided_into_slice(
            &rgba,
            (w, h),
            (w, h),
            stride,
            &mut pitched_buf[..min_span],
            &mut scratch,
        )
        .unwrap();

        let ref_y = &tight_ref[..(w as usize) * (h as usize)];
        let ref_uv = &tight_ref[(w as usize) * (h as usize)..];
        for y in 0..(h as usize) {
            let row_off = y * stride;
            assert_eq!(
                &pitched_buf[row_off..row_off + (w as usize)],
                &ref_y[y * (w as usize)..(y + 1) * (w as usize)],
                "luma row {y} mismatch under 2048 pitch"
            );
            assert!(
                pitched_buf[row_off + (w as usize)..row_off + stride]
                    .iter()
                    .all(|&b| b == 0x10),
                "luma horizontal pitch padding on row {y} must be 0x10 studio black"
            );
        }
        for uv_y in 0..((h as usize) / 2) {
            let row_off = ((h as usize) + uv_y) * stride;
            assert_eq!(
                &pitched_buf[row_off..row_off + (w as usize)],
                &ref_uv[uv_y * (w as usize)..(uv_y + 1) * (w as usize)],
                "UV row {uv_y} mismatch under 2048 pitch"
            );
            if uv_y + 1 < (h as usize) / 2 {
                assert!(
                    pitched_buf[row_off + (w as usize)..row_off + stride]
                        .iter()
                        .all(|&b| b == 0x80),
                    "UV horizontal pitch padding on row {uv_y} must be 0x80 neutral chroma"
                );
            }
        }
        // Tail padding rows (`1080..1088` alignment tail up to `cbSize`) stay neutral `0x80`, never `0x00`!
        assert!(
            pitched_buf[total_2d_rows * stride..]
                .iter()
                .all(|&b| b == 0x80),
            "tail bytes beyond active UV rows must remain 0x80 neutral chroma"
        );
    }

    #[test]
    fn h264_multi_slice_continuation_detection_and_coalescing_preserve_full_access_unit() {
        let mut sps_cache = Vec::new();
        let mut pps_cache = Vec::new();

        // Slice 0: SPS (NAL 7) + PPS (NAL 8) + IDR Slice 0 (`0x65`, `first_mb_in_slice = 0` -> MSB `1` = `0x88`)
        let idr_slice0 = [
            0, 0, 0, 1, 0x67, 0x64, 0x00, 0x28, 0, 0, 0, 1, 0x68, 0xee, 0x3c, 0x80, 0, 0, 0, 1,
            0x65, 0x88, 0x84, 0x21,
        ];
        // Continuation IDR Slice 1 (`0x65`, `first_mb_in_slice > 0` -> leading `0` bits in ue(v) = `0x04`)
        let idr_slice1 = [0, 0, 0, 1, 0x65, 0x04, 0x11, 0x22, 0x33];

        assert!(
            !h264_annex_b_is_continuation_slice(&idr_slice0),
            "first slice with SPS/PPS and first_mb_in_slice==0 must not be treated as continuation"
        );
        assert!(
            h264_annex_b_is_continuation_slice(&idr_slice1),
            "second IDR slice with first_mb_in_slice>0 must be detected as continuation"
        );

        let (mut au, is_kf) =
            normalize_mf_h264_annex_b_with_clean_point(&idr_slice0, &mut sps_cache, &mut pps_cache, true)
                .unwrap();
        assert!(is_kf);
        assert!(append_h264_continuation_slices_annex_b(&mut au, &idr_slice1));

        let spans = parse_annex_b_nal_spans(&au);
        let nal_types: Vec<u8> = spans.iter().map(|&(_, _, nt)| nt).collect();
        // Exactly one SPS, one PPS, followed by BOTH IDR slices in order!
        assert_eq!(nal_types, vec![7, 8, 5, 5]);

        // P-frame Slice 0 (`first_mb_in_slice == 0` -> `0x9a`) vs P-frame Slice 1 (`first_mb_in_slice > 0` -> `0x02`)
        let p_slice0 = [0, 0, 0, 1, 0x41, 0x9a, 0x55];
        let p_slice1 = [0, 0, 1, 0x41, 0x02, 0x66, 0x77];
        assert!(!h264_annex_b_is_continuation_slice(&p_slice0));
        assert!(h264_annex_b_is_continuation_slice(&p_slice1));

        // Mid-NAL continuation without start codes (`MFT_OUTPUT_STATUS_INCOMPLETE` split inside a slice)
        // must append raw bytes directly rather than dropping them.
        let mut mid_nal_au = p_slice0.to_vec();
        assert!(append_h264_continuation_slices_annex_b(&mut mid_nal_au, &[0xaa, 0xbb, 0xcc]));
        assert_eq!(mid_nal_au, vec![0, 0, 0, 1, 0x41, 0x9a, 0x55, 0xaa, 0xbb, 0xcc]);
    }

    #[test]
    fn win_mft_frame_plan_clamps_gpu_less_2k_without_reinit_storm() {
        // GPU-less SW MFT running at clamped 1920x1080 on a 2560x1440 monitor (`prefer_hw_now=true`,
        // `hw_cooldown_fallback=false`) must clamp consistently and never trigger re-init on frame 1 or 300.
        for fidx in [0i64, 1, 299, 300, 600] {
            let (ew, eh, retry, reinit) = plan_win_mft_frame_encode(
                1920,
                1080,
                true,
                false,
                false,
                false,
                false,
                true,
                fidx,
                2560,
                1440,
            );
            assert_eq!((ew, eh), (1920, 1080));
            assert!(!retry);
            assert!(!reinit, "unexpected reinit on GPU-less SW MFT frame {fidx}");
        }

        // Genuine post-cooldown retry triggers cleanly at frame 300 with unclamped source dims.
        let (rw, rh, retry, reinit) = plan_win_mft_frame_encode(
            1920, 1080, true, false, false, false, true, true, 300, 2560, 1440,
        );
        assert_eq!((rw, rh), (2560, 1440));
        assert!(retry);
        assert!(reinit);
    }

    #[test]
    fn linux_annex_b_splits_aud_and_frame_boundaries_and_detects_keyframes() {
        // 1) H.264 stream with AUD (NAL 9) + SPS (NAL 7) + PPS (NAL 8) + IDR (NAL 5),
        //    followed by a 3-byte start-code AUD + P-frame (NAL 1), and a multi-slice IDR without AUD.
        let mut h264_stream = Vec::new();
        h264_stream.extend_from_slice(&[0, 0, 0, 1, 0x09, 0xf0]); // AUD
        h264_stream.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0xe0, 0x1e]); // SPS
        h264_stream.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80]); // PPS
        h264_stream.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21]); // IDR (first_mb=0)
        h264_stream.extend_from_slice(&[0, 0, 1, 0x09, 0x30]); // 3-byte AUD
        h264_stream.extend_from_slice(&[0, 0, 1, 0x41, 0x9a, 0x55]); // P-slice (first_mb=0)

        let aus = parse_annex_b_aus(&h264_stream, false);
        assert_eq!(aus.len(), 2);
        assert!(aus[0].1, "first H.264 AU with SPS+IDR must be a keyframe");
        assert!(!aus[1].1, "second H.264 AU with P-slice must not be a keyframe");
        assert!(annex_b_au_has_keyframe(&aus[0].0, false));
        assert!(!annex_b_au_has_keyframe(&aus[1].0, false));

        // Frame-boundary split without AUDs, coalescing multi-slice IDR (`first_mb > 0` -> 0x02)
        let mut no_aud_stream = Vec::new();
        no_aud_stream.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0xe0, 0x1e]); // SPS
        no_aud_stream.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x11]); // IDR slice 0
        no_aud_stream.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x02, 0x22]); // IDR slice 1 (continuation)
        no_aud_stream.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x9a, 0x33]); // P frame 1
        no_aud_stream.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x9a, 0x44]); // P frame 2
        let no_aud_aus = parse_annex_b_aus(&no_aud_stream, false);
        assert_eq!(no_aud_aus.len(), 3);
        assert!(no_aud_aus[0].1);
        assert!(!no_aud_aus[1].1);
        assert!(!no_aud_aus[2].1);

        // 2) HEVC stream with AUD (NAL 35 = 0x46), IDR_W_RADL (NAL 19 = 0x26), IDR_N_LP (NAL 20 = 0x28),
        //    and TRAIL_R P-frame (NAL 1 = 0x02).
        let mut hevc_stream = Vec::new();
        hevc_stream.extend_from_slice(&[0, 0, 0, 1, 0x46, 0x01, 0x10]); // HEVC AUD (35)
        hevc_stream.extend_from_slice(&[0, 0, 0, 1, 0x26, 0x01, 0xaf, 0x00]); // IDR_W_RADL (19)
        hevc_stream.extend_from_slice(&[0, 0, 0, 1, 0x46, 0x01, 0x10]); // HEVC AUD (35)
        hevc_stream.extend_from_slice(&[0, 0, 0, 1, 0x02, 0x01, 0xd0, 0x11]); // TRAIL_R (1)
        hevc_stream.extend_from_slice(&[0, 0, 1, 0x46, 0x01, 0x10]); // HEVC AUD (35)
        hevc_stream.extend_from_slice(&[0, 0, 1, 0x28, 0x01, 0xaf, 0x22]); // IDR_N_LP (20)

        let hevc_aus = parse_annex_b_aus(&hevc_stream, true);
        assert_eq!(hevc_aus.len(), 3);
        assert!(hevc_aus[0].1, "HEVC NAL 19 must be detected as keyframe");
        assert!(!hevc_aus[1].1, "HEVC NAL 1 must not be a keyframe");
        assert!(hevc_aus[2].1, "HEVC NAL 20 must be detected as keyframe");

        // 3) Streaming buffer must retain parameter-set-only prefix until VCL arrives
        let mut partial_buf = vec![0, 0, 0, 1, 0x09, 0xf0, 0, 0, 0, 1, 0x67, 0x42, 0xe0, 0x1e];
        assert!(drain_annex_b_aus_from_buf(&mut partial_buf, false, true, false).is_empty());
        assert!(!partial_buf.is_empty());
        partial_buf.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84]);
        let completed = drain_annex_b_aus_from_buf(&mut partial_buf, false, true, false);
        assert_eq!(completed.len(), 1);
        assert!(completed[0].1);
        assert!(partial_buf.is_empty());
    }

    #[test]
    fn linux_ffmpeg_cli_args_enforce_low_latency_and_aud() {
        let nvenc = build_linux_ffmpeg_args(LinuxFfmpegCodec::H264Nvenc, 1920, 1080, 60, 8_000_000);
        for req in [
            "h264_nvenc",
            "-preset",
            "p1",
            "-tune",
            "ull",
            "-rc",
            "cbr",
            "-zerolatency",
            "1",
            "-bf",
            "0",
            "-forced-idr",
            "1",
            "-aud",
            "1",
            "h264",
        ] {
            assert!(nvenc.iter().any(|a| a == req), "missing {req} in {nvenc:?}");
        }

        let hevc_nvenc =
            build_linux_ffmpeg_args(LinuxFfmpegCodec::HevcNvenc, 2560, 1440, 120, 12_000_000);
        assert!(hevc_nvenc.iter().any(|a| a == "hevc_nvenc"));
        assert!(hevc_nvenc.iter().any(|a| a == "hevc"));

        let vaapi = build_linux_ffmpeg_args(LinuxFfmpegCodec::H264Vaapi, 1920, 1080, 60, 6_000_000);
        assert!(vaapi.iter().any(|a| a == "/dev/dri/renderD128"));
        assert!(vaapi.iter().any(|a| a == "format=nv12,hwupload"));
        assert!(vaapi.iter().any(|a| a == "h264_vaapi"));

        let hevc_vaapi =
            build_linux_ffmpeg_args(LinuxFfmpegCodec::HevcVaapi, 1920, 1080, 60, 6_000_000);
        assert!(hevc_vaapi.iter().any(|a| a == "hevc_vaapi"));
        assert!(hevc_vaapi.iter().any(|a| a == "hevc"));

        let qsv = build_linux_ffmpeg_args(LinuxFfmpegCodec::H264Qsv, 1280, 720, 60, 4_000_000);
        assert!(qsv.iter().any(|a| a == "h264_qsv"));
        assert!(qsv.iter().any(|a| a == "-look_ahead"));

        let hevc_qsv =
            build_linux_ffmpeg_args(LinuxFfmpegCodec::HevcQsv, 1280, 720, 60, 4_000_000);
        assert!(hevc_qsv.iter().any(|a| a == "hevc_qsv"));
        assert!(hevc_qsv.iter().any(|a| a == "hevc"));

        let x264 = build_linux_ffmpeg_args(LinuxFfmpegCodec::Libx264, 1280, 720, 30, 3_000_000);
        assert!(x264.iter().any(|a| a == "libx264"));
        assert!(x264.iter().any(|a| a == "ultrafast"));
        assert!(x264.iter().any(|a| a == "zerolatency"));
        assert!(x264.iter().any(|a| a.contains("aud=1")));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn find_nal_types(annex_b: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i + 4 < annex_b.len() {
            if annex_b[i..i + 4] == [0, 0, 0, 1] {
                out.push(annex_b[i + 4] & 0x1f);
                i += 4;
            } else {
                i += 1;
            }
        }
        out
    }

    #[test]
    fn videotoolbox_encodes_annex_b_idr_and_p_frames_with_sps_pps() {
        let (w, h) = (640u32, 360u32);
        let mut enc = VideoToolboxH264Encoder::new(w, h, 60, 1_500_000)
            .expect("Apple Silicon macOS VideoToolbox session should initialize");

        let mut frame = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                frame[idx] = ((x * 255) / w) as u8;
                frame[idx + 1] = ((y * 255) / h) as u8;
                frame[idx + 2] = 64;
                frame[idx + 3] = 255;
            }
        }

        let (idr_bytes, is_key, ew, eh) = enc.encode_rgba(&frame, w, h, true).unwrap();
        assert_eq!((ew, eh), (w, h));
        assert!(is_key, "first frame must be an IDR keyframe");
        let idr_nals = find_nal_types(&idr_bytes);
        assert!(idr_nals.contains(&7), "IDR must include SPS (NAL 7), got {idr_nals:?}");
        assert!(idr_nals.contains(&8), "IDR must include PPS (NAL 8), got {idr_nals:?}");
        assert!(idr_nals.contains(&5), "IDR must include IDR slice (NAL 5), got {idr_nals:?}");

        // Small UI change should encode to a compact P-frame (NAL 1)
        for x in 100..160 {
            let idx = ((100 * w + x) * 4) as usize;
            frame[idx] = 255;
            frame[idx + 1] = 255;
            frame[idx + 2] = 0;
        }
        let (p_bytes, p_key, _, _) = enc.encode_rgba(&frame, w, h, false).unwrap();
        assert!(!p_key, "second frame should be a P-frame");
        let p_nals = find_nal_types(&p_bytes);
        assert!(p_nals.contains(&1), "P-frame must contain non-IDR slice (NAL 1), got {p_nals:?}");
        assert!(
            p_bytes.len() < (w * h * 4) as usize / 20,
            "H.264 P-frame ({} B) should be >20x smaller than raw RGBA",
            p_bytes.len()
        );

        // Dynamic bitrate adjustment + explicit keyframe request must succeed
        enc.set_bitrate(700_000);
        let (idr2, is_key2, _, _) = enc.encode_rgba(&frame, w, h, true).unwrap();
        assert!(is_key2);
        assert!(find_nal_types(&idr2).contains(&5));

        // Odd dimensions (`641x361`) and malformed tiny/short buffers never panic
        let odd_frame = vec![128u8; 641 * 361 * 4];
        let (_, _, ow, oh) = enc.encode_rgba(&odd_frame, 641, 361, true).unwrap();
        assert_eq!((ow, oh), (640, 360));
        assert!(enc.encode_rgba(&[0u8; 4], 1, 1, true).is_err());
        assert!(enc.encode_rgba(&[0u8; 64], 8, 8, true).is_err());
    }
}
