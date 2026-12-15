//! The relic detection's second stage: a tiny net (three 3×3 convolutions, a few thousand weights)
//! that looks at the 32×32 square around a relic's spot and says: the plus there (also only partly),
//! the spot in the fog, something over it. It replaces relic_eye.rs' look per picture only – the
//! rules (relics.rs) decide everything else. Trained with tools/relic-net (torch), its weights as
//! JSON; this file does the sums itself (no ONNX runtime: the net is tiny, one thread, < 1 ms).
//!
//! Used only when `relic-net.json` lies in the data folder: until a net beats the rules on recorded
//! games, the rules stay (docs, "Ausbaustufe 2").
use crate::relic_eye::{Look, Map};
use serde_json::Value;

/// The net's input side and the square's half side (a share of the map) – tools/relic-net/patches.py.
pub const NET: usize = 32;

struct Conv {
    cin: usize,
    cout: usize,
    w: Vec<f32>,
    b: Vec<f32>,
}

pub struct Net {
    half: f64,
    convs: [Conv; 3],
    fc_w: Vec<f32>,
    fc_b: Vec<f32>,
}

fn floats(v: &Value) -> Option<Vec<f32>> {
    v.as_array()?
        .iter()
        .map(|x| x.as_f64().map(|f| f as f32))
        .collect()
}

impl Net {
    /// The weights as tools/relic-net/train.py writes them.
    pub fn from_json(text: &str) -> Option<Net> {
        let v: Value = serde_json::from_str(text).ok()?;
        let ch: Vec<usize> = v["channels"]
            .as_array()?
            .iter()
            .filter_map(|c| c.as_u64().map(|c| c as usize))
            .collect();
        let l = v["layers"].as_array()?;
        if ch.len() != 3 || l.len() != 4 {
            return None;
        }
        let conv = |i: usize, cin: usize, cout: usize| -> Option<Conv> {
            let (w, b) = (floats(&l[i]["w"])?, floats(&l[i]["b"])?);
            (w.len() == cout * cin * 9 && b.len() == cout).then_some(Conv { cin, cout, w, b })
        };
        let (fc_w, fc_b) = (floats(&l[3]["w"])?, floats(&l[3]["b"])?);
        if fc_w.len() != 3 * ch[2] || fc_b.len() != 3 {
            return None;
        }
        Some(Net {
            half: v["half"].as_f64().unwrap_or(0.035),
            convs: [
                conv(0, 3, ch[0])?,
                conv(1, ch[0], ch[1])?,
                conv(2, ch[1], ch[2])?,
            ],
            fc_w,
            fc_b,
        })
    }

    /// The net in the data folder, if one lies there.
    pub fn load() -> Option<Net> {
        // (the replay tests: RS_NET = a net file to try)
        #[cfg(test)]
        if let Some(f) = std::env::var_os("RS_NET") {
            return Net::from_json(&std::fs::read_to_string(f).ok()?);
        }
        let dir = crate::DATA.get()?;
        Net::from_json(&std::fs::read_to_string(dir.join("relic-net.json")).ok()?)
    }

    /// The three probabilities for a square (channels first: R, G, B, each NET×NET, 0..1).
    pub fn run(&self, x: &[f32]) -> [f32; 3] {
        let mut a = x.to_vec();
        let mut side = NET;
        for (i, c) in self.convs.iter().enumerate() {
            a = conv3(&a, side, c);
            if i < 2 {
                a = pool2(&a, side, c.cout);
                side /= 2;
            }
        }
        // the mean over the last map, then the three answers
        let c3 = self.convs[2].cout;
        let n = (side * side) as f32;
        let mean: Vec<f32> = (0..c3)
            .map(|c| {
                a[c * side * side..(c + 1) * side * side]
                    .iter()
                    .sum::<f32>()
                    / n
            })
            .collect();
        let mut out = [0f32; 3];
        for (k, o) in out.iter_mut().enumerate() {
            let z = self.fc_b[k]
                + (0..c3)
                    .map(|c| self.fc_w[k * c3 + c] * mean[c])
                    .sum::<f32>();
            *o = 1.0 / (1.0 + (-z).exp());
        }
        out
    }

    /// One spot of a picture, as relic_eye.rs' look: unsure answers (0.3..0.7) count as covered –
    /// the rules then wait instead of seeing a pickup.
    pub fn look(&self, map: &Map, spot: (f64, f64)) -> Look {
        let p = self.run(&sample(map, spot, self.half));
        let unsure = p.iter().any(|v| (0.3..0.7).contains(v));
        Look {
            plus: p[0] >= 0.5,
            fog: p[1] >= 0.5,
            occ: p[2] >= 0.5 || unsure,
            ping: false,
        }
    }
}

/// A 3×3 convolution with a border of zeros, then ReLU (as torch's Conv2d(padding=1) + relu).
fn conv3(x: &[f32], side: usize, c: &Conv) -> Vec<f32> {
    let mut out = vec![0f32; c.cout * side * side];
    for o in 0..c.cout {
        for y in 0..side {
            for xx in 0..side {
                let mut s = c.b[o];
                for i in 0..c.cin {
                    let base = (o * c.cin + i) * 9;
                    for ky in 0..3 {
                        let yy = y as i64 + ky as i64 - 1;
                        if yy < 0 || yy >= side as i64 {
                            continue;
                        }
                        for kx in 0..3 {
                            let xs = xx as i64 + kx as i64 - 1;
                            if xs < 0 || xs >= side as i64 {
                                continue;
                            }
                            s += c.w[base + ky * 3 + kx]
                                * x[(i * side + yy as usize) * side + xs as usize];
                        }
                    }
                }
                out[(o * side + y) * side + xx] = s.max(0.0);
            }
        }
    }
    out
}

/// 2×2 max pooling.
fn pool2(x: &[f32], side: usize, ch: usize) -> Vec<f32> {
    let h = side / 2;
    let mut out = vec![0f32; ch * h * h];
    for c in 0..ch {
        for y in 0..h {
            for xx in 0..h {
                let at = |dy: usize, dx: usize| x[(c * side + 2 * y + dy) * side + 2 * xx + dx];
                out[(c * h + y) * h + xx] = at(0, 0).max(at(0, 1)).max(at(1, 0)).max(at(1, 1));
            }
        }
    }
    out
}

/// The NET×NET square around a spot, bilinear, the edges clamped – the same sums as
/// tools/relic-net/patches.py `sample`. Channels first, RGB, 0..1.
pub fn sample(map: &Map, (fx, fy): (f64, f64), half: f64) -> Vec<f32> {
    let s = map.size;
    let h = half * s as f64;
    let step = 2.0 * h / NET as f64;
    let at = |v: f64| -> (usize, usize, f32) {
        let v0 = v.floor();
        let f = (v - v0) as f32;
        let c = |i: f64| i.clamp(0.0, (s - 1) as f64) as usize;
        (c(v0), c(v0 + 1.0), f)
    };
    let px = |x: usize, y: usize, ch: usize| -> f32 {
        // BGRA: R is byte 2, G 1, B 0
        f32::from(map.px[(y * s + x) * 4 + 2 - ch])
    };
    let mut out = vec![0f32; 3 * NET * NET];
    for j in 0..NET {
        let (y0, y1, wy) = at(fy * s as f64 - h + (j as f64 + 0.5) * step - 0.5);
        for i in 0..NET {
            let (x0, x1, wx) = at(fx * s as f64 - h + (i as f64 + 0.5) * step - 0.5);
            for ch in 0..3 {
                let top = px(x0, y0, ch) + (px(x1, y0, ch) - px(x0, y0, ch)) * wx;
                let bot = px(x0, y1, ch) + (px(x1, y1, ch) - px(x0, y1, ch)) * wx;
                out[(ch * NET + j) * NET + i] = (top + (bot - top) * wy) / 255.0;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first trained net (tools/relic-net/net-first.json) gives in Rust what it gave in torch for
    /// its check square.
    #[test]
    fn the_sums_match_torch() {
        let text = include_str!("../../tools/relic-net/net-first.json");
        let net = Net::from_json(text).expect("weights");
        let v: Value = serde_json::from_str(text).unwrap();
        // the probe is H × W × RGB bytes; the net wants channels first
        let hwc: Vec<f32> = floats(&v["probe"]["x"]).unwrap();
        let mut x = vec![0f32; 3 * NET * NET];
        for y in 0..NET {
            for xx in 0..NET {
                for c in 0..3 {
                    x[(c * NET + y) * NET + xx] = hwc[(y * NET + xx) * 3 + c] / 255.0;
                }
            }
        }
        let want = floats(&v["probe"]["p"]).unwrap();
        let got = net.run(&x);
        for k in 0..3 {
            assert!((got[k] - want[k]).abs() < 1e-3, "{got:?} vs {want:?}");
        }
    }

    #[test]
    fn a_square_is_sampled_like_the_trainer() {
        // a map whose red rises to the right: the square's middle has the spot's red
        let size = 100;
        let mut px = vec![0u8; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                px[(y * size + x) * 4 + 2] = (x * 2) as u8;
            }
        }
        let m = Map { px: &px, size };
        let sq = sample(&m, (0.5, 0.5), 0.1);
        // 20 px over 32 samples, centred on x = 50: from 40.3 to 59.7, red twice that
        let first = sq[0] * 255.0;
        let last = sq[NET - 1] * 255.0;
        assert!((first - 2.0 * 39.8125).abs() < 0.01, "{first}");
        assert!((last - 2.0 * 59.1875).abs() < 0.01, "{last}");
    }

    #[test]
    fn broken_weights_are_refused() {
        assert!(Net::from_json("{}").is_none());
        assert!(Net::from_json(r#"{"channels":[1,1,1],"layers":[{},{},{},{}]}"#).is_none());
    }
}
