use super::*;
pub struct KvCache {
    layers: Vec<(Tensor, Tensor)>,
    pub used: usize,
    limit: usize,
}
impl KvCache {
    pub const MAX_BYTES: usize = 2 * 1024 * 1024 * 1024;

    pub const fn row_bytes(layers: usize, width: usize) -> usize {
        layers * 2 * width * size_of::<f32>()
    }
    pub fn new(g: &Gpu, layers: usize, d: usize, prompt: usize, extra: usize) -> Result<Self> {
        ensure!(layers > 0 && d > 0 && prompt + extra > 0, "empty KV cache");
        let limit = Self::MAX_BYTES / Self::row_bytes(layers, d);
        ensure!(prompt <= limit, "prompt exceeds 2 GiB KV workspace");
        let rows = (prompt + extra).min(limit);
        Ok(Self {
            limit,
            layers: (0..layers)
                .map(|_| (g.zeros(rows, d), g.zeros(rows, d)))
                .collect(),
            used: 0,
        })
    }
    pub fn reserve(&mut self, g: &Gpu, incoming: usize, max_rows: usize) -> Result<()> {
        let capacity = self.layers[0].0.rows();
        if self.used + incoming > capacity {
            let rows = (capacity * 2)
                .max(self.used + incoming)
                .min(max_rows)
                .min(self.limit);
            ensure!(
                rows >= self.used + incoming,
                "KV cache exceeds 2 GiB worker workspace"
            );
            for (k, v) in &mut self.layers {
                for t in [k, v] {
                    let next = g.zeros(rows, t.cols());
                    if self.used > 0 {
                        next.slice(0, self.used).copy(&t.slice(0, self.used));
                    }
                    *t = next;
                }
            }
        }
        Ok(())
    }
    pub fn attend(
        &self,
        g: &Gpu,
        i: usize,
        [q, k, v]: [&Tensor; 3],
        indices: Option<&Tensor>,
        position: usize,
        head: usize,
    ) -> Tensor {
        let (keys, values) = &self.layers[i];
        keys.slice(self.used, k.rows()).copy(k);
        values.slice(self.used, v.rows()).copy(v);
        let len = self.used + k.rows();
        g.attention(
            q,
            &keys.slice(0, len),
            &values.slice(0, len),
            Attention {
                heads: q.cols() / head,
                kv_heads: k.cols() / head,
                batch: if indices.is_some() { q.rows() } else { 1 },
                position,
                causal: true,
                indices,
                ..Default::default()
            },
        )
    }

    pub fn reset(&mut self) {
        self.used = 0;
    }

    /// Qwen3 causal text decoder. The caller supplies token or audio embeddings.
    pub fn qwen(&mut self, g: &Gpu, x: Tensor, prefix: &str, max_rows: usize) -> Result<Tensor> {
        self.reserve(g, x.rows(), max_rows)?;
        let output = g.qwen_context(x, prefix, self.layers.len(), Some(self));
        self.used += output.rows();
        Ok(output)
    }
}
impl Gpu {
    /// Single-pass alignment needs only the current layer's keys and values.
    pub fn qwen_context(
        &self,
        mut x: Tensor,
        prefix: &str,
        layers: usize,
        cache: Option<&KvCache>,
    ) -> Tensor {
        let pos = cache.map_or(0, |cache| cache.used);
        for i in 0..layers {
            let k = format!("{prefix}.layers.{i}");
            let rms =
                |x: &Tensor, n: &str| self.normalize(x, &format!("{k}.{n}"), true, 1e-6, x.cols());
            let y = rms(&x, "input_layernorm");
            let proj = |name: &str| self.linear(&y, &format!("{k}.self_attn.{name}_proj"));
            let rotary = |name: &str| {
                let v = proj(name);
                self.rotate(
                    &rms(&v.view(128), &format!("self_attn.{name}_norm")).view(v.cols()),
                    x.rows(),
                    pos,
                    true,
                )
            };
            let (q, k_proj, v) = (rotary("q"), rotary("k"), proj("v"));
            let a = if let Some(cache) = cache {
                cache.attend(self, i, [&q, &k_proj, &v], None, pos, 128)
            } else {
                self.attention(
                    &q,
                    &k_proj,
                    &v,
                    Attention {
                        heads: q.cols() / 128,
                        kv_heads: k_proj.cols() / 128,
                        causal: true,
                        ..Default::default()
                    },
                )
            };
            x = self.add(&x, &self.linear(&a, &format!("{k}.self_attn.o_proj")));
            let y = rms(&x, "post_attention_layernorm");
            let gate = self.swiglu(
                &self.linear(&y, &format!("{k}.mlp.gate_proj")),
                &self.linear(&y, &format!("{k}.mlp.up_proj")),
            );
            x = self.add(&x, &self.linear(&gate, &format!("{k}.mlp.down_proj")));
        }
        self.normalize(&x, &format!("{prefix}.norm"), true, 1e-6, x.cols())
    }
}
