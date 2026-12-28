use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashMap;

pub fn is_valid_embedding(vec: &[f32]) -> bool {
    !vec.is_empty() && vec.iter().all(|v| v.is_finite()) && vec.iter().any(|&v| v != 0.0)
}

pub fn l2_normalize(vec: &mut [f32]) {
    if vec.iter().any(|v| !v.is_finite()) {
        vec.fill(0.0);
        return;
    }
    let norm_sq: f32 = vec.iter().map(|v| v * v).sum();
    if !norm_sq.is_finite() {
        vec.fill(0.0);
        return;
    }
    let norm = norm_sq.sqrt();
    if norm > 1e-12 && norm.is_finite() {
        for v in vec.iter_mut() {
            *v /= norm;
        }
    }
}

pub fn encode_f32_blob(vec: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vec.len() * 4);
    for &v in vec {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

pub fn decode_f32_blob(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

#[derive(Default)]
pub struct VectorIndex {
    model_id: String,
    dim: usize,
    ids: Vec<i64>,
    data: Vec<f32>,
    id_to_pos: HashMap<i64, usize>,
}

impl VectorIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn clear(&mut self) {
        self.ids.clear();
        self.data.clear();
        self.id_to_pos.clear();
        self.dim = 0;
    }

    pub fn get_vector(&self, image_id: i64) -> Option<Vec<f32>> {
        let &pos = self.id_to_pos.get(&image_id)?;
        if self.dim == 0 {
            return None;
        }
        let start = pos * self.dim;
        Some(self.data[start..start + self.dim].to_vec())
    }

    pub fn load_from_conn(&mut self, conn: &Connection, model_id: &str) -> Result<usize> {
        self.ids.clear();
        self.data.clear();
        self.id_to_pos.clear();
        self.dim = 0;
        self.model_id = model_id.to_string();

        let mut stmt = conn.prepare(
            "SELECT ie.image_id, ie.dim, ie.vector
             FROM image_embeddings ie
             JOIN images i ON i.id = ie.image_id
             WHERE ie.model_id = ?1",
        )?;
        let rows = stmt.query_map(rusqlite::params![model_id], |row| {
            let id: i64 = row.get(0)?;
            let dim: usize = row.get::<_, i64>(1)? as usize;
            let blob: Vec<u8> = row.get(2)?;
            Ok((id, dim, blob))
        })?;

        for row in rows {
            let (id, dim, blob) = row?;
            let vec = decode_f32_blob(&blob);
            if vec.len() == dim && dim > 0 && is_valid_embedding(&vec) {
                self.upsert(id, &vec);
            }
        }
        Ok(self.ids.len())
    }

    /// Upserts an embedding only if `model_id` matches the index's active semantic model
    /// and the vector is finite & dimension-compatible (preventing stale worker jobs from
    /// wiping the index after a model switch).
    pub fn upsert_for_model(&mut self, model_id: &str, image_id: i64, embedding: &[f32]) -> bool {
        if !is_valid_embedding(embedding) {
            return false;
        }
        if !self.model_id.is_empty() && self.model_id != model_id {
            return false;
        }
        if self.dim != 0 && self.dim != embedding.len() {
            return false;
        }
        if self.model_id.is_empty() {
            self.model_id = model_id.to_string();
        }
        self.upsert(image_id, embedding);
        true
    }

    pub fn upsert(&mut self, image_id: i64, embedding: &[f32]) {
        if !is_valid_embedding(embedding) {
            return;
        }
        let mut norm_vec = embedding.to_vec();
        l2_normalize(&mut norm_vec);
        if !is_valid_embedding(&norm_vec) {
            return;
        }

        if self.dim == 0 {
            self.dim = norm_vec.len();
        } else if self.dim != norm_vec.len() {
            return;
        }

        if let Some(&pos) = self.id_to_pos.get(&image_id) {
            let start = pos * self.dim;
            self.data[start..start + self.dim].copy_from_slice(&norm_vec);
        } else {
            let pos = self.ids.len();
            self.ids.push(image_id);
            self.data.extend_from_slice(&norm_vec);
            self.id_to_pos.insert(image_id, pos);
        }
    }

    pub fn remove(&mut self, image_id: i64) {
        if let Some(pos) = self.id_to_pos.remove(&image_id) {
            let last_pos = self.ids.len() - 1;
            let dim = self.dim;
            if pos != last_pos {
                let last_id = self.ids[last_pos];
                self.ids[pos] = last_id;
                let src_start = last_pos * dim;
                let dst_start = pos * dim;
                self.data.copy_within(src_start..src_start + dim, dst_start);
                self.id_to_pos.insert(last_id, pos);
            }
            self.ids.pop();
            self.data.truncate(last_pos * dim);
        }
    }

    pub fn search(&self, query_embedding: &[f32], top_k: usize, min_score: f32) -> Vec<(i64, f32)> {
        if self.ids.is_empty() || self.dim == 0 || query_embedding.len() != self.dim {
            return Vec::new();
        }

        let mut q = query_embedding.to_vec();
        l2_normalize(&mut q);

        let mut scored: Vec<(i64, f32)> = self
            .ids
            .iter()
            .enumerate()
            .filter_map(|(idx, &image_id)| {
                let slice = &self.data[idx * self.dim..(idx + 1) * self.dim];
                let score: f32 = slice.iter().zip(q.iter()).map(|(a, b)| a * b).sum();
                if score.is_finite() && score >= min_score {
                    Some((image_id, score))
                } else {
                    None
                }
            })
            .collect();

        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        if scored.len() > top_k {
            scored.truncate(top_k);
        }
        scored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vector_index_get_and_clear() {
        let mut idx = VectorIndex::new();
        idx.upsert(10, &[3.0, 4.0, 0.0]);
        idx.upsert(20, &[0.0, 5.0, 0.0]);

        let v10 = idx.get_vector(10).expect("vector 10 should exist");
        assert!((v10[0] - 0.6).abs() < 1e-5);
        assert!((v10[1] - 0.8).abs() < 1e-5);

        idx.clear();
        assert!(idx.is_empty());
        assert_eq!(idx.len(), 0);
        assert!(idx.get_vector(10).is_none());
    }

    #[test]
    fn test_vector_index_rejects_stale_model_dimension_and_nan() {
        let mut idx = VectorIndex::new();
        assert!(idx.upsert_for_model("siglip2_so400m", 1, &[1.0, 2.0, 3.0, 4.0]));
        assert_eq!(idx.len(), 1);

        // Stale background job from a previous 2-D model must NOT wipe the active 4-D index
        assert!(!idx.upsert_for_model("siglip2_base", 2, &[1.0, 0.0]));
        assert_eq!(idx.len(), 1);
        assert!(idx.get_vector(1).is_some());

        // NaN / Inf embeddings must be rejected
        assert!(!idx.upsert_for_model("siglip2_so400m", 3, &[f32::NAN, 1.0, 0.0, 0.0]));
        assert!(!idx.upsert_for_model("siglip2_so400m", 4, &[f32::INFINITY, 1.0, 0.0, 0.0]));
        assert_eq!(idx.len(), 1);
    }
}
