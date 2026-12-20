use super::modified_utf8::encode_modified_utf8;
use super::*;

pub(super) const CONSTANT_POOL_LIMIT: JvmBackendError =
    JvmBackendError::new("JVM class constant pool exceeds the classfile limit");

#[derive(Default)]
pub(super) struct ConstantPool {
    entries: Vec<CpEntry>,
    keys: Vec<Option<CpKey>>,
    indexes: BTreeMap<CpKey, u16>,
    pub(super) loads: NarrowLoads,
    probing_loads: bool,
    error: Option<JvmBackendError>,
    pub(super) defer_method_owners: bool,
}

// A retry needs the program's load requests, not just the entries the
// rejected pool could allocate. Bound collection by the shared narrow prefix
// or, for a split group, by the keys it can actually inherit.
#[derive(Default)]
pub(super) struct NarrowLoads {
    budget: LoadBudget,
    order: Vec<CpKey>,
    observed: BTreeMap<CpKey, LoadUse>,
}

enum LoadUse {
    Unused,
    Used(Option<u16>),
}

#[derive(Clone, Copy, Default)]
enum LoadBudget {
    #[default]
    Disabled,
    Shared(usize),
    Split,
}

pub(super) struct PoolCheckpoint {
    slots: usize,
    loads: usize,
    load_budget: LoadBudget,
    error: Option<JvmBackendError>,
}

impl NarrowLoads {
    pub(super) fn shared() -> Self {
        Self {
            budget: LoadBudget::Shared(usize::from(u8::MAX)),
            ..Self::default()
        }
    }

    pub(super) fn split(shared: &[CpKey]) -> Self {
        Self {
            budget: LoadBudget::Split,
            observed: shared
                .iter()
                .cloned()
                .map(|key| (key, LoadUse::Unused))
                .collect(),
            ..Self::default()
        }
    }

    fn record(&mut self, key: CpKey, index: Option<u16>) {
        match &mut self.budget {
            LoadBudget::Disabled | LoadBudget::Shared(0) => return,
            LoadBudget::Shared(remaining) => {
                if self.observed.contains_key(&key) {
                    return;
                }
                let cost = match key {
                    CpKey::String(_) => 2, // Includes the supporting UTF-8 entry.
                    CpKey::Integer(_) => 1,
                    _ => unreachable!("only narrow-load candidates are tracked"),
                };
                if cost > *remaining {
                    // Keep a prefix, not a best fit. A later key cannot
                    // take the slot left by the first key that did not fit.
                    *remaining = 0;
                    return;
                }
                *remaining -= cost;
                self.observed.insert(key.clone(), LoadUse::Used(index));
            }
            LoadBudget::Split => {
                if self.order.len() == self.observed.len() {
                    return;
                }
                let Some(slot @ LoadUse::Unused) = self.observed.get_mut(&key) else {
                    return;
                };
                *slot = LoadUse::Used(index);
            }
        }
        self.order.push(key);
    }

    fn rollback(&mut self, len: usize, budget: LoadBudget) {
        for key in self.order.drain(len..) {
            if matches!(budget, LoadBudget::Split) {
                *self.observed.get_mut(&key).unwrap() = LoadUse::Unused;
            } else {
                self.observed.remove(&key);
            }
        }
        self.budget = budget;
    }

    pub(super) fn preferred_keys(&self) -> &[CpKey] {
        &self.order
    }

    pub(super) fn needs_seed(&self) -> bool {
        matches!(self.budget, LoadBudget::Split)
            && self.order.iter().any(|key| {
                // A load without an index in the exhausted pool can still
                // be seeded. It has no width until it is actually allocated.
                matches!(self.observed[key], LoadUse::Used(index)
                    if index.is_none_or(|index| index > u16::from(u8::MAX)))
            })
    }

    pub(super) fn needs_more_keys(&self) -> bool {
        match self.budget {
            LoadBudget::Disabled | LoadBudget::Shared(0) => false,
            LoadBudget::Shared(_) => true,
            LoadBudget::Split => self.order.len() < self.observed.len(),
        }
    }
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
            loads: self.loads.order.len(),
            load_budget: self.loads.budget,
            error: self.error.clone(),
        }
    }

    pub(super) fn rollback(&mut self, checkpoint: PoolCheckpoint) {
        // The rejected body can be the first program use of an already
        // interned diagnostic integer. Undo uses as well as new entries.
        self.loads
            .rollback(checkpoint.loads, checkpoint.load_budget);
        for key in self.keys.drain(checkpoint.slots..).flatten() {
            self.indexes.remove(&key);
        }
        self.entries.truncate(checkpoint.slots);
        self.error = checkpoint.error;
    }

    pub(super) fn error(&self) -> Option<JvmBackendError> {
        self.error.clone()
    }

    pub(super) fn start_load_probe(&mut self) -> bool {
        // In a split group, seeding cannot fix a rejecting prefix that
        // has no wide or unassigned shared load.
        self.probing_loads = self.loads.needs_more_keys()
            && (matches!(self.loads.budget, LoadBudget::Shared(_)) || self.loads.needs_seed());
        self.probing_loads
    }

    pub(super) fn load_search_complete(&self) -> bool {
        !self.allocates_entries() && !self.loads.needs_more_keys()
    }

    pub(super) fn allocates_entries(&self) -> bool {
        !self.probing_loads && self.error.is_none()
    }

    pub(super) fn seed_shared_loads(&mut self, shared: &[CpKey], used: &NarrowLoads) {
        // Only reserve slots for candidates this group actually loads.
        for key in shared
            .iter()
            .filter(|key| matches!(used.observed.get(*key), Some(LoadUse::Used(_))))
        {
            self.program_load(key.clone());
        }
    }

    fn program_load(&mut self, key: CpKey) -> Option<u16> {
        let index = if let Some(&index) = self.indexes.get(&key) {
            Some(index)
        } else if self.allocates_entries() {
            let index = match &key {
                CpKey::String(value) => {
                    let utf8 = self.utf8(value);
                    self.intern(key.clone(), |_| CpEntry::String(utf8))
                }
                CpKey::Integer(value) => self.integer(*value),
                _ => unreachable!("only narrow-load candidates are tracked"),
            };
            // intern's error placeholder is not a load index.
            self.error.is_none().then_some(index)
        } else {
            None
        };
        self.loads.record(key, index);
        index
    }

    pub(super) fn utf8(&mut self, value: &str) -> u16 {
        let key = CpKey::Utf8(value.to_string());
        if let Some(index) = self.indexes.get(&key) {
            return *index;
        }
        if !self.allocates_entries() {
            return 1;
        }
        let Some(encoded) = encode_modified_utf8(value) else {
            self.error = Some(JvmBackendError::new(
                "JVM class constant-pool string exceeds 65535 bytes",
            ));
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

    pub(super) fn string(&mut self, value: &str) -> Option<u16> {
        self.program_load(CpKey::String(value.to_string()))
    }

    pub(super) fn long(&mut self, value: i64) -> u16 {
        self.intern(CpKey::Long(value), |_| CpEntry::Long(value))
    }

    pub(super) fn integer_load(&mut self, value: i32) -> Option<u16> {
        self.program_load(CpKey::Integer(value))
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
        if !self.allocates_entries() {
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
        pool.loads = NarrowLoads::shared();
        let site_index = pool.integer(value);
        pool.string("body");
        let checkpoint = pool.checkpoint();
        assert_eq!(pool.integer_load(value), Some(site_index));
        assert_eq!(pool.loads.preferred_keys(), shared);

        pool.rollback(checkpoint);
        assert_eq!(pool.loads.preferred_keys(), &shared[..1]);
        assert_eq!(pool.integer_load(value), Some(site_index));
        assert_eq!(pool.loads.preferred_keys(), shared);
    }

    #[test]
    fn exhausted_pool_seeds_only_the_requested_keys_in_shared_order() {
        let site = 65_536;
        let shared = [
            CpKey::String("seen after the pool filled".to_string()),
            CpKey::String("not used by this group".to_string()),
            CpKey::Integer(site),
        ];
        let mut group = ConstantPool::new();
        group.loads = NarrowLoads::split(&shared);
        group
            .entries
            .resize_with(usize::from(u16::MAX) - 2, || CpEntry::Padding);
        let site_index = group.integer(site);
        assert!(
            !group.loads.needs_seed(),
            "site use alone must not trigger seeding"
        );

        assert_eq!(group.string("seen after the pool filled"), None);
        assert_eq!(group.error(), Some(CONSTANT_POOL_LIMIT));
        assert_eq!(group.integer_load(site), Some(site_index));
        assert!(group.loads.needs_seed());

        let mut seeded = ConstantPool::new();
        seeded.seed_shared_loads(&shared, &group.loads);
        let string = seeded.indexes[&shared[0]];
        let integer = seeded.indexes[&shared[2]];
        assert!(string < integer && integer <= u16::from(u8::MAX));
        assert!(!seeded.indexes.contains_key(&shared[1]));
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
