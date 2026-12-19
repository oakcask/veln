use super::*;

pub(super) struct DivisionSite {
    bci: usize,
    file: String,
    coordinates: [[u32; 3]; 3],
}

impl DivisionSite {
    pub(super) fn new(bci: usize, left: &IrExpr, right: &IrExpr) -> Self {
        let coordinates = [right.span.start, right.span.end, left.span.start]
            .map(|pos| [pos.line as u32, pos.column as u32, pos.offset as u32]);
        Self {
            bci,
            file: right.span.file.as_str().to_string(),
            coordinates,
        }
    }
}

#[derive(Default)]
pub(super) struct DivisionSites {
    files: Vec<u8>,
    file_indices: HashMap<String, u32>,
    methods: Vec<u8>,
}

impl DivisionSites {
    pub(super) fn add_method(&mut self, name: &str, descriptor: &str, sites: Vec<DivisionSite>) {
        if sites.is_empty() {
            return;
        }
        write_text(&mut self.methods, name);
        write_text(&mut self.methods, descriptor);
        write_u32(&mut self.methods, sites.len() as u32);
        // Sites are in ascending BCI order. Each fixed-size record stores the
        // divisor start/end and the operation start. Both spans share their end.
        for site in sites {
            let next_index = self.file_indices.len() as u32;
            let file_index = self
                .file_indices
                .entry(site.file)
                .or_insert_with_key(|file| {
                    write_text(&mut self.files, file);
                    next_index
                });
            write_u32(&mut self.methods, site.bci as u32);
            write_u32(&mut self.methods, *file_index);
            for coordinate in site.coordinates.into_iter().flatten() {
                write_u32(&mut self.methods, coordinate);
            }
        }
    }

    pub(super) fn finish(self, owner: &str) -> Result<Option<JvmClassFile>, JvmBackendError> {
        if self.methods.is_empty() {
            return Ok(None);
        }
        let mut contents = Vec::new();
        write_u32(&mut contents, self.file_indices.len() as u32);
        contents.extend(self.files);
        contents.extend(self.methods);
        // Keep metadata outside the caller's constant pool and method code.
        // The runtime reads this generated class as a resource, not as code.
        let name = format!("{owner}$DivisionSites");
        Ok(Some(JvmClassFile {
            path: format!("{name}.class"),
            contents: ClassBuilder::new(&name)
                .finish_with_attribute(Some(("VelnDivisionSites", &contents)))?,
        }))
    }
}

fn write_text(output: &mut Vec<u8>, text: &str) {
    write_u32(output, text.len() as u32);
    output.extend_from_slice(text.as_bytes());
}
