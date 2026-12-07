use super::*;

#[test]
fn generic_explicit_instances_emit_one_object_method_per_declaration() {
    let ir = lower_to_ir(include_str!(
        "../../../../examples/specification/run/generic-explicit-direct-calls/main.veln"
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let methods = class_methods(program.class("VelnProgram.class").unwrap());
    let functions = methods
        .iter()
        .filter(|(name, _)| name.starts_with("fn_"))
        .collect::<Vec<_>>();
    assert_eq!(functions.len(), ir.functions.len(), "{methods:?}");
    assert_eq!(
        functions
            .iter()
            .filter(|(name, _)| name == "fn_identity")
            .count(),
        1
    );
    assert!(
        methods.contains(&(
            "fn_identity".to_string(),
            "(Ljava/lang/Object;)Ljava/lang/Object;".to_string()
        )),
        "{methods:?}"
    );
    assert!(
        methods.contains(&("fn_empty".to_string(), "()Ljava/lang/Object;".to_string())),
        "{methods:?}"
    );
    assert!(
        methods.contains(&(
            "fn_second".to_string(),
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;".to_string()
        )),
        "{methods:?}"
    );
}

// Read the emitted method table, rather than counting constant-pool strings:
// a descriptor or name can be interned once even when several methods use it.
fn class_methods(bytes: &[u8]) -> Vec<(String, String)> {
    assert_eq!(&bytes[..4], &[0xca, 0xfe, 0xba, 0xbe]);
    let mut reader = Reader { bytes, at: 8 };
    let strings = reader.constant_pool();
    reader.skip_class_members();
    let count = reader.u2();
    (0..count)
        .map(|_| {
            reader.skip(2);
            let name = strings[reader.u2()].clone();
            let descriptor = strings[reader.u2()].clone();
            reader.attributes();
            (name, descriptor)
        })
        .collect()
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl Reader<'_> {
    fn u1(&mut self) -> u8 {
        let value = self.bytes[self.at];
        self.at += 1;
        value
    }
    fn u2(&mut self) -> usize {
        (usize::from(self.u1()) << 8) | usize::from(self.u1())
    }
    fn u4(&mut self) -> usize {
        (self.u2() << 16) | self.u2()
    }
    fn skip(&mut self, size: usize) {
        self.at += size;
    }
    fn attributes(&mut self) {
        let count = self.u2();
        for _ in 0..count {
            self.skip(2);
            let size = self.u4();
            self.skip(size);
        }
    }
    fn constant_pool(&mut self) -> Vec<String> {
        let count = self.u2();
        let mut strings = vec![String::new(); count];
        let mut index = 1;
        while index < count {
            match self.u1() {
                1 => {
                    let size = self.u2();
                    strings[index] =
                        String::from_utf8_lossy(&self.bytes[self.at..self.at + size]).into_owned();
                    self.skip(size);
                }
                3 | 4 => self.skip(4),
                5 | 6 => {
                    self.skip(8);
                    index += 1;
                }
                7 | 8 | 16 | 19 | 20 => self.skip(2),
                9 | 10 | 11 | 12 | 17 | 18 => self.skip(4),
                15 => self.skip(3),
                tag => panic!("unknown constant pool tag {tag}"),
            }
            index += 1;
        }
        strings
    }

    fn skip_class_members(&mut self) {
        self.skip(6);
        let interfaces = self.u2();
        self.skip(interfaces * 2);
        let fields = self.u2();
        for _ in 0..fields {
            self.skip(6);
            self.attributes();
        }
    }
}
