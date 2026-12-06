use super::{NodeId, ResolvedImportOwner, ResolvedImportTarget, UseDecl, UseOrigin};
use veln_source::SourceSpan;

impl UseDecl {
    /// Correct one uppercase source target segment while retaining any loaded package prefix.
    pub fn corrected_target_case(&self) -> Option<String> {
        let invalid_index = sole_uppercase_segment_index(&self.written_name)?;
        let written_segments = self.written_name.split("::");
        let internal_segments = self.name.split("::").collect::<Vec<_>>();
        let prefix_count = internal_segments
            .len()
            .checked_sub(written_segments.count())?;
        let internal_index = prefix_count + invalid_index;
        let first = internal_segments
            .get(internal_index)?
            .as_bytes()
            .first()
            .copied()?;
        if !first.is_ascii_uppercase() {
            return None;
        }
        let byte_offset = internal_segments[..internal_index]
            .iter()
            .map(|segment| segment.len() + 2)
            .sum::<usize>();
        let mut corrected = self.name.clone();
        corrected.replace_range(
            byte_offset..byte_offset + 1,
            &(first as char).to_ascii_lowercase().to_string(),
        );
        Some(corrected)
    }

    pub fn has_explicit_alias(&self) -> bool {
        self.alias_span.is_some()
    }

    pub fn is_standard_package_import(&self) -> bool {
        self.package
            .as_deref()
            .or(self.importing_package.as_deref())
            == Some("std")
    }

    pub fn exact_paths(&self) -> Vec<String> {
        let mut paths = self
            .exact_path_candidates()
            .into_iter()
            .flatten()
            .map(str::to_string)
            .collect::<Vec<_>>();
        paths.sort();
        paths.dedup();
        paths
    }

    pub fn matches_exact_path(&self, path: &str) -> bool {
        self.exact_path_candidates().contains(&Some(path))
    }

    fn exact_path_candidates(&self) -> [Option<&str>; 4] {
        if self.is_standard_package_import() {
            [
                Some(self.written_name.as_str()),
                Some(self.name.as_str()),
                self.written_name.strip_prefix("std::"),
                self.name.strip_prefix("std::"),
            ]
        } else {
            [Some(self.written_name.as_str()), None, None, None]
        }
    }

    pub fn resolved_target(&self) -> ResolvedImportTarget {
        ResolvedImportTarget {
            owner: self.resolved_owner(),
            package: self
                .package
                .clone()
                .or_else(|| self.importing_package.clone()),
            module: self.name.clone(),
        }
    }

    pub fn resolved_owner(&self) -> ResolvedImportOwner {
        ResolvedImportOwner {
            package: self.importing_package.clone(),
            module: self.module_name.clone(),
        }
    }
}

impl UseDecl {
    pub fn implicit_standard_prelude(module_name: String, span: SourceSpan) -> Self {
        Self {
            node_id: NodeId::new(u32::MAX),
            module_name: Some(module_name),
            importing_package: None,
            name: "std::prelude".to_string(),
            written_name: "std::prelude".to_string(),
            alias: "prelude".to_string(),
            alias_span: None,
            name_spans: Vec::new(),
            package: Some("std".to_string()),
            package_span: None,
            span,
            recovered: false,
            origin: UseOrigin::ImplicitStandardPrelude,
        }
    }
}

fn sole_uppercase_segment_index(path: &str) -> Option<usize> {
    let mut indices = path.split("::").enumerate().filter_map(|(index, segment)| {
        segment
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_uppercase)
            .then_some(index)
    });
    let index = indices.next()?;
    indices.next().is_none().then_some(index)
}
