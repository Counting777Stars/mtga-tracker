//! Integral-image and 1D strip helpers for [`super::detect_draft_grid`].

use super::GrayFrame;

pub(super) struct IntegralImage {
    stride: usize,
    width: usize,
    height: usize,
    data: Vec<f64>,
}

impl IntegralImage {
    pub(super) fn from_values(width: usize, height: usize, values: &[f64]) -> Self {
        let stride = width + 1;
        let mut data = vec![0.0; stride * (height + 1)];
        for y in 0..height {
            let mut row_sum = 0.0;
            let src_row = y * width;
            let prev_row = y * stride;
            let cur_row = (y + 1) * stride;
            for x in 0..width {
                row_sum += values[src_row + x];
                data[cur_row + x + 1] = data[prev_row + x + 1] + row_sum;
            }
        }
        Self { stride, width, height, data }
    }

    pub(super) fn rect_mean(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
        let x0 = x0.round().clamp(0.0, self.width as f64) as usize;
        let x1 = x1.round().clamp(0.0, self.width as f64) as usize;
        let y0 = y0.round().clamp(0.0, self.height as f64) as usize;
        let y1 = y1.round().clamp(0.0, self.height as f64) as usize;
        if x1 <= x0 || y1 <= y0 {
            return 0.0;
        }
        let s = self.data[y1 * self.stride + x1]
            - self.data[y0 * self.stride + x1]
            - self.data[y1 * self.stride + x0]
            + self.data[y0 * self.stride + x0];
        s / ((x1 - x0) * (y1 - y0)) as f64
    }

    pub(super) fn strip_x(&self, y0: usize, y1: usize) -> Vec<f64> {
        let h = y1.saturating_sub(y0).max(1) as f64;
        let mut out = Vec::with_capacity(self.width);
        let r0 = y0 * self.stride;
        let r1 = y1 * self.stride;
        for x in 0..self.width {
            let sum = self.data[r1 + x + 1] - self.data[r0 + x + 1] - self.data[r1 + x]
                + self.data[r0 + x];
            out.push(sum / h);
        }
        out
    }

    pub(super) fn strip_y(&self, x0: usize, x1: usize) -> Vec<f64> {
        let w = x1.saturating_sub(x0).max(1) as f64;
        let mut out = Vec::with_capacity(self.height);
        for y in 0..self.height {
            let r0 = y * self.stride;
            let r1 = (y + 1) * self.stride;
            let sum = self.data[r1 + x1] - self.data[r0 + x1] - self.data[r1 + x0]
                + self.data[r0 + x0];
            out.push(sum / w);
        }
        out
    }
}

pub(super) struct Integrals {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) luma: IntegralImage,
    pub(super) gx: IntegralImage,
    pub(super) gy: IntegralImage,
    pub(super) edge: IntegralImage,
}

impl Integrals {
    pub(super) fn build(frame: &GrayFrame) -> Self {
        let width = frame.width as usize;
        let height = frame.height as usize;
        let n = width * height;
        let mut luma = vec![0.0; n];
        let mut gx = vec![0.0; n];
        let mut gy = vec![0.0; n];
        let mut edge = vec![0.0; n];
        for (i, &px) in frame.pixels.iter().enumerate() {
            luma[i] = f64::from(px);
        }
        for y in 0..height {
            let row = y * width;
            for x in 0..width {
                let dx = if x > 0 && x + 1 < width {
                    (luma[row + x + 1] - luma[row + x - 1]).abs() * 0.5
                } else {
                    0.0
                };
                let dy = if y > 0 && y + 1 < height {
                    (luma[(y + 1) * width + x] - luma[(y - 1) * width + x]).abs() * 0.5
                } else {
                    0.0
                };
                gx[row + x] = dx;
                gy[row + x] = dy;
                edge[row + x] = dx + dy;
            }
        }
        Self {
            width,
            height,
            luma: IntegralImage::from_values(width, height, &luma),
            gx: IntegralImage::from_values(width, height, &gx),
            gy: IntegralImage::from_values(width, height, &gy),
            edge: IntegralImage::from_values(width, height, &edge),
        }
    }
}

pub(super) fn prefix_sum(values: &[f64]) -> Vec<f64> {
    let mut prefix = Vec::with_capacity(values.len() + 1);
    prefix.push(0.0);
    let mut acc = 0.0;
    for &v in values {
        acc += v;
        prefix.push(acc);
    }
    prefix
}

pub(super) fn prefix_mean(prefix: &[f64], a: f64, b: f64, limit: usize) -> f64 {
    let a = a.round().clamp(0.0, limit as f64) as usize;
    let b = b.round().clamp(0.0, limit as f64) as usize;
    if b <= a {
        return 0.0;
    }
    (prefix[b] - prefix[a]) / (b - a) as f64
}

pub(super) fn local_max(values: &[f64], pos: f64) -> f64 {
    let center = pos.round() as isize;
    let lo = (center - 1).max(0) as usize;
    let hi = (center + 2).min(values.len() as isize).max(0) as usize;
    values[lo..hi].iter().copied().fold(0.0, f64::max)
}

pub(super) fn roi_luma_std(frame: &GrayFrame) -> f64 {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let x0 = (w as f64 * 0.08) as usize;
    let x1 = (w as f64 * 0.92) as usize;
    let y0 = (h as f64 * 0.12) as usize;
    let y1 = (h as f64 * 0.92) as usize;
    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    let mut count = 0usize;
    for y in y0..y1 {
        let row = y * w;
        for x in x0..x1 {
            let v = f64::from(frame.pixels[row + x]);
            sum += v;
            sum_sq += v * v;
            count += 1;
        }
    }
    if count == 0 {
        return 0.0;
    }
    let mean = sum / count as f64;
    (sum_sq / count as f64 - mean * mean).max(0.0).sqrt()
}
