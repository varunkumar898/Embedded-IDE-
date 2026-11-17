use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntropyBlock {
    pub offset: u64,
    pub entropy: f64,
    pub classification: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntropyProfile {
    pub overall_entropy: f64,
    pub block_size: usize,
    pub blocks: Vec<EntropyBlock>,
}

pub struct EntropyAnalyzer;

impl EntropyAnalyzer {
    /// Computes sliding block entropy across a firmware binary
    pub fn analyze(bytes: &[u8], block_size: usize) -> EntropyProfile {
        if bytes.is_empty() {
            return EntropyProfile {
                overall_entropy: 0.0,
                block_size,
                blocks: Vec::new(),
            };
        }

        let overall = Self::calculate_chunk_entropy(bytes);
        let mut blocks = Vec::new();

        for (i, chunk) in bytes.chunks(block_size).enumerate() {
            let offset = (i * block_size) as u64;
            let ent = Self::calculate_chunk_entropy(chunk);

            let classification = if ent < 1.0 {
                "Zero Padding / Fill".into()
            } else if ent < 4.5 {
                "Structured Data / Tables".into()
            } else if ent < 6.8 {
                "Executable Machine Code".into()
            } else {
                "Compressed / Encrypted Blob".into()
            };

            blocks.push(EntropyBlock {
                offset,
                entropy: ent,
                classification,
            });
        }

        EntropyProfile {
            overall_entropy: overall,
            block_size,
            blocks,
        }
    }

    pub fn calculate_chunk_entropy(chunk: &[u8]) -> f64 {
        if chunk.is_empty() {
            return 0.0;
        }

        let mut counts = [0usize; 256];
        for &b in chunk {
            counts[b as usize] += 1;
        }

        let len = chunk.len() as f64;
        let mut entropy = 0.0;

        for &c in &counts {
            if c > 0 {
                let p = c as f64 / len;
                entropy -= p * p.log2();
            }
        }

        entropy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_entropy_profile() {
        let mut fw = vec![0u8; 512]; // Zero padding
        fw.extend(vec![0xAA; 512]); // Constant
        let profile = EntropyAnalyzer::analyze(&fw, 512);
        assert_eq!(profile.blocks.len(), 2);
        assert_eq!(profile.blocks[0].classification, "Zero Padding / Fill");
    }
}
