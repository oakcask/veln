use super::*;

#[test]
fn instruction_end_checks_every_operand_width_before_execution() {
    for (opcodes, width) in [
        (&[0x10, 0x12, 0x15, 0x19, 0x36, 0x3a][..], 2),
        (
            &[
                0x11, 0x13, 0x14, 0x84, 0x99, 0xa1, 0xa2, 0xa7, 0xb2, 0xb3, 0xb6, 0xb7, 0xb8, 0xbb,
                0xbd, 0xc6, 0xc7,
            ][..],
            3,
        ),
        (&[0xc8][..], 5),
    ] {
        for &opcode in opcodes {
            let mut code = vec![0x00, opcode];
            code.resize(1 + width, 0);
            assert_eq!(instruction_end(&code, 1).unwrap(), code.len());
            for end in 2..code.len() {
                let truncated = &code[..end];
                assert!(
                    instruction_end(truncated, 1).is_err(),
                    "opcode {opcode:02x}, end {end}"
                );
                let pool = Rc::new(RefCell::new(ConstantPool::new()));
                let frame = Frame {
                    locals: vec![],
                    stack: vec![],
                };
                assert!(execute_instruction(&pool, truncated, 1, frame).is_err());
            }
        }
    }
}

#[test]
fn instruction_end_accepts_single_byte_instructions_and_rejects_missing_opcodes() {
    for opcode in [0x00, 0x01, 0x03, 0x59, 0xb0, 0xb1, 0xbf] {
        assert_eq!(instruction_end(&[opcode], 0).unwrap(), 1);
    }
    assert!(instruction_end(&[], 0).is_err());
    assert!(instruction_end(&[0x00], 1).is_err());
    assert!(instruction_end(&[0x00], usize::MAX).is_err());
}
