//! UF2 (USB Flashing Format) generation and parser for Raspberry Pi RP2040 and Nordic MCUs.

pub const UF2_MAGIC_START0: u32 = 0x0A324655;
pub const UF2_MAGIC_START1: u32 = 0x9E5D5157;
pub const UF2_MAGIC_END: u32 = 0x0AB16F30;

pub const UF2_FLAG_FAMILY_ID: u32 = 0x00002000;

// Standard Board Family IDs
pub const FAMILY_RP2040: u32 = 0xE48BFF56;
pub const FAMILY_NRF52840: u32 = 0xADA52840;
pub const FAMILY_STM32F4: u32 = 0x57755A57;
pub const FAMILY_IMXRT: u32 = 0x4FB2D5CC;

pub const UF2_BLOCK_SIZE: usize = 512;
pub const UF2_PAYLOAD_SIZE: usize = 256;

pub struct Uf2Converter;

impl Uf2Converter {
    /// Converts a raw binary firmware image into a UF2 byte stream
    pub fn create_uf2(binary: &[u8], base_addr: u32, family_id: u32) -> Vec<u8> {
        let num_blocks = binary.chunks(UF2_PAYLOAD_SIZE).len() as u32;
        let mut uf2_output = Vec::with_capacity(num_blocks as usize * UF2_BLOCK_SIZE);

        for (block_idx, chunk) in binary.chunks(UF2_PAYLOAD_SIZE).enumerate() {
            let mut block = [0u8; UF2_BLOCK_SIZE];

            // 0..4: Magic 0
            block[0..4].copy_from_slice(&UF2_MAGIC_START0.to_le_bytes());
            // 4..8: Magic 1
            block[4..8].copy_from_slice(&UF2_MAGIC_START1.to_le_bytes());
            // 8..12: Flags (FamilyID present)
            block[8..12].copy_from_slice(&UF2_FLAG_FAMILY_ID.to_le_bytes());
            // 12..16: Target Flash Address
            let block_addr = base_addr + (block_idx as u32 * UF2_PAYLOAD_SIZE as u32);
            block[12..16].copy_from_slice(&block_addr.to_le_bytes());
            // 16..20: Payload size (always 256)
            block[16..20].copy_from_slice(&(UF2_PAYLOAD_SIZE as u32).to_le_bytes());
            // 20..24: Block sequence number (0-indexed)
            block[20..24].copy_from_slice(&(block_idx as u32).to_le_bytes());
            // 24..28: Total block count
            block[24..28].copy_from_slice(&num_blocks.to_le_bytes());
            // 28..32: Board Family ID
            block[28..32].copy_from_slice(&family_id.to_le_bytes());

            // 32..32+chunk.len(): Binary payload data
            block[32..32 + chunk.len()].copy_from_slice(chunk);

            // 508..512: Magic End
            block[508..512].copy_from_slice(&UF2_MAGIC_END.to_le_bytes());

            uf2_output.extend_from_slice(&block);
        }

        uf2_output
    }

    /// Verifies and unpacks a UF2 image into address and binary chunks
    pub fn parse_uf2(uf2: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, String> {
        if !uf2.len().is_multiple_of(UF2_BLOCK_SIZE) || uf2.is_empty() {
            return Err("Invalid UF2 file: length must be a multiple of 512 bytes".into());
        }

        let mut chunks = Vec::new();
        let (blocks, _) = uf2.as_chunks::<UF2_BLOCK_SIZE>();

        for (i, block) in blocks.iter().enumerate() {
            let magic0 = u32::from_le_bytes([block[0], block[1], block[2], block[3]]);
            let magic1 = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
            let magic_end = u32::from_le_bytes([block[508], block[509], block[510], block[511]]);

            if magic0 != UF2_MAGIC_START0
                || magic1 != UF2_MAGIC_START1
                || magic_end != UF2_MAGIC_END
            {
                return Err(format!("Corrupt UF2 block #{} magic header/trailer", i));
            }

            let target_addr = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);
            let payload_size =
                u32::from_le_bytes([block[16], block[17], block[18], block[19]]) as usize;
            let payload_len = payload_size.min(476);

            let data = block[32..32 + payload_len].to_vec();
            chunks.push((target_addr, data));
        }

        Ok(chunks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uf2_roundtrip_rp2040() {
        let binary_payload = vec![0x42; 600]; // spans across 3 UF2 blocks
        let uf2 = Uf2Converter::create_uf2(&binary_payload, 0x10000000, FAMILY_RP2040);
        assert_eq!(uf2.len(), 3 * 512);

        let parsed = Uf2Converter::parse_uf2(&uf2).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].0, 0x10000000);
        assert_eq!(parsed[1].0, 0x10000100);
        assert_eq!(parsed[2].0, 0x10000200);
    }
}
