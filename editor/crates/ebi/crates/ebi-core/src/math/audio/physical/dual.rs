//! Forward derivatives. N=0 compiles the same model down to the playback path.
use std::ops::{Add, Div, Mul, Sub};

#[derive(Clone, Copy, Debug)]
pub(super) struct D<const N: usize> {
    pub v: f64,
    pub g: [f64; N],
}

impl<const N: usize> D<N> {
    pub fn constant(v: f64) -> Self {
        Self { v, g: [0.; N] }
    }
    pub fn variable(v: f64, index: usize, active: &[usize]) -> Self {
        let mut x = Self::constant(v);
        if let Some(i) = active.iter().position(|&j| j == index) {
            x.g[i] = 1.;
        }
        x
    }
    fn product_rule(self, b: Self) -> [f64; N] {
        std::array::from_fn(|i| self.g[i] * b.v + self.v * b.g[i])
    }
    fn chain(self, v: f64, slope: f64) -> Self {
        Self {
            v,
            g: self.g.map(|x| x * slope),
        }
    }
    pub fn sin(self) -> Self {
        let (s, c) = self.v.sin_cos();
        self.chain(s, c)
    }
    pub fn cos(self) -> Self {
        let (s, c) = self.v.sin_cos();
        self.chain(c, -s)
    }
    pub fn exp(self) -> Self {
        let y = self.v.exp();
        self.chain(y, y)
    }
    pub fn sqrt(self) -> Self {
        let y = self.v.sqrt();
        self.chain(y, 0.5 / y)
    }
    pub fn tanh(self) -> Self {
        let y = self.v.tanh();
        self.chain(y, 1. - y * y)
    }
    pub fn positive(self) -> Self {
        if self.v > 0. {
            self
        } else {
            Self::constant(0.)
        }
    }
}
impl<const N: usize> Add for D<N> {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self {
            v: self.v + b.v,
            g: std::array::from_fn(|i| self.g[i] + b.g[i]),
        }
    }
}
impl<const N: usize> Sub for D<N> {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self {
            v: self.v - b.v,
            g: std::array::from_fn(|i| self.g[i] - b.g[i]),
        }
    }
}
impl<const N: usize> Mul for D<N> {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        Self {
            v: self.v * b.v,
            g: self.product_rule(b),
        }
    }
}
impl<const N: usize> Div for D<N> {
    type Output = Self;
    fn div(self, b: Self) -> Self {
        let v = self.v / b.v;
        Self {
            v,
            g: std::array::from_fn(|i| (-v).mul_add(b.g[i], self.g[i]) / b.v),
        }
    }
}
impl<const N: usize> Mul<f64> for D<N> {
    type Output = Self;
    fn mul(self, b: f64) -> Self {
        self.chain(self.v * b, b)
    }
}
impl<const N: usize> Add<f64> for D<N> {
    type Output = Self;
    fn add(self, b: f64) -> Self {
        Self {
            v: self.v + b,
            ..self
        }
    }
}
impl<const N: usize> Sub<f64> for D<N> {
    type Output = Self;
    fn sub(self, b: f64) -> Self {
        Self {
            v: self.v - b,
            ..self
        }
    }
}
