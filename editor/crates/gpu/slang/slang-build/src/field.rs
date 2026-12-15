// Included in the reflected module that defines FieldSpec.
impl FieldSpec {
    pub fn write(&self, kernel: &str, uniforms: &mut [u8], bytes: &[u8]) -> Result<(), String> {
        let name = self.name;
        let slot = &mut uniforms[self.offset..self.offset + self.size];
        if (self.is_bool || self.is_unsigned) && self.size == size_of::<u32>() && bytes.len() == 1 {
            slot.copy_from_slice(&u32::from(bytes[0]).to_ne_bytes());
            return Ok(());
        }
        if self.is_unsigned && self.size == size_of::<u32>() && bytes.len() == size_of::<u64>() {
            let value = u64::from_ne_bytes(bytes.try_into().expect("64-bit argument"));
            let value = u32::try_from(value)
                .map_err(|_| format!("{} argument {name} exceeds 32-bit index range", kernel))?;
            slot.copy_from_slice(&value.to_ne_bytes());
            return Ok(());
        }
        if self.size != bytes.len() && !self.words.is_empty() && bytes.len() == self.words.len() * 4
        {
            for (&offset, word) in self.words.iter().zip(bytes.as_chunks::<4>().0) {
                slot[offset..offset + 4].copy_from_slice(word);
            }
            return Ok(());
        }
        if self.size != bytes.len() {
            return Err(format!(
                "{} argument {name} requires {} bytes, received {}",
                kernel,
                self.size,
                bytes.len()
            ));
        }
        slot.copy_from_slice(bytes);
        Ok(())
    }
}
