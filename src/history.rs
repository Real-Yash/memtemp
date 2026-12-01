use std::collections::VecDeque;

/// A fixed-size ring buffer of f64 samples used for graphs.
#[derive(Debug, Clone)]
pub struct History {
    data: VecDeque<f64>,
    cap: usize,
}

impl History {
    pub fn new(cap: usize) -> Self {
        Self {
            data: VecDeque::with_capacity(cap),
            cap,
        }
    }

    pub fn push(&mut self, value: f64) {
        if self.data.len() == self.cap {
            self.data.pop_front();
        }
        self.data.push_back(value);
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn last(&self) -> f64 {
        self.data.back().copied().unwrap_or(0.0)
    }

    pub fn max(&self) -> f64 {
        self.data.iter().copied().fold(0.0_f64, f64::max)
    }

    /// Points for a ratatui Chart dataset, x = sample index.
    pub fn points(&self) -> Vec<(f64, f64)> {
        self.data
            .iter()
            .enumerate()
            .map(|(i, v)| (i as f64, *v))
            .collect()
    }

    /// Values quantized into u64 for ratatui Sparkline widgets.
    pub fn spark(&self, scale: f64) -> Vec<u64> {
        self.data
            .iter()
            .map(|v| ((*v * scale).round().max(0.0)) as u64)
            .collect()
    }
}
