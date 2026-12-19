use super::*;

pub(super) struct DivisionSite {
    file: String,
    coordinates: [[u32; 3]; 3],
}

impl DivisionSite {
    pub(super) fn new(left: &IrExpr, right: &IrExpr) -> Self {
        let coordinates = [right.span.start, right.span.end, left.span.start]
            .map(|pos| [pos.line as u32, pos.column as u32, pos.offset as u32]);
        Self {
            file: right.span.file.as_str().to_string(),
            coordinates,
        }
    }
}

#[derive(Default)]
pub(super) struct DivisionSites {
    files: Vec<u8>,
    file_indices: HashMap<String, u32>,
    sites: Vec<u8>,
    pub(super) len: usize,
    helpers: Vec<usize>,
}

impl DivisionSites {
    pub(super) fn extend(&mut self, sites: Vec<DivisionSite>, use_helpers: bool) {
        for site in sites {
            if use_helpers {
                self.helpers.push(self.len);
            }
            self.len += 1;
            let next_index = self.file_indices.len() as u32;
            let file_index = self
                .file_indices
                .entry(site.file)
                .or_insert_with_key(|file| {
                    write_text(&mut self.files, file);
                    next_index
                });
            write_u32(&mut self.sites, *file_index);
            // Divisor start/end and operation start. Both spans share their end.
            for coordinate in site.coordinates.into_iter().flatten() {
                write_u32(&mut self.sites, coordinate);
            }
        }
    }

    pub(super) fn emit(
        self,
        options: &SanitizedOptions,
        classes: &mut Vec<JvmClassFile>,
    ) -> Result<(), JvmBackendError> {
        if self.sites.is_empty() {
            return Ok(());
        }
        let mut contents = Vec::new();
        write_u32(&mut contents, self.file_indices.len() as u32);
        contents.extend(self.files);
        contents.extend(self.sites);
        // The runtime reads this generated class as a resource, not as code.
        let name = format!("{}$DivisionSites", options.program_class);
        classes.push(JvmClassFile {
            path: format!("{name}.class"),
            contents: ClassBuilder::new(&name)
                .finish_with_attribute(Some(("VelnDivisionSites", &contents)))?,
        });
        Ok(())
    }

    pub(super) fn add_helpers(&mut self, class: &mut ClassBuilder, runtime: &str) {
        for site in std::mem::take(&mut self.helpers) {
            let mut code = MethodCode::with_max_stack(Rc::clone(&class.constant_pool), 3);
            code.aload(0);
            code.aload(1);
            emit_located_divide(&mut code, runtime, site);
            code.op(0xb0);
            class.add_method(MethodInfo {
                access_flags: 0x000a,
                name: helper_name(site),
                descriptor: object_method_descriptor(2),
                max_stack: code.max_stack,
                max_locals: code.max_locals,
                code: code.code,
                exceptions: code.exceptions,
            });
        }
    }
}

pub(super) fn emit_located_divide(code: &mut MethodCode, runtime: &str, site: usize) {
    // Use the full signed immediate range before using pool entries. The
    // runtime decodes negative tokens as unsigned 16-bit site IDs.
    let token = if site <= usize::from(u16::MAX) {
        i32::from(site as i16)
    } else {
        site as i32
    };
    code.push_i32(token);
    code.invokestatic(
        runtime,
        "divideAt",
        "(Ljava/lang/Object;Ljava/lang/Object;I)Ljava/lang/Object;",
    );
}

pub(super) fn emit_divide_helper_call(code: &mut MethodCode, owner: &str, site: usize) {
    code.invokestatic(
        owner,
        &helper_name(site),
        "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
    );
}

fn helper_name(site: usize) -> String {
    format!("$divide{site}")
}

fn write_text(output: &mut Vec<u8>, text: &str) {
    write_u32(output, text.len() as u32);
    output.extend_from_slice(text.as_bytes());
}
