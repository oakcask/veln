use super::*;

pub(super) const CONSTANT_POOL_LIMIT: JvmBackendError =
    JvmBackendError::new("JVM class constant pool exceeds the classfile limit");

#[derive(Default)]
pub(super) struct ConstantPool {
    entries: Vec<CpEntry>,
    keys: Vec<Option<CpKey>>,
    indexes: BTreeMap<CpKey, u16>,
    // First program-load order can differ from constant-pool entry order.
    load_order: Vec<u16>,
    load_seen: Vec<bool>,
    error: Option<JvmBackendError>,
    pub(super) defer_method_owners: bool,
}

pub(super) struct PoolCheckpoint {
    slots: usize,
    loads: usize,
    error: Option<JvmBackendError>,
}

impl ConstantPool {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn slot_count(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn checkpoint(&self) -> PoolCheckpoint {
        PoolCheckpoint {
            slots: self.entries.len(),
            loads: self.load_order.len(),
            error: self.error.clone(),
        }
    }

    pub(super) fn rollback(&mut self, checkpoint: PoolCheckpoint) {
        // The rejected body can be the first program use of an already
        // interned diagnostic integer. Undo uses as well as new entries.
        for index in self.load_order.drain(checkpoint.loads..) {
            self.load_seen[usize::from(index)] = false;
        }
        for key in self.keys.drain(checkpoint.slots..).flatten() {
            self.indexes.remove(&key);
        }
        self.entries.truncate(checkpoint.slots);
        self.error = checkpoint.error;
    }

    pub(super) fn error(&self) -> Option<JvmBackendError> {
        self.error.clone()
    }

    pub(super) fn preferred_load_keys(&self) -> Vec<CpKey> {
        // Preserve shared encounter order, but budget only the slots
        // required by ldc constants themselves. A diagnostic method
        // reference (or its descriptor) can already widen a load in the
        // shared attempt, and must not disqualify that load from the retry.
        let mut slots = 0;
        let mut loads = Vec::new();
        for (key, cost) in self.load_keys_from(0) {
            slots += cost;
            if slots > usize::from(u8::MAX) {
                break;
            }
            loads.push(key.clone());
        }
        loads
    }

    pub(super) fn load_key_count(&self) -> usize {
        self.load_order.len()
    }

    pub(super) fn load_keys_from(
        &self,
        first_load: usize,
    ) -> impl Iterator<Item = (&CpKey, usize)> {
        self.load_order[first_load..].iter().map(|&index| {
            let key = self.key(index).expect("tracked load must have a pool key");
            let cost = match key {
                CpKey::String(_) => 2, // Includes the underlying UTF-8 entry.
                CpKey::Integer(_) => 1,
                _ => unreachable!("only narrow-load candidates are tracked"),
            };
            (key, cost)
        })
    }

    fn note_load(&mut self, index: u16) {
        if self.error.is_some() {
            return;
        }
        let slot = usize::from(index);
        if slot >= self.load_seen.len() {
            self.load_seen.resize(slot + 1, false);
        }
        if !self.load_seen[slot] {
            self.load_seen[slot] = true;
            self.load_order.push(index);
        }
    }

    fn load_index(&self, key: &CpKey) -> Option<u16> {
        self.indexes
            .get(key)
            .copied()
            .filter(|&index| self.load_seen.get(usize::from(index)) == Some(&true))
    }

    pub(super) fn has_load_key(&self, key: &CpKey) -> bool {
        self.load_index(key).is_some()
    }

    pub(super) fn reused_widened_loads(&self, shared: &[CpKey]) -> bool {
        shared.iter().any(|key| {
            self.load_index(key)
                .is_some_and(|index| index > u16::from(u8::MAX))
        })
    }

    pub(super) fn seed_shared_loads(&mut self, shared: &[CpKey], used: &Self) {
        // The compact shared prefix fits in the narrow range, and each class
        // needs only the subset it used on the rejected attempt. Do not add
        // unused constants to classes that are already close to capacity.
        for key in shared.iter().filter(|key| used.has_load_key(key)) {
            match key {
                CpKey::String(value) => self.string(value),
                CpKey::Integer(value) => self.integer_load(*value),
                _ => unreachable!("only ldc constants can reserve narrow slots"),
            };
        }
    }

    pub(super) fn utf8(&mut self, value: &str) -> u16 {
        let key = CpKey::Utf8(value.to_string());
        if let Some(index) = self.indexes.get(&key) {
            return *index;
        }
        let Some(encoded) = encode_modified_utf8(value) else {
            if self.error.is_none() {
                self.error = Some(JvmBackendError::new(
                    "JVM class constant-pool string exceeds 65535 bytes",
                ));
            }
            return 1;
        };
        self.intern(key, |key| match key {
            CpKey::Utf8(_) => CpEntry::Utf8(encoded),
            _ => unreachable!(),
        })
    }

    pub(super) fn class(&mut self, name: &str) -> u16 {
        let name_index = self.utf8(name);
        self.intern(CpKey::Class(name.to_string()), |_| {
            CpEntry::Class(name_index)
        })
    }

    pub(super) fn string(&mut self, value: &str) -> u16 {
        let utf8 = self.utf8(value);
        let index = self.intern(CpKey::String(value.to_string()), |_| CpEntry::String(utf8));
        self.note_load(index);
        index
    }

    pub(super) fn long(&mut self, value: i64) -> u16 {
        self.intern(CpKey::Long(value), |_| CpEntry::Long(value))
    }

    pub(super) fn integer_load(&mut self, value: i32) -> u16 {
        let index = self.integer(value);
        self.note_load(index);
        index
    }

    // A diagnostic-only site ID must not reserve a narrow load slot. Share
    // the actual pool entry if the same integer is also used by the program.
    pub(super) fn integer(&mut self, value: i32) -> u16 {
        self.intern(CpKey::Integer(value), |_| CpEntry::Integer(value))
    }

    pub(super) fn double(&mut self, value: f64) -> u16 {
        self.intern(CpKey::Double(value.to_bits()), |_| {
            CpEntry::Double(value.to_bits())
        })
    }

    pub(super) fn name_and_type(&mut self, name: &str, descriptor: &str) -> u16 {
        let name_index = self.utf8(name);
        let descriptor_index = self.utf8(descriptor);
        self.intern(
            CpKey::NameAndType(name.to_string(), descriptor.to_string()),
            |_| CpEntry::NameAndType {
                name_index,
                descriptor_index,
            },
        )
    }

    pub(super) fn fieldref(&mut self, class: &str, name: &str, descriptor: &str) -> u16 {
        let class_index = self.class(class);
        let name_and_type = self.name_and_type(name, descriptor);
        self.intern(
            CpKey::Fieldref(class.to_string(), name.to_string(), descriptor.to_string()),
            |_| CpEntry::Fieldref {
                class_index,
                name_and_type,
            },
        )
    }

    pub(super) fn methodref(&mut self, class: &str, name: &str, descriptor: &str) -> u16 {
        // Relocating bodies adds distinct owners. In split classes, assign
        // these indices after bytecode emission so owner constants do not
        // turn a narrow ldc into ldc_w. Method references are always u16.
        let class_index = if self.defer_method_owners {
            0
        } else {
            self.class(class)
        };
        let name_and_type = self.name_and_type(name, descriptor);
        self.intern(
            CpKey::Methodref(class.to_string(), name.to_string(), descriptor.to_string()),
            |_| CpEntry::Methodref {
                class_index,
                name_and_type,
            },
        )
    }

    pub(super) fn resolve_method_owners(&mut self) {
        if !self.defer_method_owners || self.error.is_some() {
            return;
        }
        for index in 0..self.entries.len() {
            let CpEntry::Methodref {
                class_index: 0,
                name_and_type,
            } = self.entries[index]
            else {
                continue;
            };
            let Some(CpKey::Methodref(owner, _, _)) = &self.keys[index] else {
                unreachable!("a deferred method reference has an owner key");
            };
            let class_index = self.class(&owner.clone());
            self.entries[index] = CpEntry::Methodref {
                class_index,
                name_and_type,
            };
            if self.error.is_some() {
                return;
            }
        }
    }

    pub(super) fn intern<F>(&mut self, key: CpKey, build: F) -> u16
    where
        F: FnOnce(&CpKey) -> CpEntry,
    {
        if let Some(index) = self.indexes.get(&key) {
            return *index;
        }
        if self.error.is_some() {
            return 1;
        }
        let entry_slots = if matches!(key, CpKey::Long(_) | CpKey::Double(_)) {
            2
        } else {
            1
        };
        let Some(index) = checked_constant_pool_addition(self.entries.len(), entry_slots) else {
            self.error = Some(CONSTANT_POOL_LIMIT);
            return 1;
        };
        let entry = build(&key);
        self.entries.push(entry);
        self.keys.push(Some(key.clone()));
        if entry_slots == 2 {
            self.entries.push(CpEntry::Padding);
            self.keys.push(None);
        }
        self.indexes.insert(key, index);
        index
    }

    pub(super) fn key(&self, index: u16) -> Option<&CpKey> {
        index
            .checked_sub(1)
            .and_then(|index| self.keys.get(usize::from(index)))
            .and_then(Option::as_ref)
    }

    pub(super) fn write(&self, out: &mut Vec<u8>) -> Result<(), JvmBackendError> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let count = checked_constant_pool_count(self.entries.len()).ok_or(CONSTANT_POOL_LIMIT)?;
        for entry in &self.entries {
            if let CpEntry::Utf8(bytes) = entry {
                checked_utf8_length(bytes).ok_or_else(|| {
                    JvmBackendError::new("JVM class constant-pool string exceeds 65535 bytes")
                })?;
            }
        }

        write_u16(out, count);
        for entry in &self.entries {
            entry.write(out);
        }
        Ok(())
    }
}

fn checked_constant_pool_addition(existing_slots: usize, added_slots: usize) -> Option<u16> {
    existing_slots
        .checked_add(added_slots)
        .and_then(|slots| slots.checked_add(1))
        .and_then(|count| u16::try_from(count).ok())?;
    existing_slots
        .checked_add(1)
        .and_then(|index| u16::try_from(index).ok())
}

fn checked_constant_pool_count(entry_slots: usize) -> Option<u16> {
    entry_slots
        .checked_add(1)
        .and_then(|count| u16::try_from(count).ok())
}

const MAX_MODIFIED_UTF8_BYTES_PER_UTF8_BYTE: usize = 2;

pub(super) fn modified_utf8_chunks(value: &str) -> Vec<&str> {
    if value.len() <= usize::from(u16::MAX) / MAX_MODIFIED_UTF8_BYTES_PER_UTF8_BYTE {
        return vec![value];
    }

    let mut chunks = Vec::new();
    let mut chunk_start = 0;
    let mut chunk_len = 0;
    for (index, scalar) in value.char_indices() {
        let scalar_len = modified_utf8_scalar_len(scalar);
        if chunk_len + scalar_len > usize::from(u16::MAX) {
            chunks.push(&value[chunk_start..index]);
            chunk_start = index;
            chunk_len = 0;
        }
        chunk_len += scalar_len;
    }
    chunks.push(&value[chunk_start..]);
    chunks
}

fn modified_utf8_scalar_len(scalar: char) -> usize {
    match u32::from(scalar) {
        0 => 2,
        1..=0x7f => 1,
        0x80..=0x7ff => 2,
        0x800..=0xffff => 3,
        _ => 6,
    }
}

fn encode_modified_utf8(value: &str) -> Option<Vec<u8>> {
    if value.is_ascii() && !value.as_bytes().contains(&0) {
        return u16::try_from(value.len())
            .ok()
            .map(|_| value.as_bytes().to_vec());
    }
    let mut encoded = Vec::with_capacity(value.len());
    for scalar in value.chars() {
        let scalar = u32::from(scalar);
        if scalar == 0 {
            extend_modified_utf8(&mut encoded, &[0xc0, 0x80])?;
        } else if scalar <= 0x7f {
            extend_modified_utf8(&mut encoded, &[scalar as u8])?;
        } else if scalar <= 0x7ff {
            extend_modified_utf8(
                &mut encoded,
                &[(0xc0 | (scalar >> 6)) as u8, (0x80 | (scalar & 0x3f)) as u8],
            )?;
        } else if scalar <= 0xffff {
            encode_modified_utf8_code_unit(&mut encoded, scalar as u16)?;
        } else {
            let supplementary = scalar - 0x1_0000;
            let high_surrogate = 0xd800 | (supplementary >> 10) as u16;
            let low_surrogate = 0xdc00 | (supplementary & 0x3ff) as u16;
            encode_modified_utf8_code_unit(&mut encoded, high_surrogate)?;
            encode_modified_utf8_code_unit(&mut encoded, low_surrogate)?;
        }
    }
    Some(encoded)
}

fn encode_modified_utf8_code_unit(encoded: &mut Vec<u8>, code_unit: u16) -> Option<()> {
    extend_modified_utf8(
        encoded,
        &[
            (0xe0 | (code_unit >> 12)) as u8,
            (0x80 | ((code_unit >> 6) & 0x3f)) as u8,
            (0x80 | (code_unit & 0x3f)) as u8,
        ],
    )
}

fn extend_modified_utf8(encoded: &mut Vec<u8>, bytes: &[u8]) -> Option<()> {
    if encoded.len().checked_add(bytes.len())? > usize::from(u16::MAX) {
        return None;
    }
    encoded.extend_from_slice(bytes);
    Some(())
}

fn checked_utf8_length(bytes: &[u8]) -> Option<u16> {
    u16::try_from(bytes.len()).ok()
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum CpKey {
    Utf8(String),
    Class(String),
    String(String),
    Fieldref(String, String, String),
    Methodref(String, String, String),
    NameAndType(String, String),
    Long(i64),
    Integer(i32),
    Double(u64),
}

pub(super) enum CpEntry {
    Utf8(Vec<u8>),
    Class(u16),
    String(u16),
    Fieldref {
        class_index: u16,
        name_and_type: u16,
    },
    Methodref {
        class_index: u16,
        name_and_type: u16,
    },
    NameAndType {
        name_index: u16,
        descriptor_index: u16,
    },
    Long(i64),
    Integer(i32),
    Double(u64),
    Padding,
}

impl CpEntry {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::Utf8(bytes) => {
                out.push(1);
                write_u16(
                    out,
                    checked_utf8_length(bytes)
                        .expect("constant-pool UTF-8 lengths are checked before serialization"),
                );
                out.extend_from_slice(bytes);
            }
            Self::Class(index) => {
                out.push(7);
                write_u16(out, *index);
            }
            Self::String(index) => {
                out.push(8);
                write_u16(out, *index);
            }
            Self::Fieldref {
                class_index,
                name_and_type,
            } => {
                out.push(9);
                write_u16(out, *class_index);
                write_u16(out, *name_and_type);
            }
            Self::Methodref {
                class_index,
                name_and_type,
            } => {
                out.push(10);
                write_u16(out, *class_index);
                write_u16(out, *name_and_type);
            }
            Self::NameAndType {
                name_index,
                descriptor_index,
            } => {
                out.push(12);
                write_u16(out, *name_index);
                write_u16(out, *descriptor_index);
            }
            Self::Long(value) => {
                out.push(5);
                out.extend_from_slice(&value.to_be_bytes());
            }
            Self::Integer(value) => {
                out.push(3);
                out.extend_from_slice(&value.to_be_bytes());
            }
            Self::Double(bits) => {
                out.push(6);
                out.extend_from_slice(&bits.to_be_bytes());
            }
            Self::Padding => {}
        }
    }
}

pub(super) fn write_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

pub(super) fn write_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_integer_becomes_a_load_candidate_only_on_program_use() {
        let value = 65_536;
        let shared = [CpKey::String("body".to_string()), CpKey::Integer(value)];
        let mut pool = ConstantPool::new();
        // Put the site beyond the narrow range, independent of the
        // preferred load budget.
        for index in 0..=u8::MAX {
            pool.utf8(&index.to_string());
        }
        let site_index = pool.integer(value);
        pool.string("body");
        let checkpoint = pool.checkpoint();
        assert_eq!(pool.integer_load(value), site_index);
        assert_eq!(pool.preferred_load_keys(), shared);
        assert!(pool.reused_widened_loads(&shared[1..]));

        pool.rollback(checkpoint);
        assert_eq!(pool.preferred_load_keys().as_slice(), &shared[..1]);
        assert!(!pool.reused_widened_loads(&shared[1..]));
        let mut seeded = ConstantPool::new();
        seeded.seed_shared_loads(&shared, &pool);
        assert_eq!(seeded.preferred_load_keys().as_slice(), &shared[..1]);

        assert_eq!(pool.integer_load(value), site_index);
        seeded.seed_shared_loads(&shared, &pool);
        assert_eq!(seeded.preferred_load_keys(), shared);
    }

    #[test]
    fn intern_rejects_an_entry_that_would_overflow_the_constant_pool_count() {
        let mut pool = ConstantPool::new();
        pool.entries
            .resize_with(usize::from(u16::MAX) - 1, || CpEntry::Padding);

        let index = pool.integer(7);

        assert_eq!(index, 1);
        assert_eq!(
            pool.error.as_ref().map(ToString::to_string).as_deref(),
            Some("JVM class constant pool exceeds the classfile limit")
        );
        assert_eq!(pool.entries.len(), usize::from(u16::MAX) - 1);
        assert!(!pool.indexes.contains_key(&CpKey::Integer(7)));
    }

    #[test]
    fn intern_accounts_for_two_slot_constants_before_mutating_the_pool() {
        let mut pool = ConstantPool::new();
        pool.entries
            .resize_with(usize::from(u16::MAX) - 2, || CpEntry::Padding);

        let index = pool.long(7);

        assert_eq!(index, 1);
        assert!(pool.error.is_some());
        assert_eq!(pool.entries.len(), usize::from(u16::MAX) - 2);
        assert!(!pool.indexes.contains_key(&CpKey::Long(7)));
    }

    #[test]
    fn write_rejects_an_unrepresentable_count_before_writing_bytes() {
        let mut pool = ConstantPool::new();
        pool.entries
            .resize_with(usize::from(u16::MAX), || CpEntry::Padding);
        let mut out = vec![1, 2, 3];

        let failure = pool.write(&mut out);

        assert!(failure.is_err());
        assert_eq!(out, vec![1, 2, 3]);
    }

    #[test]
    fn write_rejects_an_oversized_utf8_entry_before_writing_bytes() {
        let pool = ConstantPool {
            entries: vec![CpEntry::Utf8(vec![b'x'; usize::from(u16::MAX) + 1])],
            keys: vec![None],
            ..ConstantPool::default()
        };
        let mut out = vec![1, 2, 3];

        let failure = pool.write(&mut out);

        assert!(failure.is_err());
        assert_eq!(out, vec![1, 2, 3]);
    }

    #[test]
    fn modified_utf8_encodes_null_and_supplementary_scalars() {
        assert_eq!(encode_modified_utf8("\0"), Some(vec![0xc0, 0x80]));
        assert_eq!(
            encode_modified_utf8("😀"),
            Some(vec![0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80])
        );
    }

    #[test]
    fn modified_utf8_ascii_values_observe_the_encoded_byte_limit() {
        assert_eq!(encode_modified_utf8(""), Some(Vec::new()));
        let boundary = "a".repeat(usize::from(u16::MAX));
        assert_eq!(
            encode_modified_utf8(&boundary),
            Some(boundary.as_bytes().to_vec())
        );
        assert!(encode_modified_utf8(&(boundary + "a")).is_none());
    }

    #[test]
    fn modified_utf8_encodes_each_scalar_width() {
        assert_eq!(
            encode_modified_utf8("A\u{80}\u{800}"),
            Some(vec![0x41, 0xc2, 0x80, 0xe0, 0xa0, 0x80])
        );
    }

    #[test]
    fn modified_utf8_accepts_exactly_65535_encoded_bytes() {
        let value = format!("{}a", "\0".repeat(32_767));

        let encoded = encode_modified_utf8(&value).expect("boundary value should be accepted");

        assert_eq!(value.len(), 32_768);
        assert_eq!(encoded.len(), usize::from(u16::MAX));
    }

    #[test]
    fn modified_utf8_rejects_65536_encoded_bytes() {
        let value = "\0".repeat(32_768);

        assert!(encode_modified_utf8(&value).is_none());
        assert_eq!(value.len(), 32_768);
    }

    #[test]
    fn modified_utf8_chunks_preserve_scalar_boundaries_and_complete_text() {
        let value = format!("{}😀\0tail", "x".repeat(65_534));

        let chunks = modified_utf8_chunks(&value);

        assert_eq!(chunks.concat(), value);
        assert_eq!(chunks.len(), 2);
        assert!(
            chunks
                .iter()
                .all(|chunk| encode_modified_utf8(chunk).is_some())
        );
        assert_eq!(chunks[1], "😀\0tail");
    }

    #[test]
    fn modified_utf8_expansion_bound_covers_every_unicode_scalar_and_is_tight() {
        let mut utf8 = [0; 4];
        for scalar in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
            let text = scalar.encode_utf8(&mut utf8);
            let encoded = encode_modified_utf8(text).unwrap();
            assert_eq!(
                encoded.len(),
                modified_utf8_scalar_len(scalar),
                "{scalar:?}"
            );
            assert!(
                encoded.len() <= text.len() * MAX_MODIFIED_UTF8_BYTES_PER_UTF8_BYTE,
                "{scalar:?}"
            );
        }
        assert_eq!(
            encode_modified_utf8("\0").unwrap().len(),
            "\0".len() * MAX_MODIFIED_UTF8_BYTES_PER_UTF8_BYTE,
        );
    }

    #[test]
    fn modified_utf8_chunks_respect_the_worst_case_byte_expansion() {
        for (text, expected_chunks) in [
            ("a".repeat(65_535), 1),
            ("\0".repeat(32_767), 1),
            ("😀".repeat(8_191), 1),
            ("\0".repeat(32_768), 2),
        ] {
            let chunks = modified_utf8_chunks(&text);
            assert_eq!(chunks.len(), expected_chunks);
            assert_eq!(chunks.concat(), text);
            assert!(
                chunks
                    .iter()
                    .all(|chunk| encode_modified_utf8(chunk).is_some())
            );
        }
    }

    #[test]
    fn constant_pool_serializes_the_validated_modified_utf8_bytes() {
        let mut pool = ConstantPool::new();
        pool.utf8("a\0😀");
        let mut out = Vec::new();

        pool.write(&mut out)
            .expect("constant pool should serialize");

        assert_eq!(
            out,
            vec![
                0, 2, 1, 0, 9, b'a', 0xc0, 0x80, 0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80,
            ]
        );
    }

    #[test]
    fn constant_pool_preserves_the_bounded_error_for_oversized_modified_utf8() {
        let mut pool = ConstantPool::new();
        let index = pool.utf8(&"\0".repeat(32_768));
        let mut out = vec![1, 2, 3];

        let failure = pool.write(&mut out);

        assert_eq!(index, 1);
        assert_eq!(
            failure
                .expect_err("oversized value should fail")
                .to_string(),
            "JVM class constant-pool string exceeds 65535 bytes"
        );
        assert_eq!(out, vec![1, 2, 3]);
    }

    #[test]
    fn oversized_modified_utf8_does_not_replace_an_earlier_pool_error() {
        let mut pool = ConstantPool::new();
        pool.entries
            .resize_with(usize::from(u16::MAX) - 1, || CpEntry::Padding);
        pool.integer(7);

        pool.utf8(&"\0".repeat(32_768));

        assert_eq!(
            pool.error.as_ref().map(ToString::to_string).as_deref(),
            Some("JVM class constant pool exceeds the classfile limit")
        );
    }
}
